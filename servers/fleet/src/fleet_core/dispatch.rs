//! Dispatch: planning and attaching a route for allocated work, and what to do when
//! a robot refuses it.

use super::keep_off::{KeepOff, sets_off_clear};
use super::progress::sends_routeless_move_again;
use super::route_word::holds_no_nodes;
use super::views::WantedDocks;
use super::{
    Alarm, AlarmCode, AlarmGrade, AlarmOrigin, AlarmRecovery, Allocation, AllocationContext,
    BTreeMap, BTreeSet, BlockedWork, ChargeStage, DISPATCH_REFUSED_CODE, DispatchIntent,
    EquipmentStep, ExecutionPlan, FleetCore, HashMap, HashSet, HeldBack, Interrupt,
    InterruptIntent, MissingProtocol, Mission, MissionId, MissionState, NAVIGATE,
    PORT_PROTOCOL_MISSING_CODE, Place, PlaceEstimates, PlanError, PlanRequest,
    REFUSAL_ALARM_AFTER_MS, REFUSAL_RETRY_FIRST_MS, REFUSAL_RETRY_MAX_MS, ROBOT_PIO_MISSING_CODE,
    ROUTE_UNAVAILABLE_CODE, Reach, Refusal, RobotInput, RobotView, SOFTWARE_UPDATE, StepKind,
    TaskBinding, TaskId, TaskSpec, TaskState, TaskView, TransferDirection, Unworkable, Uuid,
    WorldContext, alarm_params, awaits_boot_announce, drives_by_release, hold_let_on, joins_links,
    may_be_sent, stands_still, whole_link,
};
use crate::task::RouteSent;
use probe_fleet_interface::equipment::dock_refusal::{DEVICE_MOVES, LIFT_BETWEEN, PAYLOAD_BETWEEN};
use probe_fleet_interface::{Capabilities, ROUTE_DIFFERS, capability};

/// How many of the orders that wait an alarm over all of them names.
const ORDERS_NAMED: usize = 5;

/// What planning a task's route came to (see
/// [`FleetCore::plan_route_round_idle`]).
enum Routed {
    /// Routed, or with nothing to plan from (no world, no target, a robot not
    /// reporting): the spec goes out as it is.
    Planned(TaskSpec),
    /// No route reaches the target.
    Failed(TaskSpec, PlanError),
    /// Every route runs through idle robots with no wait node to go to, these.
    BehindIdle(TaskSpec, Vec<Uuid>),
    /// Its robot may not be sent now: it stands off every node with the way to the
    /// node it would drive to first held (see [`FleetCore::first_leg_held`]), has
    /// not announced its boot (see [`may_be_sent`]), or is not localized.
    NotYet(TaskSpec),
    /// Its robot refused it lately (see [`FleetCore::waits_out_refusal`]).
    Refused(TaskSpec),
}

/// Why a move does not go out this tick.
#[derive(Debug)]
pub(super) enum Unsent {
    /// No route reaches its target.
    NoRoute(PlanError),
    /// Its robot may not be sent now (see [`Routed::NotYet`]): it is tried again
    /// each tick.
    NotYet,
    /// Its robot refused it lately (see [`FleetCore::waits_out_refusal`]): it stands, and
    /// is sent again once the wait is over.
    Refused,
}

impl FleetCore {
    /// Calls off `input`'s restored drive `task`, kept no route of, to go out
    /// again on a route the robot is sent: the cancel to send. A robot standing
    /// paused stays so until its cancel is answered: let go before, it would
    /// drive on its old release.
    fn call_off_restored(&mut self, input: &RobotInput, task: Uuid) -> InterruptIntent {
        let robot_id = input.robot_id;
        tracing::warn!(robot = %robot_id, %task, "a restored drive with no route kept is called off to go out again on a route the robot is sent");
        self.reroute_cancels.insert(task, KeepOff::new());
        if input.paused {
            self.paused.insert(robot_id);
        }
        InterruptIntent {
            robot_id,
            interrupt: Interrupt::CancelTask { task_id: task },
        }
    }

    /// Takes back the traffic state a restart lost for robots still driving work
    /// the fleet holds: the route each one accepted and the Pause it reports
    /// holding. See ADR-051.
    ///
    /// A robot is routed when it reports a live task bound to it that has a
    /// target, or a drive of the fleet's own it holds, and the fleet holds no
    /// route for it. This is checked every tick, not only after a restart: a
    /// drive must always have a route, or traffic neither asks for its zones
    /// nor pauses it. The route recorded on the task, or kept with the fleet's
    /// own move, comes first, because it is the path the robot drives; another
    /// route of the same length may cross other zones.
    ///
    /// A drive with none recorded is not routed again where the robot stands:
    /// the robot drives the route it was sent, which the fleet no longer knows,
    /// and its route index and release point into that route. Read into one
    /// planned anew they would hold other nodes than those ahead of it. Once a
    /// route from where it stands can be found, work of a mission is called
    /// off to go out again on a route the robot is sent (see
    /// [`Self::reroute_answer`]); its answer lets go of any pause the fleet
    /// holds it in. A move of the fleet's own is left with no route for
    /// [`Self::watch_lost_moves`] to send again under a new id, where that
    /// watch sees the robot. A robot already at the drive's end, which may be
    /// working a port there, is not called off: it has no way left to drive.
    /// A robot that speaks no route index or release has nothing to misread,
    /// and is routed where it stands.
    ///
    /// A robot that says what route it holds is read by that word: a recorded
    /// route is taken back only where the name the ledger gives it is the
    /// robot's, and a drive whose route the fleet does not hold is neither
    /// held nor called off while the robot is asked for it (see
    /// [`Self::ask_routes`]). Only once the asking is given up is it handled
    /// as a drive with none recorded. One that says it holds the route with no
    /// nodes was sent work with no route: there is none to take back or plan.
    /// See ADR-051.
    ///
    /// A robot that reports holding still is taken as held by traffic, so a later
    /// grant resumes it; one with no zone left to ask for is let go at once.
    /// The report cannot say who paused the robot: one paused at the vehicle is
    /// resumed the same way, as it would be after any wait for a zone.
    ///
    /// A robot no route can be found for is paused rather than left driving past
    /// the traffic gate, and is tried again next tick. Returns the Pauses and
    /// cancels to send and the drives held for want of a route.
    pub(super) fn restore_routes(
        &mut self,
        inputs: &[RobotInput],
    ) -> (Vec<InterruptIntent>, Vec<(Uuid, PlanError)>) {
        let mut pauses = Vec::new();
        let mut unroutable = Vec::new();
        if self.world.is_none() {
            return (pauses, unroutable);
        }
        for input in inputs {
            let robot_id = input.robot_id;
            let Some(task_uuid) = input.reported_task else {
                continue;
            };
            // A robot that names a boot it has not announced is not judged
            // until it does, nor one that says its route before the solution's
            // handover is in, while a release it says holds what it may reach;
            // one that says none is routed as before, for traffic to gate.
            let unjudged = awaits_boot_announce(input) || self.route_word_waits_for_handover(input);
            if self.routes.contains_key(&robot_id)
                || (unjudged && input.release.is_some())
                || holds_no_nodes(input)
            {
                continue;
            }
            let work = self.task_robot.get(&task_uuid) == Some(&robot_id);
            let Some((target, recorded, sent)) = self.drive_to_take_back(input, task_uuid, work)
            else {
                continue;
            };
            let attempt = self.attempt_of(task_uuid);
            let kept = !recorded.is_empty();
            if !kept && self.awaits_route_word(input) {
                continue;
            }
            let route = if kept {
                Ok(recorded)
            } else if self.cancel_out(task_uuid) {
                continue;
            } else {
                self.plan_from(input, task_uuid, &target)
            };
            // Its route index points into a route the fleet does not know, so
            // only standing at the last node counts as the end.
            let at_end = |route: &[String]| {
                stands_still(input)
                    && self
                        .world
                        .as_ref()
                        .zip(input.place())
                        .and_then(|(world, (x, y))| world.node_at(x, y))
                        .is_some_and(|at| route.last().is_some_and(|end| end == at))
            };
            let sent_again = !kept && drives_by_release(input);
            match route {
                Ok(ref planned)
                    if sent_again
                        && !work
                        && sends_routeless_move_again(input, task_uuid)
                        && !at_end(planned) => {}
                // The way it was let drive is not known: it is held where it
                // is, what it may reach held for it meanwhile, and called off
                // once it stands where it may turn (see ADR-051).
                Ok(ref planned)
                    if sent_again && work && !at_end(planned) && !self.may_turn_here(input) =>
                {
                    if self.held_for_restore(input) && self.paused.insert(robot_id) {
                        pauses.push(InterruptIntent {
                            robot_id,
                            interrupt: Interrupt::Pause,
                        });
                    }
                }
                Ok(ref planned) if sent_again && work && !at_end(planned) => {
                    pauses.push(self.call_off_restored(input, task_uuid));
                }
                Ok(route) => {
                    tracing::info!(robot = %robot_id, task = %task_uuid, "route taken back for a robot driving restored work");
                    if kept {
                        self.take_sent_route(
                            robot_id,
                            task_uuid,
                            route,
                            input.place(),
                            attempt,
                            sent,
                        );
                    } else {
                        self.take_unheard_route(robot_id, task_uuid, route, input.place());
                    }
                    self.take_back_pause(input);
                }
                Err(why) => {
                    unroutable.push((task_uuid, why));
                    if self.paused.insert(robot_id) {
                        pauses.push(InterruptIntent {
                            robot_id,
                            interrupt: Interrupt::Pause,
                        });
                    }
                }
            }
        }
        self.drop_stale_own_routes();
        (pauses, unroutable)
    }

    /// The target of the drive `task` that `input`'s robot reports, the route
    /// recorded for it and what that route was sent with: work of a mission
    /// (`work`) or a move of the fleet's own.
    ///
    /// The way kept for the robot comes before the route on the task where both are
    /// of the task's try: a task takes its route up once the robot's answer is in,
    /// and a fleet that ended before that left the route of an earlier try on it.
    /// A robot that says what route it holds drives that one, so a route of another
    /// name, or of another try, is not given, nor any to a robot that says it holds
    /// none: the drive then reads as one with none recorded.
    fn drive_to_take_back(
        &mut self,
        input: &RobotInput,
        task: Uuid,
        work: bool,
    ) -> Option<(String, Vec<String>, RouteSent)> {
        let (target, recorded, sent) = if work {
            let (target, recorded) = self.driving_task(task)?;
            let sent = self
                .find_task(task)
                .map(|found| found.route_sent().clone())
                .unwrap_or_default();
            (target, recorded, sent)
        } else {
            self.own_drive_to_take_back(input.robot_id, task)?
        };
        let attempt = self.attempt_of(task);
        let said = input
            .held_route
            .as_ref()
            .filter(|_| !self.route_word_waits_for_handover(input));
        let its_own = |route: &[String], sent: &RouteSent| match said.map(|s| s.route.as_ref()) {
            // It does not say, or its word is not judged yet: the route is
            // taken as the one it was sent.
            None => true,
            Some(Some(held)) => held.attempt == attempt && held.hash == sent.hash(route),
            // It says it holds none.
            Some(None) => false,
        };
        let last_sent = self
            .unheard_ways
            .get(&input.robot_id)
            .filter(|way| way.task == task && way.attempt == attempt)
            .filter(|way| its_own(&way.route, &way.sent));
        if let Some(way) = last_sent {
            return Some((target, way.route.clone(), way.sent.clone()));
        }
        let recorded = if its_own(&recorded, &sent) {
            recorded
        } else {
            Vec::new()
        };
        Some((target, recorded, sent))
    }

    /// Takes the Pause `input`'s robot reports holding, as its route is taken
    /// back, as one of traffic's: kept while a zone lies ahead, or may as the
    /// robot never said where it stands, so a later grant resumes it, and let go
    /// at once where none does.
    pub(super) fn take_back_pause(&mut self, input: &RobotInput) {
        if !input.paused {
            return;
        }
        let robot_id = input.robot_id;
        let progress = self.route_progress(input);
        let zone_ahead = match (self.world.as_ref(), self.routes.get(&robot_id)) {
            (Some(world), Some(route)) => progress.is_some_and(|progress| {
                input.place().is_none_or(|(x, y)| {
                    !world
                        .next_hop_zones(route, x, y, &world.zones_of(x, y), progress)
                        .is_empty()
                })
            }),
            _ => false,
        };
        if zone_ahead {
            self.paused.insert(robot_id);
        } else {
            self.released.insert(robot_id);
        }
    }

    /// The target and recorded route of a task under way, if it moves a robot
    /// somewhere: dispatched or started, with a target, in a mission not ended.
    pub(super) fn driving_task(&self, task_uuid: Uuid) -> Option<(String, Vec<String>)> {
        let task_id = TaskId::from_uuid(task_uuid);
        self.missions
            .iter()
            .filter(|m| !m.state().is_terminal())
            .find_map(|m| m.dag().task(task_id))
            .filter(|t| matches!(t.state(), TaskState::Dispatched | TaskState::InProgress))
            .and_then(|t| Some((t.target()?.to_owned(), t.route().to_vec())))
    }

    /// A route from where `input` stands ([`WorldContext::start_toward`]) to
    /// `target`, a node or a port: to a port, the route ends at the node it
    /// stands at, the robot driving the rest of the work itself. A robot that is
    /// not localized stands nowhere to route from.
    pub(super) fn plan_from(
        &mut self,
        input: &RobotInput,
        task_id: Uuid,
        target: &str,
    ) -> Result<Vec<String>, PlanError> {
        let req = self
            .world
            .as_ref()
            .filter(|_| input.localized)
            .and_then(|w| {
                let (origin, _) = w.start_toward(input, target)?;
                Some(w.plan_request(
                    task_id,
                    input.robot_id,
                    origin,
                    w.ports.node_of(target).to_owned(),
                    &Reach::of(input),
                ))
            })
            .ok_or_else(|| {
                PlanError::UnknownNode(format!("where robot {} stands", input.robot_id))
            })?;
        self.planner.plan(&req).map(|plan| plan.waypoints)
    }

    /// Turns this tick's allocations into dispatches, each with its route. A
    /// software-update hold is not dispatched: the fleet takes it itself (see
    /// [`Self::take_update_hold`]).
    ///
    /// A drive no route reaches is not sent: the task stays pending, is held, and
    /// is allocated and planned again next tick. So is a pick or drop in a dock whose
    /// robot stands off its nodes; from a node it goes out with no route. A task at an
    /// equipment port whose protocol body the world lacks is held the same way, and
    /// so is a pick or drop whose robot lacks the port's PIO module; `held` sorts
    /// them by why.
    pub(super) fn dispatch_allocations(
        &mut self,
        allocations: &[Allocation],
        inputs: &[RobotInput],
        dispatches: &mut Vec<DispatchIntent>,
        held: &mut HeldBack,
    ) {
        for allocation in allocations {
            let spec = match self.pending_task_spec(allocation.task_id) {
                None => continue,
                Some(Err(Unworkable::Protocol(missing))) => {
                    held.unworkable.push((allocation.task_id, missing));
                    continue;
                }
                Some(Ok(spec)) => spec,
            };
            if spec.task_type == SOFTWARE_UPDATE {
                self.take_update_hold(allocation.task_id, allocation.robot_id, inputs);
                continue;
            }
            if let Some(pio) = self.pio_missing(allocation, inputs) {
                // Not yet announced, it may well carry the module: offered
                // again next tick, with no alarm for what it has not said yet.
                if !self.announcing_soon(allocation.robot_id) {
                    held.unequipped.push((allocation.task_id, pio));
                }
                continue;
            }
            // The route is stored for per-hop gating and its waypoints ride on the spec.
            let no_idle = BTreeMap::new();
            let idle = if spec.task_type == NAVIGATE {
                &held.idle
            } else {
                &no_idle
            };
            let routed = self.plan_route_round_idle(allocation.robot_id, spec, inputs, idle);
            let spec = match routed {
                Routed::Planned(spec) => spec,
                Routed::Failed(spec, why) => {
                    if spec.task_type == NAVIGATE
                        || self.needs_a_way_to_its_dock(allocation.robot_id, &spec, inputs)
                    {
                        if self.has_no_way(allocation.robot_id, &spec, inputs) {
                            held.wayless.push(allocation.task_id);
                        }
                        held.unroutable.push((allocation.task_id, why));
                        continue;
                    }
                    tracing::warn!(task = %allocation.task_id, robot = %allocation.robot_id, "work at a port goes out with no route: {why}");
                    spec
                }
                Routed::BehindIdle(_, robots) => {
                    held.behind_idle.push((allocation.task_id, robots));
                    continue;
                }
                Routed::NotYet(_) => {
                    held.not_yet.push(allocation.task_id);
                    continue;
                }
                Routed::Refused(_) => continue,
            };
            dispatches.push(DispatchIntent {
                robot_id: allocation.robot_id,
                task_uuid: allocation.task_id,
                spec,
            });
        }
    }

    /// Offers unbound work that no route reaches from the robot it was given,
    /// or reaches only through idle robots with no wait node to go to or along a
    /// first leg others hold, to the robots left, one at a time, until one reaches
    /// it or none is left.
    ///
    /// The scheduler does not plan routes: a task it could not estimate goes to
    /// the first robot that can perform it, and an estimate does not see every
    /// way a dispatch is held back. Without this a robot listed first that
    /// stands where no route begins would take the same work every tick and
    /// never reach it, while a robot that can stands idle. The robots left are
    /// offered the task by its `estimates`, as the scheduler was. Work bound to
    /// a robot is not offered: its payload is on that robot.
    pub(super) fn offer_elsewhere(
        &mut self,
        free: &[TaskView],
        estimates: &[PlaceEstimates],
        inputs: &[RobotInput],
        allocations: &mut Vec<Allocation>,
        dispatches: &mut Vec<DispatchIntent>,
        held: &mut HeldBack,
    ) {
        let unreached = |held: &HeldBack, task: Uuid| {
            held.unroutable.iter().any(|(t, _)| *t == task)
                || held.behind_idle.iter().any(|(t, _)| *t == task)
                || held.not_yet.contains(&task)
        };
        // The robots each task was given and could not reach it from. Every
        // other robot given work this tick is busy.
        let mut tried: HashMap<Uuid, HashSet<Uuid>> = HashMap::new();
        for allocation in allocations.iter() {
            if free.iter().any(|v| v.task_id == allocation.task_id)
                && unreached(held, allocation.task_id)
            {
                tried
                    .entry(allocation.task_id)
                    .or_default()
                    .insert(allocation.robot_id);
            }
        }
        for view in free {
            while unreached(held, view.task_id) {
                let Some(tried_here) = tried.get(&view.task_id) else {
                    break;
                };
                let busy: HashSet<Uuid> = allocations
                    .iter()
                    .filter(|a| {
                        !tried
                            .get(&a.task_id)
                            .is_some_and(|r| r.contains(&a.robot_id))
                    })
                    .map(|a| a.robot_id)
                    .collect();
                let robots: Vec<RobotView> = self
                    .gather_robot_views(inputs)
                    .into_iter()
                    .filter(|r| !busy.contains(&r.robot_id) && !tried_here.contains(&r.robot_id))
                    .collect();
                let context = AllocationContext {
                    tasks: vec![view.clone()],
                    robots,
                    estimates: estimates
                        .iter()
                        .filter(|e| view.place.as_deref() == Some(e.place.as_str()))
                        .cloned()
                        .collect(),
                };
                let Some(allocation) = self.scheduler.allocate(&context).into_iter().next() else {
                    break;
                };
                held.unroutable.retain(|(t, _)| *t != view.task_id);
                held.behind_idle.retain(|(t, _)| *t != view.task_id);
                held.not_yet.retain(|t| *t != view.task_id);
                self.dispatch_allocations(&[allocation], inputs, dispatches, held);
                allocations.push(allocation);
                if unreached(held, view.task_id) {
                    tried
                        .entry(view.task_id)
                        .or_default()
                        .insert(allocation.robot_id);
                }
            }
        }
    }

    /// Gives the robots whose work this tick was held back to the free work no
    /// robot took, in rounds, while a round frees a robot.
    ///
    /// The scheduler hands each robot one task, so a robot given work it does
    /// not drive to this tick (no route, a port's protocol or PIO module
    /// missing, idle robots in the way) is passed over for the work behind it.
    /// Given the same work again every tick, it would keep that work waiting
    /// for as long as the work ahead cannot go: one order would stop others.
    /// Held work is not offered again this tick: [`Self::offer_elsewhere`] has
    /// already offered it to every robot left. Each round allocates work out of
    /// those left, so the rounds end.
    ///
    /// A robot waiting out a refusal gets none of it: refused in turn, each of the orders
    /// behind would wait on that robot too.
    pub(super) fn give_held_robots_on(
        &mut self,
        free: &[TaskView],
        context: &AllocationContext,
        inputs: &[RobotInput],
        allocations: &mut Vec<Allocation>,
        dispatches: &mut Vec<DispatchIntent>,
        held: &mut HeldBack,
    ) {
        loop {
            let sent = self.robots_given(dispatches);
            let given: HashSet<Uuid> = allocations.iter().map(|a| a.robot_id).collect();
            let freed = context
                .robots
                .iter()
                .any(|r| given.contains(&r.robot_id) && !sent.contains(&r.robot_id));
            if !freed {
                break;
            }
            let planned: HashSet<Uuid> = allocations.iter().map(|a| a.task_id).collect();
            let tasks: Vec<TaskView> = free
                .iter()
                .filter(|t| !planned.contains(&t.task_id))
                .cloned()
                .collect();
            if tasks.is_empty() {
                break;
            }
            let round = AllocationContext {
                tasks: tasks.clone(),
                robots: context
                    .robots
                    .iter()
                    .filter(|r| !sent.contains(&r.robot_id))
                    .cloned()
                    .collect(),
                estimates: context.estimates.clone(),
            };
            let more = self.scheduler.allocate(&round);
            if more.is_empty() {
                break;
            }
            self.dispatch_allocations(&more, inputs, dispatches, held);
            allocations.extend(more);
            self.offer_elsewhere(
                &tasks,
                &context.estimates,
                inputs,
                allocations,
                dispatches,
                held,
            );
        }
    }

    /// Settle what this tick held back: each kind keeps its tasks and its alarm.
    pub(super) fn judge_held(
        &mut self,
        held: &HeldBack,
        planned: &HashSet<Uuid>,
        inputs: &[RobotInput],
    ) {
        self.judge_unroutable(&held.unroutable, planned);
        self.judge_unworkable(&held.unworkable, planned);
        self.judge_unequipped(&held.unequipped, planned);
        self.judge_behind_idle(&held.behind_idle, planned, inputs);
        self.time_blocked(held, planned);
    }

    /// Whether no way leads `robot` to the target of `spec` on the network as it is, whoever
    /// stands on it and whatever doors are shut. One that could set off for no node at all
    /// from where it stands is no case of it: an alarm of its own tells of that.
    fn has_no_way(&self, robot: Uuid, spec: &TaskSpec, inputs: &[RobotInput]) -> bool {
        let input = inputs.iter().find(|i| i.robot_id == robot && i.localized);
        let to = bound_for(spec);
        let world = self.world.as_ref();
        world
            .zip(input)
            .zip(to)
            .is_some_and(|((world, input), to)| {
                world.can_set_off(input) && world.start_toward(input, to).is_none()
            })
    }

    /// Whether `robot` can only begin `spec`, work at a port in a dock, by a route: it stands
    /// at none of the dock's nodes, and sent the work without one it would fail it.
    fn needs_a_way_to_its_dock(&self, robot: Uuid, spec: &TaskSpec, inputs: &[RobotInput]) -> bool {
        let input = inputs.iter().find(|i| i.robot_id == robot);
        let to = bound_for(spec);
        let world = self.world.as_ref();
        world
            .zip(input)
            .zip(to)
            .is_some_and(|((world, input), to)| world.off_the_nodes_of_its_dock(input, to))
    }

    /// Counts this tick into how long each work waits for what does not come by itself
    /// ([`BlockedWork`]). Decided otherwise once, it is counted anew.
    fn time_blocked(&mut self, held: &HeldBack, planned: &HashSet<Uuid>) {
        let now = self.clock.sim_time_ms();
        let unequipped = held.unequipped.iter().map(|(task, _)| *task);
        let unequipped = unequipped.map(|task| (task, ROBOT_PIO_MISSING_CODE));
        let wayless = held.wayless.iter();
        let wayless = wayless.map(|task| (*task, ROUTE_UNAVAILABLE_CODE));
        let blocked: BTreeMap<Uuid, &'static str> = unequipped.chain(wayless).collect();
        let mut before = std::mem::take(&mut self.blocked_work);
        before.retain(|task, work| {
            let decided = planned.contains(task) && !held.not_yet.contains(task);
            if blocked.get(task) != Some(&work.code) {
                work.since_ms += now.saturating_sub(work.seen_ms);
            }
            work.seen_ms = now;
            // Held for that, it is counted anew once it goes on.
            let mission = self.mission_of_task(*task);
            if mission.is_some_and(|m| self.held.contains_key(&m)) {
                return false;
            }
            (blocked.get(task) == Some(&work.code) || !decided) && self.waits_to_start(*task)
        });
        for (task, code) in blocked {
            before.entry(task).or_insert(BlockedWork {
                code,
                since_ms: now,
                seen_ms: now,
            });
        }
        self.blocked_work = before;
    }

    /// The code of the alarm that says why `mission` waits, where one stands for that.
    pub(super) fn what_blocks(&self, mission: MissionId) -> Option<&'static str> {
        let tasks = self.missions.of_id(mission)?.dag().tasks();
        let mut waits = tasks.iter().map(|t| t.id().as_uuid());
        waits.find_map(|task| {
            [
                (&self.unequipped, ROBOT_PIO_MISSING_CODE),
                (&self.unworkable, PORT_PROTOCOL_MISSING_CODE),
                (&self.unroutable, ROUTE_UNAVAILABLE_CODE),
            ]
            .into_iter()
            .find_map(|(held, code)| held.contains(&task).then_some(code))
        })
    }

    /// Which orders the work `tasks` held back is of, for the alarm that stands once over
    /// all of it: `orders`, the first few by their upstream's ids, and `order_count`, how
    /// many there are. Without them the alarm would leave a person to guess whose work
    /// waits. Empty where no order asked for any of it.
    pub(super) fn orders_held_back(
        &self,
        tasks: impl Iterator<Item = Uuid>,
    ) -> BTreeMap<String, String> {
        let missions = tasks.filter_map(|task| self.mission_of_task(task));
        let orders: BTreeSet<&str> = missions
            .filter_map(|mission| self.orders.external_id_for_mission(mission))
            .collect();
        if orders.is_empty() {
            return BTreeMap::new();
        }
        let named: Vec<&str> = orders.iter().copied().take(ORDERS_NAMED).collect();
        alarm_params([
            ("orders", named.join(", ")),
            ("order_count", orders.len().to_string()),
        ])
    }

    /// Raises [`ROUTE_UNAVAILABLE_CODE`] while any drive is held back for want of
    /// a route, logging each drive once when it starts waiting, and clears it when
    /// none is.
    ///
    /// A drive held earlier that this tick did not plan (`planned` = the tasks
    /// allocated this tick) has found no route either, so it keeps waiting while
    /// it is still pending; only a planned attempt, or the task leaving pending
    /// (dispatched, cancelled, failed), takes it off.
    fn judge_unroutable(&mut self, held: &[(Uuid, PlanError)], planned: &HashSet<Uuid>) {
        for (task, why) in held {
            if !self.unroutable.contains(task) {
                tracing::warn!(%task, %why, "drive held: no route reaches its target");
            }
        }
        self.unroutable = self.still_held(&self.unroutable, held.iter().map(|(t, _)| *t), planned);
        let now_ms = self.clock.sim_time_ms();
        let transition = if self.unroutable.is_empty() {
            self.alarms
                .clear(&AlarmCode::new(ROUTE_UNAVAILABLE_CODE), "fleet", now_ms)
        } else {
            self.alarms.raise(
                Alarm::new(
                    ROUTE_UNAVAILABLE_CODE,
                    AlarmGrade::Warning,
                    "a robot's drive has no route to its target and waits — check nodes and \
                     links switched off since the order was taken, and whether the robot stands \
                     askew in the dock, to be driven out by hand; it clears once a route is found",
                    "fleet",
                    now_ms,
                )
                .with_params(self.orders_held_back(self.unroutable.iter().copied()))
                .with_recovery(AlarmRecovery::Auto)
                .with_origin(AlarmOrigin::Control),
            )
        };
        if let Some(t) = transition {
            self.emit_alarm_transition(t);
        }
    }

    /// Raises [`PORT_PROTOCOL_MISSING_CODE`] while any task at an equipment port is
    /// held back for want of its protocol body, and clears it when none is. Held
    /// tasks are kept the way [`judge_unroutable`](Self::judge_unroutable) keeps
    /// held drives.
    fn judge_unworkable(&mut self, held: &[(Uuid, MissingProtocol)], planned: &HashSet<Uuid>) {
        for (task, missing) in held {
            if !self.unworkable.contains(task) {
                tracing::warn!(
                    %task,
                    port = %missing.port,
                    protocol = %missing.protocol_id,
                    "task held: the world carries no body for the protocol its port runs"
                );
            }
        }
        self.unworkable = self.still_held(&self.unworkable, held.iter().map(|(t, _)| *t), planned);
        let now_ms = self.clock.sim_time_ms();
        let transition = if self.unworkable.is_empty() && self.unworkable_chargers.is_empty() {
            self.alarms
                .clear(&AlarmCode::new(PORT_PROTOCOL_MISSING_CODE), "fleet", now_ms)
        } else {
            self.alarms.raise(
                Alarm::new(
                    PORT_PROTOCOL_MISSING_CODE,
                    AlarmGrade::Warning,
                    "a task at an equipment port waits: the port has the robot run a protocol \
                     this world carries no body for — promote the solution again so the body \
                     travels with it; it clears once the world carries it",
                    "fleet",
                    now_ms,
                )
                .with_params(self.orders_held_back(self.unworkable.iter().copied()))
                .with_recovery(AlarmRecovery::Auto)
                .with_origin(AlarmOrigin::Control),
            )
        };
        if let Some(t) = transition {
            self.emit_alarm_transition(t);
        }
    }

    /// Raises [`ROBOT_PIO_MISSING_CODE`] while any pick or drop is held back for
    /// want of the robot's PIO module, and clears it when none is. Held tasks are
    /// kept the way [`judge_unroutable`](Self::judge_unroutable) keeps held drives.
    fn judge_unequipped(&mut self, held: &[(Uuid, &'static str)], planned: &HashSet<Uuid>) {
        for (task, pio) in held {
            if !self.unequipped.contains(task) {
                tracing::warn!(
                    %task,
                    module = %pio,
                    "task held: its robot lacks the PIO module the port's protocol asks for"
                );
            }
        }
        self.unequipped = self.still_held(&self.unequipped, held.iter().map(|(t, _)| *t), planned);
        let now_ms = self.clock.sim_time_ms();
        let transition = if self.unequipped.is_empty() {
            self.alarms
                .clear(&AlarmCode::new(ROBOT_PIO_MISSING_CODE), "fleet", now_ms)
        } else {
            self.alarms.raise(
                Alarm::new(
                    ROBOT_PIO_MISSING_CODE,
                    AlarmGrade::Warning,
                    "a pick or drop waits: its robot lacks the PIO module the port's protocol \
                     asks for — fit the module; the payload may be aboard, so the work does not \
                     move to another robot, and is held for a person before long",
                    "fleet",
                    now_ms,
                )
                .with_params(self.orders_held_back(self.unequipped.iter().copied()))
                .with_recovery(AlarmRecovery::Auto)
                .with_origin(AlarmOrigin::Control),
            )
        };
        if let Some(t) = transition {
            self.emit_alarm_transition(t);
        }
    }

    /// The PIO module `allocation`'s robot lacks for its task: a pick or drop at
    /// a port whose protocol the robot runs, against the world in force. `None`
    /// when the robot carries it, by what it may use now (see ADR-088), or the
    /// task needs none.
    ///
    /// Admission and the first allocation already ask for the module, but only
    /// of the world in force then; a robot bound to the mission is not asked
    /// again when a later world brings a protocol.
    fn pio_missing(&self, allocation: &Allocation, inputs: &[RobotInput]) -> Option<&'static str> {
        let world = self.world.as_ref()?;
        let task_id = TaskId::from_uuid(allocation.task_id);
        let task = self.missions.iter().find_map(|m| m.dag().task(task_id))?;
        let acts = [StepKind::Pick, StepKind::Drop].map(StepKind::action_task_type);
        if !acts.contains(&Some(task.task_type())) {
            return None;
        }
        let pio = world.pio_capability_of(task.target()?)?;
        let robot = inputs.iter().find(|i| i.robot_id == allocation.robot_id)?;
        (!self.usable_capabilities(robot).has(pio)).then_some(pio)
    }

    /// Holds the work no robot was given for want of a PIO module that a robot
    /// of the roster has not announced within [`ANNOUNCE_GRACE_MS`]: such work
    /// has no robot for [`Self::pio_missing`] to judge. Work another robot
    /// could take on what it may use now is not held; a robot the site has
    /// taken out of service is no such robot, as allocation does not give it work.
    ///
    /// [`ANNOUNCE_GRACE_MS`]: crate::readiness::ANNOUNCE_GRACE_MS
    pub(super) fn hold_for_unannounced_pio(
        &mut self,
        tasks: &[TaskView],
        planned: &HashSet<Uuid>,
        inputs: &[RobotInput],
        held: &mut HeldBack,
    ) {
        let unequipped = &self.unequipped;
        self.unannounced_pio
            .retain(|task| unequipped.contains(task));
        let late: Vec<&RobotInput> = inputs
            .iter()
            .filter(|i| {
                !i.silent
                    && self
                        .readiness
                        .get(&i.robot_id)
                        .is_some_and(|r| r.unannounced)
                    && !self.announcing_soon(i.robot_id)
            })
            .collect();
        let (docks, payloads) = if late.is_empty() {
            (WantedDocks::default(), Vec::new())
        } else {
            (self.wanted_docks(), self.wanted_payloads())
        };
        for task in tasks.iter().filter(|t| !planned.contains(&t.task_id)) {
            // Work held so an earlier tick stands only while this tick holds it
            // again; work held for its robot's want stays as that rule keeps it.
            if self.unannounced_pio.remove(&task.task_id) {
                self.unequipped.remove(&task.task_id);
            }
            if late.is_empty() {
                continue;
            }
            let all = |caps: &Capabilities| {
                task.required_capabilities
                    .iter()
                    .all(|c| caps.has(c.as_str()))
            };
            let could_by_now = |i: &RobotInput| {
                !i.silent
                    && self.robot_in_service(i)
                    && all(&self.work_capabilities(i, &docks, &payloads))
            };
            let could_by_roster = |i: &&RobotInput| {
                let roster = i.capabilities.clone();
                all(&self.with_docks_and_payloads(roster, i, &docks, &payloads))
            };
            if inputs.iter().any(could_by_now) || !late.iter().any(could_by_roster) {
                continue;
            }
            let pio = [capability::PIO_RF, capability::PIO_IR]
                .into_iter()
                .find(|cap| {
                    task.required_capabilities
                        .iter()
                        .any(|c| c.as_str() == *cap)
                });
            if let Some(pio) = pio {
                self.unannounced_pio.insert(task.task_id);
                held.unequipped.push((task.task_id, pio));
            }
        }
    }

    /// The tasks held after this tick: those `held` now, and those held before
    /// that this tick did not offer again and that still wait to start. Work held for a
    /// person waits for them, whatever kept it from going out.
    fn still_held(
        &self,
        before: &HashSet<Uuid>,
        held: impl Iterator<Item = Uuid>,
        planned: &HashSet<Uuid>,
    ) -> HashSet<Uuid> {
        let waiting: Vec<Uuid> = before
            .iter()
            .copied()
            .filter(|task| !planned.contains(task) && self.waits_to_start(*task))
            .filter(|task| {
                let mission = self.mission_of_task(*task);
                !mission.is_some_and(|m| self.held.contains_key(&m))
            })
            .collect();
        held.chain(waiting).collect()
    }

    /// Whether `task_uuid` is a pending task of a running mission: work that will
    /// still be offered for allocation. A cancelled mission can leave its
    /// unstarted tasks pending; they wait for nothing.
    pub(super) fn waits_to_start(&self, task_uuid: Uuid) -> bool {
        let task_id = TaskId::from_uuid(task_uuid);
        self.missions.iter().any(|mission| {
            mission.state() == MissionState::Running
                && mission
                    .dag()
                    .task(task_id)
                    .is_some_and(|task| task.state() == TaskState::Pending)
        })
    }

    /// Plan a route for a freshly-allocated task (when a world is configured):
    /// snap the robot pose to an origin node, route to the task's target node,
    /// store the waypoints for per-hop gating, and attach them to the dispatched
    /// spec. On no world / no target the spec passes through unchanged. `None`
    /// where no route reaches the target, as the robot would find a way of its own
    /// through what the world keeps it out of, and while the way to the route's
    /// first node is held (see [`Self::first_leg_held`]): nothing is to go out.
    pub(super) fn plan_and_attach_route(
        &mut self,
        robot_id: Uuid,
        spec: TaskSpec,
        inputs: &[RobotInput],
    ) -> Option<TaskSpec> {
        let (spec, unsent) = self.try_plan_route(robot_id, spec, inputs);
        unsent.is_none().then_some(spec)
    }

    /// Closes in `req` the doors `task`'s robot could not open in front of on
    /// earlier tries (ADR-102).
    fn keep_round_doors(&self, world: &WorldContext, task: Uuid, req: &mut PlanRequest) {
        if let Some(avoid) = self.door_detours.get(&task) {
            req.closed_links.extend(world.door_links(avoid));
            req.closed_links.sort();
            req.closed_links.dedup();
        }
    }

    /// Plans `task`'s `req` (see [`Self::plan_round_lanes`]) keeping off what
    /// it was sent round. Sending a task round robots in its way is to
    /// wait less, never to leave it no way: where no route keeps off them, as
    /// where its robot stopped past the turn the way round took, it is planned
    /// through them and waits behind those robots as any other drive does, and
    /// is no longer kept off them. See ADR-103.
    fn plan_sent_round(
        &mut self,
        task: Uuid,
        req: &PlanRequest,
        toward: Vec<String>,
    ) -> Result<ExecutionPlan, PlanError> {
        let Some(round) = self.kept_off_sent_round(task, req) else {
            return self.plan_round_lanes(req, toward);
        };
        if let Ok(plan) = self.plan_round_lanes(&round, toward.clone()) {
            return Ok(plan);
        }
        let through = self.plan_round_lanes(req, toward)?;
        tracing::info!(%task, "no way round the robots it was sent round: planned through them");
        self.reroutes.remove(&task);
        Ok(through)
    }

    /// `req` with the nodes and links `task` was sent round closed too: robots barred
    /// them with no way on in its way (ADR-103). `None` when it was sent round
    /// none. A robot on such a link has no way round from its far end.
    fn kept_off_sent_round(&self, task: Uuid, req: &PlanRequest) -> Option<PlanRequest> {
        let (off, world) = (self.reroutes.get(&task)?, self.world.as_ref()?);
        let (nodes, links) = world.closed_by(off);
        let mut round = req.clone();
        round.closed_nodes.extend(nodes);
        if !sets_off_clear(&req.origin, req.arriving_from.as_deref(), off) {
            round.closed_nodes.push(req.origin.clone());
        }
        round.closed_nodes.sort();
        round.closed_nodes.dedup();
        round.closed_links.extend(links);
        round.closed_links.sort();
        round.closed_links.dedup();
        Some(round)
    }

    /// [`plan_and_attach_route`](Self::plan_and_attach_route), with why the move
    /// does not go out handed back beside the unchanged spec. Nothing to plan from
    /// (no world, no target, a robot not reporting or not near the network) is no
    /// such reason.
    pub(super) fn try_plan_route(
        &mut self,
        robot_id: Uuid,
        spec: TaskSpec,
        inputs: &[RobotInput],
    ) -> (TaskSpec, Option<Unsent>) {
        // Never held behind idle robots, with none to keep off.
        match self.plan_route_round_idle(robot_id, spec, inputs, &BTreeMap::new()) {
            Routed::Planned(spec) | Routed::BehindIdle(spec, _) => (spec, None),
            Routed::Failed(spec, why) => (spec, Some(Unsent::NoRoute(why))),
            Routed::NotYet(spec) => (spec, Some(Unsent::NotYet)),
            Routed::Refused(spec) => (spec, Some(Unsent::Refused)),
        }
    }

    /// [`try_plan_route`](Self::try_plan_route) keeping off `idle`, the nodes
    /// idle robots with no wait node to go to stand on (see
    /// [`Self::idle_with_nowhere`]), all but the robot's own. Where no route
    /// keeps off them, the drive is held behind the robots its route would run
    /// through ([`Routed::BehindIdle`]) rather than sent up to them: nothing
    /// moves them, so it would stand there, in the way of others. A drive that
    /// runs through no such robot is planned as ever. See ADR-104.
    fn plan_route_round_idle(
        &mut self,
        robot_id: Uuid,
        mut spec: TaskSpec,
        inputs: &[RobotInput],
        idle: &BTreeMap<String, Uuid>,
    ) -> Routed {
        if self.waits_out_refusal(spec.task_id, robot_id) {
            return Routed::Refused(spec);
        }
        // A robot may be sent before traffic has asked for what those on the floor would meet.
        self.refresh_node_pairs(inputs);
        let req = {
            let Some(world) = self.world.as_ref() else {
                return Routed::Planned(spec);
            };
            let Some(target) = bound_for(&spec).map(str::to_owned) else {
                return Routed::Planned(spec);
            };
            let Some(input) = inputs.iter().find(|i| i.robot_id == robot_id) else {
                return Routed::Planned(spec);
            };
            let Some(from) = input.place_now().filter(|_| may_be_sent(input)) else {
                return Routed::NotYet(spec);
            };
            let start = world.start_toward(input, &target);
            let along = start.as_ref().and_then(|(_, behind)| behind.as_deref());
            if !held_at_node(world, input, from, along) && !self.shadow_judges(input) {
                return Routed::NotYet(spec);
            }
            let Some((origin, link_from)) = start else {
                // Standing where it can set off for no node without turning: the
                // stranded alarm names it; no route is better than one that turns.
                return Routed::Failed(
                    spec,
                    PlanError::UnknownNode(format!(
                        "where robot {robot_id} stands, no way to its target begins"
                    )),
                );
            };
            // A robot that joins links is told the link it stands on: the route
            // starts at that link's start node, already behind it.
            // A route ends at a node: a port is planned to as the node it stands at.
            let to = world.ports.node_of(&target).to_owned();
            let mut req = world.plan_request(spec.task_id, robot_id, origin, to, &Reach::of(input));
            req.arriving_from.clone_from(&link_from);
            let (joined, behind) = if joins_links(input) {
                (link_from, None)
            } else {
                (None, link_from)
            };
            self.keep_round_doors(world, spec.task_id, &mut req);
            let toward = world.lane_links_toward(&self.standing_nodes(robot_id, inputs));
            Some((req, toward, from, joined, behind))
        };
        let Some((req, toward, from, joined, behind)) = req else {
            return Routed::Planned(spec);
        };

        let in_way: BTreeMap<&str, Uuid> = idle
            .iter()
            .filter(|(node, robot)| **robot != robot_id && **node != req.origin)
            .map(|(node, robot)| (node.as_str(), *robot))
            .collect();
        let planned = if in_way.is_empty() {
            self.plan_sent_round(spec.task_id, &req, toward)
        } else {
            let mut round = req.clone();
            round
                .closed_nodes
                .extend(in_way.keys().map(|node| (*node).to_owned()));
            round.closed_nodes.sort();
            round.closed_nodes.dedup();
            match self.plan_sent_round(spec.task_id, &round, toward.clone()) {
                Ok(plan) => Ok(plan),
                Err(_) => match self.plan_sent_round(spec.task_id, &req, toward) {
                    Ok(plan) => {
                        let mut behind: Vec<Uuid> = plan
                            .waypoints
                            .iter()
                            .filter_map(|node| in_way.get(node.as_str()).copied())
                            .collect();
                        behind.sort_unstable();
                        behind.dedup();
                        if !behind.is_empty() {
                            return Routed::BehindIdle(spec, behind);
                        }
                        Ok(plan)
                    }
                    Err(why) => Err(why),
                },
            }
        };
        let mut plan = match planned {
            Ok(plan) => plan,
            Err(why) => return Routed::Failed(spec, why),
        };
        spec.starts_on_link = joined.is_some();
        if let Some(behind) = joined {
            plan.waypoints.insert(0, behind);
        }
        let first = usize::from(spec.starts_on_link);
        if let Some(input) = inputs.iter().find(|i| i.robot_id == robot_id)
            && let Some(leg) = self.first_leg_held(input, &plan.waypoints, first, inputs)
        {
            self.first_legs.insert(robot_id, leg);
            return Routed::NotYet(spec);
        }
        self.first_legs.remove(&robot_id);
        let spec = self.attach_route(robot_id, spec, &plan.waypoints, from, inputs);
        if let Some(head) = self.route_heads.get_mut(&robot_id) {
            head.behind = behind;
        }
        Routed::Planned(spec)
    }

    /// Stores `waypoints` as the route `robot_id` drives for `spec`, given to it
    /// where it stands at `from`, and attaches it to `spec` with what goes with
    /// it: the points to follow, the doors on it, how far the robot is let go
    /// and the layout it was planned on.
    pub(super) fn attach_route(
        &mut self,
        robot_id: Uuid,
        mut spec: TaskSpec,
        waypoints: &[String],
        from: (f64, f64),
        inputs: &[RobotInput],
    ) -> TaskSpec {
        // A robot refuses a route without the layout it was planned on. See ADR-087.
        spec.layout = self.layout_ref();
        // The route's head keeps the name the dispatch gives it, and every
        // release of the route carries it, so the robot can tell it is for the
        // route it holds. See ADR-113.
        self.take_sent_route(
            robot_id,
            spec.task_id,
            waypoints.to_vec(),
            from,
            spec.attempt,
            RouteSent::of(&spec),
        );
        if spec.starts_on_link
            && let Some(head) = self.route_heads.get_mut(&robot_id)
        {
            head.past_first = true;
        }
        // The node-id chain is the fleet-side truth (per-hop gating, the
        // fanout); the coordinate chain rides along for adapters that can follow
        // waypoints (the stub sim) — ids alone are useless to a robot that has no
        // world to resolve them against.
        //
        // No world means no coordinates to resolve the id chain into — the ids
        // above are the fleet-side truth either way, so an empty point list is the
        // honest answer rather than a panic. Reaching this with
        // `self.world == None` needs a planner that routed without one.
        //
        // Each link is laid out along its shape, so a curved one is followed as a
        // polyline rather than cut across (ADR-096 D6).
        let points: Vec<[f64; 2]> = self.world.as_ref().map_or_else(Vec::new, |world| {
            let graph = &world.graph;
            let mut points: Vec<[f64; 2]> = waypoints
                .first()
                .and_then(|id| graph.get_node(id))
                .map(|n| vec![[n.position.x, n.position.y]])
                .unwrap_or_default();
            for pair in waypoints.windows(2) {
                match graph.shape(&pair[0], &pair[1]) {
                    Some(shape) => points.extend(shape.points.iter().skip(1)),
                    None => points.extend(
                        graph
                            .get_node(&pair[1])
                            .map(|n| [n.position.x, n.position.y]),
                    ),
                }
            }
            points
        });
        spec.route = waypoints.to_vec();
        // The doors on the route go with it: the robot opens each in front and
        // closes it behind. See ADR-102.
        spec.doors = self
            .world
            .as_ref()
            .map_or_else(Vec::new, |world| world.door_passes(waypoints));
        if spec.doors.is_empty() {
            self.task_doors.remove(&spec.task_id);
        } else {
            self.task_doors.insert(
                spec.task_id,
                spec.doors.iter().map(|d| d.equipment_id.clone()).collect(),
            );
        }
        // A robot that drives by releases is let go at first only as far as no
        // zone stops it: traffic has not judged the zones ahead yet. What it is let
        // drive is its own from now, for the drive shadow of the robots sent off
        // after it this tick. See ADR-103.
        let holds = self.holds_of_others(robot_id, inputs);
        let release = inputs
            .iter()
            .find(|input| input.robot_id == robot_id && drives_by_release(input))
            .zip(self.world.as_ref())
            .map(|(input, world)| {
                let shadows = self.shadows();
                let nodes = self.site.release_nodes;
                let release =
                    world.first_release(input, from, &spec, waypoints, &holds, shadows, nodes);
                let first = usize::from(spec.starts_on_link);
                let let_on: Vec<Place> = self
                    .way_onto(input, waypoints, first)
                    .into_iter()
                    .chain(
                        (first + 1..=release.until)
                            .filter_map(|i| whole_link(world.drawn(), waypoints, i)),
                    )
                    .collect();
                (release, let_on)
            });
        let release = release.map(|(release, let_on)| {
            hold_let_on(
                &mut self.robot_places,
                &mut self.shadow_held,
                robot_id,
                let_on.into_iter(),
            );
            release
        });
        // Sent again on the same route, the robot may hold the release of an earlier
        // send, which another robot's holds since do not take back.
        let held = self.releases.get(&robot_id).cloned();
        let release = release.map(|new| {
            held.filter(|held| {
                held.task == new.task
                    && held.attempt == new.attempt
                    && held.route_hash == new.route_hash
                    && held.until > new.until
            })
            .unwrap_or(new)
        });
        spec.released_until = release
            .as_ref()
            .map(|r| u32::try_from(r.until).unwrap_or(u32::MAX));
        if let Some(release) = release {
            self.releases.insert(robot_id, release);
        } else {
            self.releases.remove(&robot_id);
        }
        spec.parameters
            .insert("route".to_string(), serde_json::json!(waypoints));
        spec.parameters
            .insert("route_points".to_string(), serde_json::json!(points));
        spec
    }

    /// Plans `req` keeping round the lane links `toward` (see
    /// [`World::lane_links_toward`]) where there is a way round, and through
    /// them, to wait at the lane's start, where there is none.
    fn plan_round_lanes(
        &mut self,
        req: &PlanRequest,
        toward: Vec<String>,
    ) -> Result<ExecutionPlan, PlanError> {
        if !toward.is_empty() {
            let mut round = req.clone();
            round.closed_links.extend(toward);
            round.closed_links.sort();
            round.closed_links.dedup();
            if let Ok(plan) = self.planner.plan(&round) {
                return Ok(plan);
            }
        }
        self.planner.plan(req)
    }

    /// Confirm a dispatched task was accepted: move it `Pending → Assigned →
    /// Dispatched` and record which robot is executing it (for hard cancel).
    ///
    /// The robot's report that it runs the task can be read before its answer, and
    /// moves and binds the task by itself (see [`Self::reconcile_mission_progress`]).
    /// The route sent is noted then too, while the task is that robot's on the try
    /// the route was planned for: the report does not say it.
    ///
    /// Work called off before the answer came is not taken up. Its robot was told to
    /// stop, and is told again while it reports the work (see
    /// [`Self::judge_reported_task`]). It keeps the way it was sent until it says it is
    /// off it (see [`Self::clear_route`]).
    pub fn confirm_dispatch(&mut self, task_uuid: Uuid, robot_id: Uuid) {
        self.awaited_answers.remove(&task_uuid);
        self.said_on.insert(robot_id, task_uuid);
        self.refusals.remove(&task_uuid);
        if let Some(boot) = self.robot_boot.get(&robot_id) {
            self.task_boot.insert(task_uuid, boot.clone());
        }
        for moves in [
            &mut self.park_moves,
            &mut self.wait_moves,
            &mut self.rejoin_moves,
        ] {
            if let Some(park) = moves.get_mut(&robot_id)
                && park.task == task_uuid
            {
                park.accepted = true;
                return;
            }
        }
        // Charge cycle: a confirmed dispatch advances the stage past its
        // awaiting-acceptance gate (so it stops being re-emitted next tick).
        if let Some(a) = self.charge_assignments.get_mut(&robot_id) {
            if a.nav_task == task_uuid && a.stage == ChargeStage::Dispatching {
                a.stage = ChargeStage::EnRoute;
                return;
            }
            if a.charge_task == task_uuid && a.stage == ChargeStage::Docking {
                a.stage = ChargeStage::Charging;
                return;
            }
        }
        if self.is_own_task(robot_id, task_uuid) {
            return;
        }
        // The route held for the robot, where it was planned for this task: kept
        // on the task, a restart takes back the very route the robot drives, and
        // the robot's word on how far it has got reads the same nodes.
        let planned = self
            .route_heads
            .get(&robot_id)
            .filter(|head| head.task == task_uuid)
            .and_then(|head| {
                let route = self.routes.get(&robot_id).filter(|r| !r.is_empty())?;
                Some((route.clone(), head.sent.clone()))
            });
        let at_work = self.reported_at_work(task_uuid, robot_id);
        let called_off = self.is_called_off(task_uuid);
        if called_off || self.find_task(task_uuid).is_none() {
            self.end_route(robot_id, task_uuid);
        }
        let signalled = self
            .find_task(task_uuid)
            .is_some_and(|t| self.trades_signals(t));
        let port_senses = self
            .find_task(task_uuid)
            .is_some_and(|t| self.port_senses(t));
        let Some(task) = self.find_task_mut(task_uuid) else {
            return;
        };
        // Failed work goes out again as pending. An answer that finds it failed came
        // too late, and would bring back what the fleet has ended.
        task.note_never_had(false);
        let assigned = !called_off && task.state() == TaskState::Pending && task.assign().is_ok();
        if assigned {
            let _ = task.dispatch();
            task.note_signalled(signalled);
            task.note_port_senses(port_senses);
        }
        if let Some((route, sent)) = planned
            && (assigned || at_work)
        {
            task.record_sent_route(route, sent);
        }
        let robots = &self.mission_robot;
        self.never_picked_up
            .retain(|drop| robots.get(drop) != Some(&robot_id));
        if assigned {
            self.task_robot.insert(task_uuid, robot_id);
            // First accepted dispatch binds the mission to this robot; later
            // legs follow it (`or_insert` — the binding never moves mid-mission).
            // The entry may already be set if the order pinned a robot at intake;
            // `or_insert` respects that binding.
            if let Some(mission_id) = self.mission_of_task(task_uuid) {
                self.mission_robot.entry(mission_id).or_insert(robot_id);
                self.kept_for_robot.remove(&mission_id);
                self.note_taken_again(mission_id, robot_id);
            }
        }
    }

    /// Whether the fleet called `task` off, by itself or with its mission: one that never
    /// went out, or whose answer is still to come, stays pending in a mission that ended.
    pub(super) fn is_called_off(&self, task: Uuid) -> bool {
        let id = TaskId::from_uuid(task);
        self.missions.iter().any(|mission| {
            mission.dag().task(id).is_some_and(|task| {
                task.state() == TaskState::Cancelled || mission.state().is_terminal()
            })
        })
    }

    /// Whether `robot`'s own report, read before its answer to the dispatch of
    /// `task`, has it at work on it: the task is bound to it and under way, on the
    /// try the route held for the robot was planned for.
    pub(super) fn reported_at_work(&self, task: Uuid, robot: Uuid) -> bool {
        self.task_robot.get(&task) == Some(&robot)
            && self.find_task(task).is_some_and(|found| {
                let head = self.route_heads.get(&robot).filter(|h| h.task == task);
                found.state() == TaskState::InProgress
                    && head.is_none_or(|head| head.attempt == found.attempt())
            })
    }

    /// The dispatch of a pending task, typed against the world in force: its
    /// target bound to a node or a port, and a pick or drop at an equipment port
    /// carrying the work there. A drive to a contact node carries the work that
    /// waits there too, so the robot knows before it arrives whether to stop at
    /// the entry node for the handshake (ADR-094). `Some(Err)` for a task at a
    /// port whose protocol body the world lacks, and for the drive to it: a drive
    /// that carried no step would read as work without a handshake and go into
    /// the dock.
    pub(super) fn pending_task_spec(
        &self,
        task_uuid: Uuid,
    ) -> Option<Result<TaskSpec, Unworkable>> {
        let task_id = TaskId::from_uuid(task_uuid);
        for mission in &self.missions {
            if let Some(task) = mission.dag().task(task_id) {
                // Carry the mission grouping and verbatim source on the dispatch
                // (ADR-052): a conduit robot receives which mission its task
                // serves and the original mission JSON — fidelity a flat VDA5050
                // Order drops. The task itself holds neither (the mission owns
                // the DAG); its dependencies it already carries via `to_task_spec`.
                return (task.state() == TaskState::Pending).then(|| {
                    let mut spec = task
                        .to_task_spec(|place| {
                            self.world.as_ref().map_or_else(
                                || TaskBinding::node(place),
                                |world| world.binding_of(place),
                            )
                        })
                        .with_mission(mission.id().as_uuid());
                    let source = &mission.spec().source;
                    if !source.is_null() {
                        spec = spec.with_mission_source(source.clone());
                    }
                    // Tag the dispatch with the upstream order it serves (ADR-052):
                    // VDA5050 collapses the order wrapper, a conduit dispatch carries it.
                    if let Some(external_id) = self.orders.external_id_for_mission(mission.id()) {
                        spec = spec.with_external_id(external_id);
                    }
                    let direction = match task.task_type() {
                        t if Some(t) == StepKind::Pick.action_task_type() => {
                            Some(TransferDirection::Receive)
                        }
                        t if Some(t) == StepKind::Drop.action_task_type() => {
                            Some(TransferDirection::Deliver)
                        }
                        _ => None,
                    };
                    if let (Some(direction), Some(place), Some(world)) =
                        (direction, task.target(), self.world.as_ref())
                        && let Some(mut step) = world.equipment_step(place, direction)?
                    {
                        step.midway = task.is_midway();
                        spec = spec.with_equipment(step);
                    }
                    if task.task_type() == NAVIGATE
                        && let (Some(node), Some(world)) = (task.target(), self.world.as_ref())
                    {
                        match Self::work_ahead(mission, task_id, node, world)? {
                            Some(step) => spec = spec.with_equipment(step),
                            // No pick or drop at a dock's stand: what is done there,
                            // such as a work instruction, is done outside, at the
                            // entry node. See ADR-094.
                            None => {
                                if let Some(entry) = world.dock_entry(node) {
                                    spec.target = Some(TaskBinding::node(entry));
                                }
                            }
                        }
                    }
                    // The layout the dispatch is planned on, also for a task that
                    // does not drive: a robot with another switched on refuses it.
                    // See ADR-087.
                    spec.layout = self.layout_ref();
                    Ok(spec)
                });
            }
        }
        None
    }

    /// The work at an equipment port that the drive `nav` to `node` leads to: the
    /// pick or drop done at that stand, before the next drive, that works a port
    /// whose contact node is `node`. Other work at the stand ahead of it, such as a
    /// work instruction, does not part the drive from it: without the block the
    /// robot would drive on into the dock with no handshake. `Ok(None)` when the
    /// drive leads to no such work.
    ///
    /// # Errors
    /// As [`WorldContext::equipment_step`].
    fn work_ahead(
        mission: &Mission,
        nav: TaskId,
        node: &str,
        world: &WorldContext,
    ) -> Result<Option<EquipmentStep>, Unworkable> {
        let mut at_stand = vec![nav];
        let mut seen = 0;
        while seen < at_stand.len() {
            let done = at_stand[seen];
            seen += 1;
            for next in mission.dag().tasks() {
                if !next.dependencies().contains(&done) || next.task_type() == NAVIGATE {
                    continue;
                }
                let direction = match next.task_type() {
                    t if Some(t) == StepKind::Pick.action_task_type() => TransferDirection::Receive,
                    t if Some(t) == StepKind::Drop.action_task_type() => TransferDirection::Deliver,
                    _ => {
                        if !at_stand.contains(&next.id()) {
                            at_stand.push(next.id());
                        }
                        continue;
                    }
                };
                let Some(place) = next.target() else {
                    continue;
                };
                if let Some(step) = world.equipment_step(place, direction)?
                    && step.contact_node == node
                {
                    return Ok(Some(step));
                }
            }
        }
        Ok(None)
    }

    /// Notes that `robot_id` does not have the work `task_uuid` decided for it: the dispatch
    /// did not go out, the robot refused it, or was heard since without it. The route and
    /// release the decision took for it are let go while still that task's, and so is the
    /// way kept for the robot meanwhile, unless the robot last said it is on that task: it
    /// is then this dispatch it does not have, and an earlier one it drives, or does not say
    /// where it stands: it may have had the work and lost it. They stand for
    /// a robot only once it has taken the work; kept, they would hold nodes no robot
    /// drives to, or stand in for the route of work the robot is running. The task stays as
    /// it was and is offered again.
    pub fn dispatch_not_taken(&mut self, task_uuid: Uuid, robot_id: Uuid) {
        if let Some(task) = self.find_task_mut(task_uuid) {
            task.note_never_had(true);
        }
        self.let_dispatch_go(task_uuid, robot_id);
    }

    /// Lets go what the dispatch of `task_uuid` took for `robot_id`, as
    /// [`Self::dispatch_not_taken`] says, where nobody says whether the robot had the work.
    pub(super) fn let_dispatch_go(&mut self, task_uuid: Uuid, robot_id: Uuid) {
        self.awaited_answers.remove(&task_uuid);
        if self
            .route_heads
            .get(&robot_id)
            .is_some_and(|head| head.task == task_uuid)
        {
            self.clear_route(robot_id);
        }
        if !self.unplaced.contains(&robot_id) {
            self.drop_way_of(task_uuid, robot_id);
        }
    }

    /// Notes that the work `task` never went out to `robot`, after its answer was waited for:
    /// [`Self::dispatch_not_taken`], and an order called off meanwhile waits for it no more.
    pub fn dispatch_not_sent(&mut self, task: Uuid, robot: Uuid) {
        self.dispatch_not_taken(task, robot);
        self.let_go_withdrawn(robot, task);
    }

    /// Lets the way kept for `robot` go where it is `task`'s, unless the robot last said it
    /// is on that task.
    fn drop_way_of(&mut self, task: Uuid, robot: Uuid) {
        let its = self.unheard_ways.get(&robot);
        if self.said_on.get(&robot) != Some(&task) && its.is_some_and(|way| way.task == task) {
            self.unheard_ways.remove(&robot);
        }
    }

    /// Notes that `robot_id` refused the dispatch of `task_uuid`, giving
    /// `reason`. The work stays as it was, its order open: it is offered again
    /// once the wait is over, the wait doubling with each refusal, and a robot
    /// that keeps refusing raises [`DISPATCH_REFUSED_CODE`]. A robot refuses
    /// what it cannot run as sent, so sending again at once only repeats the
    /// refusal.
    ///
    /// A refused rejoin is not sent again: the robot judged it out of its reach
    /// or a turn away, and is left to a person. See ADR-107.
    ///
    /// A dispatch refused as another route than the one held
    /// ([`ROUTE_DIFFERS`]) is no refusal of the work: the robot runs this very
    /// task on a route it took before, with the answer lost. The work is taken
    /// as accepted, the route planned for this dispatch let go, and the robot
    /// asked for the route it holds (see [`Self::ask_routes`]). See ADR-113.
    pub fn refuse_dispatch(&mut self, task_uuid: Uuid, robot_id: Uuid, reason: &str) {
        self.dispatch_not_taken(task_uuid, robot_id);
        // Its own word that it did not take the work says that it drove none of it.
        self.drop_way_of(task_uuid, robot_id);
        if reason == ROUTE_DIFFERS {
            tracing::warn!(robot = %robot_id, task = %task_uuid, "the robot runs the task on another route than the one sent: taken as accepted, its route is asked for");
            self.confirm_dispatch(task_uuid, robot_id);
            return;
        }
        self.let_go_withdrawn(robot_id, task_uuid);
        if self
            .rejoin_moves
            .get(&robot_id)
            .is_some_and(|rejoin| rejoin.task == task_uuid)
        {
            tracing::warn!(robot = %robot_id, task = %task_uuid, %reason, "the robot refused to be brought back onto the network: it is left to a person");
            self.rejoin_moves.remove(&robot_id);
            self.rejoin_refused.insert(robot_id);
            return;
        }
        let now = self.clock.sim_time_ms();
        let before = self.refusals.remove(&task_uuid);
        // After a stop of its own, only the same reason again is the same refusal.
        let goes_on = |r: &Refusal| r.robot == robot_id && (!r.unasked || r.reason == reason);
        let refusal = if let Some(r) = before.filter(goes_on) {
            let same = r.reason == reason;
            // Asked out of its turn, it is asked again at the pace it had come to.
            let early = !r.unasked && now < r.next_ms;
            let wait_ms = match (r.unasked, early) {
                (true, _) => REFUSAL_RETRY_FIRST_MS,
                (false, true) => r.wait_ms,
                (false, false) => (r.wait_ms * 2).min(REFUSAL_RETRY_MAX_MS),
            };
            Refusal {
                reason: reason.to_owned(),
                reason_since_ms: if same { r.reason_since_ms } else { now },
                last_ms: now,
                wait_ms,
                next_ms: if early { r.next_ms } else { now + wait_ms },
                seen_ms: now,
                unasked: false,
                ..r
            }
        } else {
            tracing::warn!(robot = %robot_id, task = %task_uuid, %reason, "the robot refused the dispatch; offered again later");
            Refusal {
                robot: robot_id,
                reason: reason.to_owned(),
                since_ms: now,
                reason_since_ms: now,
                last_ms: now,
                wait_ms: REFUSAL_RETRY_FIRST_MS,
                next_ms: now + REFUSAL_RETRY_FIRST_MS,
                seen_ms: now,
                unasked: false,
            }
        };
        self.refusals.insert(task_uuid, refusal);
    }

    /// Whether `task` is not to go out to `robot` yet, which refused it and has not waited
    /// out the time after that. Noted as offered to it all the same (see
    /// [`Self::pace_refused`]).
    ///
    /// Asked before a way is planned for the work: decided and then not sent, the way would
    /// hold nodes no robot drives to, against the robots sent off after it this tick and all
    /// of them in the next.
    fn waits_out_refusal(&mut self, task: Uuid, robot: Uuid) -> bool {
        let waits = self.is_refused_yet(task, robot);
        if waits {
            self.offered_refused.insert(task, robot);
        }
        waits
    }

    fn is_refused_yet(&self, task: Uuid, robot: Uuid) -> bool {
        let refusal = self.refusals.get(&task).filter(|r| r.robot == robot);
        let now = self.clock.sim_time_ms();
        refusal.is_some_and(|r| !r.is_due(now, self.may_be_held_for(task, robot)))
    }

    /// Whether `robot` may have the payload of the mission of `task` by any judgement a
    /// refusal holds that by (see [`Self::hold_refused_work`]).
    fn may_be_held_for(&self, task: Uuid, robot: Uuid) -> bool {
        self.mission_of_task(task).is_some_and(|mission| {
            self.may_carry(mission).is_some() || self.step_left_in_dock(mission, robot).is_some()
        })
    }

    /// The robots given something this tick: those of `dispatches`, and those that wait out
    /// a refusal of what they were given.
    pub(super) fn robots_given(&self, dispatches: &[DispatchIntent]) -> HashSet<Uuid> {
        let sent = dispatches.iter().map(|d| d.robot_id);
        sent.chain(self.offered_refused.values().copied()).collect()
    }

    /// Holds back this tick's dispatches of work a robot refused until its
    /// wait is over, keeps [`DISPATCH_REFUSED_CODE`] and leaves a robot that stands under it
    /// out of the work ([`Self::leave_out_refuser`]). A refusal is forgotten
    /// once its work went out, ended or went to another robot, and as
    /// [`Self::outlasts_a_pause`] says while it is not offered. Work decided and not sent,
    /// as while the ledger does not hold it yet, is not refused meanwhile.
    ///
    /// What is held back here drives no way: work that does was kept from being planned (see
    /// [`Self::waits_out_refusal`]).
    pub(super) fn pace_refused(
        &mut self,
        inputs: &[RobotInput],
        dispatches: &mut Vec<DispatchIntent>,
    ) {
        let now = self.clock.sim_time_ms();
        let mut offered = std::mem::take(&mut self.offered_refused);
        offered.extend(dispatches.iter().map(|d| (d.task_uuid, d.robot_id)));
        // Sent again, its answer still to come, it is offered all the same.
        offered.extend(self.awaited_answers.iter().map(|(t, r)| (*t, *r)));
        let mut refusals = std::mem::take(&mut self.refusals);
        refusals.retain(|task, r| {
            let stands = if offered.get(task) == Some(&r.robot) {
                // Due a tick ago already, it did not go out then.
                let awaited = self.awaited_answers.contains_key(task);
                if !awaited && r.is_due(r.seen_ms, self.may_be_held_for(*task, r.robot)) {
                    r.pass_over(now);
                }
                true
            } else {
                self.outlasts_a_pause(*task, r, inputs)
            };
            r.seen_ms = now;
            stands
        });
        self.refusals = refusals;
        dispatches.retain(|d| !self.is_refused_yet(d.task_uuid, d.robot_id));

        let mut kept_refusing = Vec::new();
        let mut refusing: BTreeMap<Uuid, (Uuid, String)> = BTreeMap::new();
        for (task, r) in &self.refusals {
            let asked = offered.contains_key(task) && !r.unasked;
            if asked && r.lasted_ms() >= REFUSAL_ALARM_AFTER_MS {
                refusing.insert(r.robot, (*task, r.reason.clone()));
                kept_refusing.push((*task, r.robot));
            }
        }
        // Sent once more this tick, or still to answer, it may take it yet.
        kept_refusing.retain(|(task, _)| {
            !dispatches.iter().any(|d| d.task_uuid == *task)
                && self.sent_unanswered(*task).is_none()
        });
        let cleared: Vec<Uuid> = self
            .refusing
            .iter()
            .filter(|robot| !refusing.contains_key(robot))
            .copied()
            .collect();
        for robot in cleared {
            if let Some(t) = self.alarms.clear(
                &AlarmCode::new(DISPATCH_REFUSED_CODE),
                &robot.to_string(),
                now,
            ) {
                self.emit_alarm_transition(t);
            }
        }
        for (robot, (task, reason)) in &refusing {
            let raised = self.alarms.raise(
                Alarm::new(
                    DISPATCH_REFUSED_CODE,
                    AlarmGrade::Warning,
                    "the robot keeps refusing work sent to it — the work goes to another robot that \
                     can do it, waits for this one or for its order to be withdrawn where none \
                     can, and is held for a person where the payload may be aboard",
                    robot.to_string(),
                    now,
                )
                .with_origin(AlarmOrigin::Control)
                .with_params(alarm_params([
                    ("task", task.to_string()),
                    ("reason", reason.clone()),
                ])),
            );
            if let Some(t) = raised {
                self.emit_alarm_transition(t);
            }
        }
        self.refusing = refusing.into_keys().collect();
        for (task, robot) in kept_refusing {
            self.leave_out_refuser(task, robot, inputs);
        }
    }

    /// Whether `refusal` of `task` stands though the work is not offered this tick: only for
    /// work under way that still waits for its robot.
    ///
    /// Not asked, as while its way is not free, or as it can take no work at all, the robot
    /// does not refuse it, and the time does not count. One that could take none may take
    /// this when it is back: only the reason it gave last, given again then, is counted on
    /// from where it was ([`Self::refuse_dispatch`]). Forgotten instead, the refusals of a
    /// robot that is out of reach for a moment now and then would never last.
    ///
    /// The time does count for a robot that does not come out of a dock, while it stands by
    /// that very refusal ([`stands_by_refusing`]): it is offered nothing until a person resets
    /// it, so that what it refuses between the resets alone would never add up. Stopped by an
    /// emergency stop, or not heard, it does not stand for that.
    fn outlasts_a_pause(&self, task: Uuid, refusal: &mut Refusal, inputs: &[RobotInput]) -> bool {
        let robot = refusal.robot;
        let bound = self.mission_of_task(task).is_some_and(|m| {
            self.mission_robot.get(&m) == Some(&robot)
                && !self.held.contains_key(&m)
                && !self.withdrawn.contains_key(&m)
        });
        if !bound || !self.waits_to_start(task) {
            return false;
        }
        let input = inputs.iter().find(|i| i.robot_id == robot);
        let could = input.is_some_and(|i| i.available) && self.takes_work(robot);
        if !could {
            refusal.unasked = true;
            refusal.since_ms = refusal.reason_since_ms;
        }
        if could || !input.is_some_and(|i| stands_by_refusing(i, &refusal.reason)) {
            refusal.pass_over(self.clock.sim_time_ms());
        }
        true
    }
}

/// Whether `input`'s robot, at `from`, is held at a node until a release lets it on. Off every
/// node, or driving by no release, it would drive all of its way to a node with nothing to hold
/// it. So would one just off a node of the dock it is to work at, which first backs out `along`
/// the link that starts there.
fn held_at_node(
    world: &WorldContext,
    input: &RobotInput,
    from: (f64, f64),
    along: Option<&str>,
) -> bool {
    along.is_none() && drives_by_release(input) && world.node_at(from.0, from.1).is_some()
}

/// The alarm a robot stops itself by as it refuses, for each reason, to drive out of a dock.
/// Robots in the field raise these very codes.
const STOPS_ITSELF_BY: [(&str, &str); 3] = [
    (DEVICE_MOVES, "PIO_HALTED_IN_DOCK"),
    (LIFT_BETWEEN, "LIFT_HEIGHT_NOT_REACHED"),
    (PAYLOAD_BETWEEN, "TRANSFER_LOAD_MISMATCH"),
];

/// The alarms of an emergency stop, a person's or the fleet's.
const EMERGENCY_STOPPED_BY: [&str; 2] = ["ESTOP_REQUESTED", "INTERLOCK_ESTOP_INPUT"];

/// Whether `input`'s robot stands for nothing but that it refused, for `reason`, to drive out
/// of a dock. Its alarms tell and its fault does not: that says emergency stop for either.
fn stands_by_refusing(input: &RobotInput, reason: &str) -> bool {
    let raises = |code: &str| input.reported_alarms.iter().any(|a| a.code == code);
    let mut own = STOPS_ITSELF_BY.iter().filter(|(why, _)| *why == reason);
    !input.silent
        && own.any(|(_, code)| raises(code))
        && !EMERGENCY_STOPPED_BY.iter().any(|code| raises(code))
}

/// Where `spec` takes its robot: the port it is to pick or drop at, for the drive that leads to
/// that work as well, or else its target. A robot may stand so at the node of both that it can
/// charge there, or go on, and not begin that work.
fn bound_for(spec: &TaskSpec) -> Option<&str> {
    let step = spec.equipment.as_ref();
    let port = step.filter(|step| step.direction.is_some());
    let port = port.map(|step| step.port.as_str());
    port.or_else(|| spec.target.as_ref().map(TaskBinding::place))
}

#[cfg(test)]
mod tests;
