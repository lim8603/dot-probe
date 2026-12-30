//! The fleet's lifecycle: restoring after a restart, stopping, handing over to
//! another server, and installing or swapping the world.

use super::withdrawals::cancels_of;
use super::{
    BundleRef, CancelKind, EndReason, Ending, FleetCore, FleetPersistSnapshot, HashMap, HashSet,
    HeldOnStop, HeldOutcome, Hold, HostOrder, Interrupt, InterruptIntent, LayoutBundle,
    LearnedSince, Mission, MissionId, OrderId, OrderSource, PayloadMark, Port, ProbeEvent,
    ProcessOutcome, ReclaimOutcome, RecoveryPolicy, ReservedWorld, RobotInput, RobotTaskEvent,
    RouteGraph, SOFTWARE_UPDATE, SwapBlockers, Task, TaskState, TaskView, UnclaimedWork,
    UnstartedOnStop, Uuid, WorldContext, WorldParts, Zone, recovery_policy_for, robot_outline,
};
use crate::payload_hold::PutAway;
use crate::persist::SlotPayloadRow;
use std::cmp::Reverse;

/// Why restored work no robot reclaimed failed.
const UNCLAIMED: &str = "no robot reclaimed this work after the fleet restarted";

impl FleetCore {
    /// Bring back the work in progress a restart read from the ledger (ADR-051,
    /// ADR-077 ⑧): orders the tick had taken in with their missions, pins and
    /// why each began to end, and orders accepted but not yet taken in, which
    /// the next tick takes in.
    /// With them come the withdrawals acknowledged before the restart, carried
    /// out by the next tick that holds their order, and the tasks of orders
    /// that ended lately.
    ///
    /// Added to what the core holds rather than replacing it, so a ledger that
    /// connects after boot restores into a running fleet; an order already held
    /// is not added twice. A withdrawal is taken as given: one a tick already
    /// carried out must not be handed over again, or it ends the hold that
    /// tick may have put the order on. Restored missions under way wait for
    /// their robot to reclaim them within the claim window.
    pub fn restore(&mut self, snapshot: FleetPersistSnapshot) {
        let FleetPersistSnapshot {
            received_order,
            mut orders,
            missions,
            task_robot,
            mission_robot,
            named,
            holds,
            redirects,
            withdrawn,
            to_wait,
            to_turn,
            winding_up,
            given_again,
            endings,
            received,
            withdrawals,
            ended_tasks,
            laden,
            confirmed_empty,
            slots,
            fleet_state,
            // The runtime's to apply: it holds the live settings.
            settings: _,
        } = snapshot;
        self.note_ended_tasks(ended_tasks);
        self.restore_payload_memory(laden, confirmed_empty, slots);
        self.waiting_withdrawals.extend(withdrawals);
        // A deadline is a sim instant of the process that wrote it; this one's
        // clock started over, so it is moved to the same wall instant.
        let now = self.clock_reading();
        for record in &mut orders {
            if !record.rebase_clocks(now) {
                tracing::warn!(
                    "restored order {} keeps its old exposure deadline: the ledger row has no \
                     wall instant for it",
                    record.external_id()
                );
            }
        }
        self.orders.restore(orders);
        for (order, ending) in endings {
            match serde_json::from_value::<Ending>(ending) {
                Ok(ending) => {
                    self.endings
                        .entry(OrderId::from_uuid(order))
                        .or_insert(ending);
                }
                Err(e) => tracing::warn!(
                    %order,
                    "order ledger: why the order began to end is unreadable: {e}"
                ),
            }
        }
        let restored: HashSet<MissionId> = missions
            .iter()
            .map(Mission::id)
            .filter(|id| !self.missions.iter().any(|m| m.id() == *id))
            .collect();
        self.take_up_missions(missions.into_iter().filter(|m| restored.contains(&m.id())));
        self.task_robot.extend(task_robot);
        // Bound with nothing of it begun, it was kept for its robot, which nobody else can
        // say is still there.
        for (mission, robot) in &mission_robot {
            let mission = self.missions.of_id(*mission);
            if let Some(mission) = mission.filter(|m| !Self::under_way(m)) {
                self.kept_for_robot.insert(mission.id());
                self.await_word_of(*robot);
            }
        }
        self.mission_robot.extend(mission_robot);
        // The order's choice, not a binding a dispatch made: it stands over
        // whatever else was read back.
        for (mission, robot) in named {
            self.mission_robot.insert(mission, robot);
            self.named_missions.insert(mission);
        }
        self.restore_holds(holds);
        self.redirects.extend(redirects);
        self.to_wait.extend(to_wait);
        self.to_turn.extend(to_turn);
        self.winding_up.extend(winding_up);
        self.restore_given_again(given_again);
        self.restore_withdrawn(withdrawn);
        let restored: HashSet<MissionId> = restored
            .into_iter()
            .filter(|m| !self.held.contains_key(m) && !self.withdrawn.contains_key(m))
            .collect();
        let held: HashSet<Uuid> = self
            .orders
            .records()
            .iter()
            .map(|r| r.order().id().as_uuid())
            .chain(self.restored_intake.iter().filter_map(|(_, o)| o.order_id))
            .collect();
        self.restored_intake.extend(
            received
                .into_iter()
                .filter(|(_, order)| order.order_id.is_none_or(|id| !held.contains(&id))),
        );
        self.watch_restored_missions(&restored);
        self.restore_fleet_state(fleet_state);
        self.received_before_restart = received_order;
        self.put_in_order_received();
    }

    /// Takes back the held missions: each stays held and its robot locked; it is not restored
    /// work for a robot to reclaim.
    fn restore_holds(&mut self, holds: impl IntoIterator<Item = (MissionId, Hold)>) {
        for (mission, mut hold) in holds {
            if hold.put_away == Some(PutAway::Due) {
                // The robot has stood with it for as long as no fleet ran.
                hold.put_away = Some(PutAway::PutOff);
            }
            // A quarantined mission may hold no robot.
            if !hold.robot.is_nil() {
                self.mission_robot.insert(mission, hold.robot);
                if hold.withdrawn {
                    self.await_word_of(hold.robot);
                }
            }
            self.held.insert(mission, hold);
        }
    }

    /// Takes back which robots carry a payload and which are known to be empty, and the same
    /// of the slots of those that work by slots. A ledger reached after boot holds older news
    /// than what was settled since.
    ///
    /// Of a robot whose slots it tells of, what it says of the whole is of the same payloads:
    /// that one is aboard counts only where no slot has it, and that a person said it is empty
    /// is said by each slot, and stands for the whole while the robot does not work by them.
    fn restore_payload_memory(
        &mut self,
        mut laden: Vec<Uuid>,
        mut empty: Vec<Uuid>,
        slots: Vec<SlotPayloadRow>,
    ) {
        let worked: HashSet<Uuid> = self.slots_left.keys().copied().collect();
        let (by_slot, overtaken) = self.restore_slots(slots);
        let learned = |robot: &Uuid| {
            let kept = self.is_kept_by_slot(*robot) || by_slot.contains_key(robot);
            let learned = self.learned_since.get(robot).copied();
            learned.filter(|_| kept)
        };
        laden.retain(|robot| {
            by_slot.get(robot) != Some(&true)
                && !self.confirmed_empty.contains(robot)
                && learned(robot) < Some(LearnedSince::UnnamedOff)
        });
        empty.retain(|robot| {
            !worked.contains(robot) && learned(robot).is_none() && !self.remembers_payload(*robot)
        });
        self.laden.extend(laden);
        self.confirmed_empty.extend(empty);
        for (robot, slots) in overtaken {
            self.payload_marks.push(PayloadMark {
                robot,
                aboard: self.remembers_payload(robot),
                order: None,
                slots,
            });
        }
    }

    /// Holds `missions`, read back from the ledger, and notes which of their tasks were out.
    fn take_up_missions(&mut self, missions: impl Iterator<Item = Mission>) {
        let missions: Vec<Mission> = missions.collect();
        let tasks = missions.iter().flat_map(|m| m.dag().tasks());
        let replaced = tasks.flat_map(Task::instead_of);
        self.note_ended_tasks(replaced.map(crate::ids::TaskId::as_uuid));
        let tasks = missions.iter().flat_map(|m| m.dag().tasks());
        let out = tasks.filter(|t| Self::is_out(t));
        self.read_back
            .extend(out.map(|t| (t.id().as_uuid(), t.attempt())));
        self.missions.extend(missions);
    }

    /// Puts the orders a restart brought back, and their missions, in the order the
    /// ledger received them, ahead of any since. An order no tick had taken in is
    /// taken in only now, behind those that were, and which payload a drop means is
    /// told by what was received before it. See ADR-035.
    pub(super) fn put_in_order_received(&mut self) {
        let ids = self.received_before_restart.iter();
        let place: HashMap<Uuid, usize> = ids.enumerate().map(|(i, id)| (*id, i)).collect();
        let of = |record: &crate::order_manager::OrderRecord| {
            let id = record.order().id().as_uuid();
            place.get(&id).copied().unwrap_or(usize::MAX)
        };
        self.orders.sort_by_key(of);
        let orders = &self.orders;
        self.missions
            .sort_by_key(|m| orders.record_of_mission(m.id()).map_or(usize::MAX, of));
        if self.restored_intake.is_empty() {
            self.received_before_restart.clear();
        }
    }

    /// Note the restored missions under way. The robot holds their execution
    /// truth (ADR-051 D2); one that never reclaims them would leave them running
    /// forever. A mission that has not started is left out: an order that named
    /// its robot pins it at intake and it rightly waits for that robot. So is an
    /// update with only its hold left: the robot holds none of it to claim.
    fn watch_restored_missions(&mut self, restored: &HashSet<MissionId>) {
        let missions: HashMap<MissionId, Option<Uuid>> = self
            .missions
            .iter()
            .filter(|m| {
                restored.contains(&m.id()) && Self::under_way(m) && !Self::only_hold_left(m)
            })
            .map(|m| {
                let robot = self.mission_robot.get(&m.id()).copied().or_else(|| {
                    m.dag()
                        .tasks()
                        .iter()
                        .find_map(|t| self.task_robot.get(&t.id().as_uuid()).copied())
                });
                (m.id(), robot)
            })
            .collect();
        if missions.is_empty() {
            return;
        }
        let since_ms = self.waiting_since();
        match &mut self.unclaimed {
            Some(unclaimed) => unclaimed.missions.extend(missions),
            None => {
                self.unclaimed = Some(UnclaimedWork { since_ms, missions });
            }
        }
    }

    /// Drop the restored missions that ended or that a robot reclaimed, and once
    /// the claim window closes take the rest from their robots. Those of a robot heard to
    /// drive with no word of its work wait until it has stood as long as lost work takes to
    /// be lost: it may be on them ([`Self::may_work_unsaid`]).
    pub(super) fn settle_unclaimed_work(&mut self, inputs: &[RobotInput]) {
        let Some(mut unclaimed) = self.unclaimed.take() else {
            return;
        };
        unclaimed
            .missions
            .retain(|mission, robot| !self.settled_or_reclaimed(*mission, *robot, inputs));
        if unclaimed.missions.is_empty() {
            return;
        }
        let now = self.clock.sim_time_ms();
        if unclaimed
            .since_ms
            .is_none_or(|since| now.saturating_sub(since) < self.claim_window_ms)
        {
            self.unclaimed = Some(unclaimed);
            return;
        }
        let may_be_on_it =
            |(_, robot): &(MissionId, Option<Uuid>)| robot.is_some_and(|r| self.drove_unsaid(r));
        let (waits, mut lost): (Vec<_>, Vec<_>) =
            unclaimed.missions.into_iter().partition(may_be_on_it);
        if !waits.is_empty() {
            self.unclaimed = Some(UnclaimedWork {
                missions: waits.into_iter().collect(),
                ..unclaimed
            });
        }
        // Sorted: the emitted event order must not depend on `HashMap` order.
        lost.sort_unstable_by_key(|(mission, _)| mission.as_uuid());
        for (mission, robot) in lost {
            self.end_unclaimed_mission(mission, robot, inputs, UNCLAIMED);
        }
    }

    /// Whether a restored mission ended, or a robot reports being on it: on a task of
    /// it, or how one ended. A bound mission counts only its own robot's report; an
    /// unbound one any robot's.
    ///
    /// The mission alone, or a leg finished earlier, says nothing of a task that is
    /// out (see [`Self::watch_lost_work`]) and counts only with none out. Of a bound
    /// mission its robot then has nothing to report: that it is heard is enough.
    fn settled_or_reclaimed(
        &self,
        mission: MissionId,
        robot: Option<Uuid>,
        inputs: &[RobotInput],
    ) -> bool {
        let Some(live) = self
            .missions
            .of_id(mission)
            .filter(|m| !m.state().is_terminal())
        else {
            return true;
        };
        let nothing_out = Self::between_tries(live);
        let ended = |event: &RobotTaskEvent| {
            matches!(
                event,
                RobotTaskEvent::TaskCompleted { .. } | RobotTaskEvent::TaskFailed { .. }
            ) && self.mission_of_task(event.task_id()) == Some(mission)
                && self
                    .find_task(event.task_id())
                    .is_some_and(|t| !t.state().is_terminal())
                && !self.is_stale_failure(event)
        };
        inputs
            .iter()
            .filter(|i| robot.is_none_or(|r| r == i.robot_id))
            .any(|input| {
                let of_it = |task: &Uuid| self.mission_of_task(*task) == Some(mission);
                input.reported_task.iter().any(of_it)
                    || input.task_events.iter().any(ended)
                    || nothing_out
                        && (robot.is_some() && input.heard
                            || input.reported_mission == Some(mission.as_uuid())
                            || input.reported_completed.iter().any(of_it))
            })
    }

    /// Take a mission no robot reclaimed from its robot: held for a person when the
    /// payload may be aboard, given out again where that stands at its pickup
    /// ([`Self::give_again`]), and failed otherwise. The robot may still drive the way it
    /// was sent on, which is kept from the others until it is heard. `why` is the
    /// failure's error text.
    pub(super) fn end_unclaimed_mission(
        &mut self,
        mission: MissionId,
        robot: Option<Uuid>,
        inputs: &[RobotInput],
        why: &str,
    ) {
        let order = self.order_of_mission(mission.as_uuid());
        if self
            .try_hold(
                mission,
                EndReason::RestoredUnclaimed,
                HeldOutcome::MissionFailed,
            )
            .is_some()
        {
            self.reclaim_held.extend(order);
            return;
        }
        let Some(idx) = self.missions.iter().position(|m| m.id() == mission) else {
            return;
        };
        self.fail_tasks_out(mission, why);
        // An absent robot's route is stale; a present one may already drive new work.
        if let Some(robot) = robot
            && !inputs.iter().any(|i| i.robot_id == robot)
        {
            self.end_route_of(robot, mission);
        }
        if self.give_again(mission, EndReason::RestoredUnclaimed) {
            return;
        }
        self.reclaim_failed.extend(order);
        self.note_ending(mission, EndReason::RestoredUnclaimed);
        if self.missions[idx].fail().is_ok() {
            let envelope = self.envelope();
            self.append(ProbeEvent::MissionFailed {
                envelope,
                mission_id: mission.to_string(),
                error: why.into(),
                end_reason: Some(EndReason::RestoredUnclaimed.code()),
            });
            self.release_mission(mission, false);
        }
        tracing::warn!(%mission, robot = ?robot, why, "no robot reclaimed the work: mission failed");
    }

    /// How the restored work no robot reclaimed ended, by order, since boot.
    #[must_use]
    pub fn reclaim_outcome(&self) -> ReclaimOutcome {
        ReclaimOutcome {
            held: self.reclaim_held.len(),
            failed: self.reclaim_failed.len(),
        }
    }

    /// What a graceful stop does with work that has not started.
    pub fn set_unstarted_on_stop(&mut self, policy: UnstartedOnStop) {
        self.unstarted_on_stop = policy;
    }

    /// See [`set_unstarted_on_stop`](Self::set_unstarted_on_stop).
    #[must_use]
    pub fn unstarted_on_stop(&self) -> UnstartedOnStop {
        self.unstarted_on_stop
    }

    /// Stop for the solution this fleet serves. From here no order
    /// is taken (`FleetNotReady`), no new work or charge cycle starts, and a
    /// reserved world swap is withdrawn. Graceful: missions under way and charge
    /// cycles finish; work that has not started is cancelled and reported, or held
    /// ([`UnstartedOnStop`]). An update whose robot is not held yet counts as not
    /// started, whatever it drove (see [`Self::end_updates_on_stop`]). Immediate:
    /// every mission is cancelled — the caller
    /// also stops every robot — but one that holds a robot for its software
    /// update: an install may be running on it, so the stop waits for the
    /// install's outcome or a person. Returns the `(robot, task)` pairs to
    /// interrupt.
    pub fn begin_stop(&mut self, immediate: bool) -> Vec<(Uuid, Uuid)> {
        self.stopping = true;
        self.reserved_world = None;
        self.stop_waits_on_held = !immediate && self.site.on_stop == HeldOnStop::Wait;
        if !immediate && self.unstarted_on_stop == UnstartedOnStop::Hold {
            return Vec::new();
        }
        let doomed: HashSet<MissionId> = self
            .missions
            .iter()
            .filter(|m| {
                !m.state().is_terminal()
                    && !self.held.contains_key(&m.id())
                    && !self.withdrawn.contains_key(&m.id())
                    && (immediate || !Self::under_way(m) || Self::awaits_hold(m))
                    && !Self::stands_for_update(m)
            })
            .map(Mission::id)
            .collect();
        let pairs = self.end_for_stop(&doomed);
        tracing::info!(
            immediate,
            cancelled_missions = doomed.len(),
            "the fleet is stopping"
        );
        pairs
    }

    /// Ends the updates a stopping fleet has yet to hold a robot for, as each
    /// robot's drive ends: a stop starts no install, nor the charge a low robot
    /// would need first, so it would wait for either without end. Nothing is
    /// under way on such a robot, for readiness goes out only once it is held.
    /// Under [`UnstartedOnStop::Hold`] they are kept instead, not held and not
    /// in the stop's way.
    pub(super) fn end_updates_on_stop(&mut self) -> Vec<InterruptIntent> {
        if !self.stopping || self.unstarted_on_stop == UnstartedOnStop::Hold {
            return Vec::new();
        }
        let doomed: HashSet<MissionId> = self
            .missions
            .iter()
            .filter(|m| !self.held.contains_key(&m.id()) && Self::awaits_hold(m))
            .map(Mission::id)
            .collect();
        if doomed.is_empty() {
            return Vec::new();
        }
        self.end_for_stop(&doomed)
            .into_iter()
            .map(|(robot_id, task_id)| InterruptIntent {
                robot_id,
                interrupt: Interrupt::CancelTask { task_id },
            })
            .collect()
    }

    /// Cancels the missions `doomed` for the solution's stop. Returns the
    /// `(robot, task)` pairs to interrupt. Work a robot may have ends once that robot has
    /// said what became of it, stopped fleet or not: the robots stay with the fleet, and
    /// the stop itself waits for none of that ([`Self::stop_drained`]).
    fn end_for_stop(&mut self, doomed: &HashSet<MissionId>) -> Vec<(Uuid, Uuid)> {
        // An order whose every live mission goes is withdrawn as a whole, the way
        // an upstream cancellation is; the rest lose only their doomed missions.
        let withdrawn: Vec<(OrderId, String, Vec<MissionId>)> = self
            .orders
            .records()
            .iter()
            .filter(|r| !r.order().state().is_terminal())
            .filter(|r| {
                r.missions().iter().all(|m| {
                    doomed.contains(m)
                        || self
                            .missions
                            .iter()
                            .any(|live| live.id() == *m && live.state().is_terminal())
                })
            })
            .map(|r| {
                (
                    r.order().id(),
                    r.external_id().to_owned(),
                    r.missions().to_vec(),
                )
            })
            .collect();
        let mut pairs = Vec::new();
        let mut handled: HashSet<MissionId> = HashSet::new();
        // The last received first: what a drop puts down is told by what came
        // before it, which must not be gone yet.
        for (order_id, external_id, missions) in withdrawn.into_iter().rev() {
            handled.extend(missions.iter().copied());
            let told =
                self.withdraw_order(order_id, &external_id, missions, EndReason::SolutionStop);
            pairs.extend(cancels_of(told));
        }
        let mut rest: Vec<MissionId> = doomed.difference(&handled).copied().collect();
        rest.sort_by_cached_key(|id| Reverse(self.missions.iter().position(|m| m.id() == *id)));
        for mission in rest {
            if let Some(held) =
                self.try_hold(mission, EndReason::SolutionStop, HeldOutcome::MissionFailed)
            {
                pairs.extend(held);
                continue;
            }
            pairs.extend(cancels_of(
                self.take_away_alone(mission, EndReason::SolutionStop),
            ));
        }
        pairs
    }

    /// Whether a stop has drained: nothing runs, charges or is being moved.
    /// Work held under [`UnstartedOnStop::Hold`] does not count, nor does work
    /// taken away, nor do held missions unless the site's policy has the stop wait
    /// for them ([`HeldOnStop::Wait`]).
    #[must_use]
    pub fn stop_drained(&self) -> bool {
        let blockers = self.under_way_now();
        self.stopping && blockers.is_empty() && (!self.stop_waits_on_held || self.held.is_empty())
    }

    /// Whether the fleet is stopping or stopped for its solution.
    #[must_use]
    pub fn is_stopping(&self) -> bool {
        self.stopping
    }

    /// Serve again: the next solution has started. Held work runs.
    pub fn resume_service(&mut self) {
        self.stopping = false;
    }

    /// Wait for the solution's handover before taking in or assigning anything
    ///. Call before [`restore`](Self::restore), so the claim window
    /// of restored work starts at the handover rather than at boot.
    pub fn await_handover(&mut self) {
        self.awaiting_handover = true;
    }

    /// The handover is in (or the fleet goes on without one): orders are taken
    /// in, work is assigned, and the claim window of restored work starts now.
    pub fn end_handover(&mut self) {
        if !std::mem::take(&mut self.awaiting_handover) {
            return;
        }
        let now = self.clock.sim_time_ms();
        if let Some(unclaimed) = &mut self.unclaimed {
            unclaimed.since_ms.get_or_insert(now);
        }
        for since in self.own_moves_restored.values_mut() {
            since.get_or_insert(now);
        }
        for since in self.unheard_since_restart.values_mut() {
            since.get_or_insert(now);
        }
    }

    /// Whether the fleet is waiting for its solution's handover.
    #[must_use]
    pub fn awaiting_handover(&self) -> bool {
        self.awaiting_handover
    }

    /// Whether restored work still waits for its robots to reclaim it.
    #[must_use]
    pub fn reclaiming(&self) -> bool {
        self.unclaimed.is_some()
    }

    /// When the wait for a robot a restart has not heard begins: now, or not
    /// yet while the hand-over is awaited, since no robot has been told where it
    /// is by then and the window would run out on robots that are fine. The
    /// start is kept rather than the end, so the wait goes by the claim window
    /// as it is when looked at.
    pub(super) fn waiting_since(&self) -> Option<u64> {
        (!self.awaiting_handover).then(|| self.clock.sim_time_ms())
    }

    /// The robots that rebuild their own bindings from their reports after a
    /// restart (ADR-052), so the ledger leaves out which task is with them. Whose a
    /// mission under way is stays in whatever the robot: it may have let its task go,
    /// or not come back with the payload aboard. One not begun is any robot's again,
    /// unless its order named one. Orders and mission DAGs are kept in full: a report
    /// says which robot is on a task, not the graph it runs.
    pub(super) fn self_recovering(inputs: &[RobotInput]) -> HashSet<Uuid> {
        inputs
            .iter()
            .filter(|i| recovery_policy_for(&i.capabilities) == RecoveryPolicy::UpstreamResubmit)
            .map(|i| i.robot_id)
            .collect()
    }

    /// Configure the topology (route graph + zones) that enables in-tick
    /// planner routing and per-hop traffic gating. Without it the tick is a
    /// pure allocator + dispatcher.
    ///
    /// The planner plugin keeps its own graph, so the caller should pass the same
    /// graph it built the planner from; nothing here checks that they match.
    #[must_use]
    pub fn with_world(mut self, graph: RouteGraph, zones: Vec<Zone>) -> Self {
        self.set_world(graph, zones);
        self
    }

    /// Configure (or replace) the topology in place. See [`with_world`](Self::with_world).
    pub fn set_world(&mut self, graph: RouteGraph, zones: Vec<Zone>) {
        self.install_world(WorldContext::new(graph, zones));
    }

    /// Configure the topology including the site's ports, so an order endpoint
    /// may name a port. See [`set_world`](Self::set_world).
    pub fn set_world_with_ports(&mut self, graph: RouteGraph, zones: Vec<Zone>, ports: &[Port]) {
        self.install_world(WorldContext::with_ports(graph, zones, ports));
    }

    /// Take a freshly built world and hand it the live layer already in force.
    /// A new world arrives on its design values, but the site's repairs did not
    /// end because the topology was reloaded.
    pub(super) fn install_world(&mut self, mut world: WorldContext) {
        world.set_overrides(self.overrides.clone());
        world.costing.times = self.drive_times;
        self.world = Some(world);
        self.route_costs.clear();
        self.spots.clear();
        self.refresh_charger_stands();
        self.judge_routes_known();
    }

    /// Judges again whether the world's graph holds every node of each route
    /// ([`Self::route_known`]): for a world, or a live layer, just put in.
    fn judge_routes_known(&mut self) {
        self.route_known = match self.world.as_ref() {
            Some(world) => self
                .routes
                .iter()
                .map(|(robot, route)| (*robot, world.knows(route)))
                .collect(),
            None => HashMap::new(),
        };
    }

    /// Install the live `enabled` layer (ADR-068), replacing what stands, and
    /// rebuild the world the planner walks.
    ///
    /// Returns what changed, so the caller's reply and log say whether the
    /// snapshot did anything. The layer is kept even with no world configured,
    /// because robot availability does not need one.
    pub fn set_overrides(
        &mut self,
        overrides: crate::overrides::Overrides,
    ) -> crate::overrides::OverrideDiff {
        let diff = self.overrides.diff(&overrides);
        self.overrides = overrides;
        if let Some(world) = self.world.as_mut() {
            world.set_overrides(self.overrides.clone());
            // Which links are enabled is part of where a robot stands.
            self.spots.clear();
            self.refresh_charger_stands();
            self.judge_routes_known();
        }
        if let Some(reserved) = self.reserved_world.as_mut() {
            reserved.world.set_overrides(self.overrides.clone());
        }
        diff
    }

    /// Install the live layer the sender counted as `generation`, unless a later
    /// one is already in force: `None` then, and nothing changes.
    ///
    /// Sends of the whole layer are independent calls, so an older one can arrive
    /// after a newer one; installing it would bring back what the site has since
    /// switched off while the sender records the newer layer as delivered. A
    /// session's first hand-over (`handover`) installs whatever it carries and
    /// sets the count: a fresh process or another solution starts the count
    /// again (ADR-084 D4). `generation` 0 is a sender that does not count,
    /// installed as it comes.
    pub fn set_overrides_in_order(
        &mut self,
        overrides: crate::overrides::Overrides,
        generation: u64,
        handover: bool,
    ) -> Option<crate::overrides::OverrideDiff> {
        if !handover && generation != 0 && generation < self.overrides_generation {
            return None;
        }
        self.overrides_generation = if handover {
            generation
        } else {
            self.overrides_generation.max(generation)
        };
        Some(self.set_overrides(overrides))
    }

    /// The live layer as it stands — the console reads it to mark the objects it
    /// must still draw but grey out, and robot allocation reads it to skip the
    /// ones the site took out of service.
    #[must_use]
    pub fn overrides(&self) -> &crate::overrides::Overrides {
        &self.overrides
    }

    /// Reserve `parts` to replace the current world once nothing runs on it
    /// (ADR-039 Amendment 4). A newer reservation replaces an older one.
    ///
    /// While reserved, no mission starts and no charge cycle begins; missions
    /// under way and charge cycles finish on the current world. Orders keep
    /// arriving and are judged on the reserved world, which is where they will
    /// run. The swap itself happens at the start of a tick.
    pub fn reserve_world(&mut self, parts: WorldParts) {
        let mut world = WorldContext::with_ports_and_equipment(
            parts.graph,
            parts.zones,
            &parts.ports,
            &parts.equipments,
        )
        .with_protocols(parts.protocols)
        .on_map(&parts.map);
        world.set_overrides(self.overrides.clone());
        world.costing.times = self.drive_times;
        self.reserved_world = Some(ReservedWorld {
            world,
            planner: parts.planner,
            chargers: parts.chargers,
            layouts_ready: true,
        });
    }

    /// Drop the reservation and keep running on the current world. Returns
    /// whether there was one.
    pub fn withdraw_world(&mut self) -> bool {
        self.reserved_world.take().is_some()
    }

    /// Says whether the connected robots hold the reserved world's layout, or
    /// the wait for them is over. While they do not, a reserved world waits
    /// even when nothing runs on the current one.
    pub fn set_layouts_ready(&mut self, ready: bool) {
        if let Some(reserved) = &mut self.reserved_world {
            reserved.layouts_ready = ready;
        }
    }

    /// Whether a world swap is reserved.
    #[must_use]
    pub fn world_reserved(&self) -> bool {
        self.reserved_world.is_some()
    }

    /// The layout bundle of the current world.
    #[must_use]
    pub fn layout(&self) -> Option<&BundleRef> {
        self.world.as_ref()?.layout()
    }

    /// The current world's layout, as a dispatch names it.
    pub(super) fn layout_ref(&self) -> Option<probe_fleet_interface::LayoutRef> {
        self.layout()
            .map(|layout| probe_fleet_interface::LayoutRef {
                map: layout.map.clone(),
                hash: layout.hash.clone(),
            })
    }

    /// The layout bundle of the world reserved to replace the current one.
    #[must_use]
    pub fn reserved_layout(&self) -> Option<&BundleRef> {
        self.reserved_world.as_ref()?.world.layout()
    }

    /// The bundle with this hash, current or reserved: a robot fetches the
    /// reserved one ahead of the swap. `None` for any other hash.
    #[must_use]
    pub fn layout_bundle(&self, hash: &str) -> Option<LayoutBundle> {
        [
            self.world.as_ref(),
            self.reserved_world.as_ref().map(|r| &r.world),
        ]
        .into_iter()
        .flatten()
        .find(|w| w.layout().is_some_and(|l| l.hash == hash))
        .and_then(WorldContext::layout_bundle)
    }

    /// What still runs on the current world, and the robots that may be driving a way of it
    /// the reserved world does not draw the same.
    #[must_use]
    pub fn swap_blockers(&self) -> SwapBlockers {
        let mut blockers = self.under_way_now();
        blockers.parking.extend(self.on_ways_a_swap_loses());
        blockers.parking.sort_unstable();
        blockers.parking.dedup();
        blockers
    }

    /// The robots that may be driving, with no word from them, a way the reserved world does
    /// not draw as the current one does. The way is kept from the others by the names of its
    /// nodes, so in the new world it would be free where its robot still drives it. Each is
    /// waited for until it says it is off the way, or people take it off the roster.
    fn on_ways_a_swap_loses(&self) -> Vec<Uuid> {
        let (Some(reserved), Some(current)) = (self.reserved_world.as_ref(), self.world.as_ref())
        else {
            return Vec::new();
        };
        let unheard = self
            .unheard_ways
            .iter()
            .map(|(robot, way)| (robot, &way.behind, way.driven()));
        let unanswered = self.routes.iter().filter_map(|(robot, route)| {
            let head = self.route_heads.get(robot)?;
            let out = self.sent_unanswered(head.task) == Some(*robot);
            out.then_some((robot, &head.behind, &route[..]))
        });
        let drawn_else = |behind: &Option<String>, way: &[String]| {
            let way: Vec<String> = behind.iter().chain(way).cloned().collect();
            !reserved.world.draws_the_same(&way, current)
        };
        unheard
            .chain(unanswered)
            .filter(|(_, behind, way)| drawn_else(behind, way))
            .map(|(robot, ..)| *robot)
            .collect()
    }

    /// What still runs. Work taken away is not among it: nothing more of it goes out.
    fn under_way_now(&self) -> SwapBlockers {
        let mut missions: Vec<Uuid> = self
            .missions
            .iter()
            .filter(|m| {
                Self::under_way(m)
                    && !self.held.contains_key(&m.id())
                    && !self.withdrawn.contains_key(&m.id())
                    && !self.waits_on_the_reserved_world(m)
                    && (!self.stopping || !Self::awaits_hold(m))
            })
            .map(|m| m.id().as_uuid())
            .collect();
        missions.sort_unstable();
        let mut charging = self.charging_robots();
        charging.sort_unstable();
        let mut parking: Vec<Uuid> = self
            .park_moves
            .keys()
            .chain(self.wait_moves.keys())
            .chain(self.rejoin_moves.keys())
            .copied()
            .collect();
        parking.sort_unstable();
        SwapBlockers {
            missions,
            charging,
            parking,
        }
    }

    /// Put the reserved world in place if nothing runs on the current one, no
    /// idle robot must first be moved onto the new network, the robots hold
    /// its layout or the wait for them is over ([`Self::set_layouts_ready`]), and
    /// what the robots would meet on its links is worked out (see
    /// [`Self::shadow_judges`]), which is begun as soon as it is reserved.
    /// Returns whether it did. With no current world nothing runs on one, so it
    /// goes in at once: work brought back by a restart waits on the world, not
    /// the other way round, and no robot drives a layout yet.
    pub fn try_swap_world(&mut self, inputs: &[RobotInput]) -> bool {
        let Some(reserved) = &mut self.reserved_world else {
            return false;
        };
        let world = &mut reserved.world;
        let outlines: Vec<_> = inputs.iter().filter_map(robot_outline).collect();
        world.shadow.refresh(&world.design.graph, outlines.clone());
        let judged = outlines.iter().all(|o| world.shadow.judges(Some(o)));
        let ready = reserved.layouts_ready && judged && world.shadow.ready();
        if self.world.is_some()
            && (!ready || !self.swap_blockers().is_empty() || self.needs_parking(inputs))
        {
            return false;
        }
        let Some(reserved) = self.reserved_world.take() else {
            return false;
        };
        self.install_world(reserved.world);
        self.set_planner(reserved.planner);
        self.replace_chargers(reserved.chargers);
        self.drop_missions_the_world_lost();
        tracing::info!("the reserved world is in place");
        true
    }

    /// While a world swap is reserved, the tasks of missions that have not
    /// started wait: they start on the new world. Missions under way keep going
    /// so the swap can come.
    pub(super) fn hold_back_unstarted(&self, free_tasks: Vec<TaskView>) -> Vec<TaskView> {
        if self.reserved_world.is_none() && !self.stopping {
            return free_tasks;
        }
        free_tasks
            .into_iter()
            .filter(|view| {
                self.mission_of_task(view.task_id)
                    .and_then(|id| self.missions.iter().find(|m| m.id() == id))
                    .is_some_and(Self::under_way)
            })
            .collect()
    }

    /// [`Self::hold_back_unstarted`] for work already bound to its robot, while
    /// the fleet stops and holds what has not started. Under any other stop the
    /// unstarted work was cancelled as it began, so what stands bound and
    /// unstarted since is work a person had go on: it runs, and the stop waits
    /// for it.
    pub(super) fn hold_back_pinned(&self, pinned_tasks: Vec<TaskView>) -> Vec<TaskView> {
        if self.stopping && self.unstarted_on_stop == UnstartedOnStop::Hold {
            self.hold_back_unstarted(pinned_tasks)
        } else {
            pinned_tasks
        }
    }

    /// Whether `mission` stands still only for want of a protocol body or a port
    /// pose, in a way the reserved world can end: nothing of it is out with a
    /// robot, a task of it is held back for the body or the pose, and the
    /// reserved world still has every place it has left to go, each at the node
    /// it resolves to now.
    ///
    /// Such a mission must not block the swap. The alarm tells the operator to
    /// promote again so the body or the pose travels; the promoted world is
    /// reserved, and a swap that waited on this mission would wait forever. A reserved world
    /// that drops one of its places still waits: the swap would cancel a
    /// mission that may already carry the payload. So does one that moves a
    /// port's contact node: the drive that brought the robot there is done, and
    /// nothing would bring it to the new one before the work at the port went
    /// out. See ADR-085.
    fn waits_on_the_reserved_world(&self, mission: &Mission) -> bool {
        let (Some(reserved), Some(current)) = (self.reserved_world.as_ref(), self.world.as_ref())
        else {
            return false;
        };
        // Nothing of an update whose hold is still to take is out with a robot,
        // and one waiting for power is sent to charge only once no swap is
        // reserved.
        if Self::awaits_hold(mission) {
            return true;
        }
        let tasks = mission.dag().tasks();
        tasks.iter().all(|t| {
            !matches!(
                t.state(),
                TaskState::Assigned | TaskState::Dispatched | TaskState::InProgress
            )
        }) && tasks.iter().any(|t| {
            let task = t.id().as_uuid();
            self.unworkable.contains(&task)
        }) && tasks
            .iter()
            .filter(|t| !t.state().is_terminal())
            .filter_map(Task::target)
            .all(|place| {
                let (now, then) = (reserved.world.node_of(place), current.node_of(place));
                // The same id is not the same node once it moved: the robot
                // stands where the old one was.
                let at = |world: &WorldContext, node: &str| {
                    world
                        .graph
                        .get_node(node)
                        .map(|n| (n.position.x, n.position.y))
                };
                reserved.world.knows_place(place)
                    && now == then
                    && at(&reserved.world, now) == at(current, then)
            })
    }

    /// A mission is under way once any of its tasks has left `Pending`.
    pub(super) fn under_way(mission: &Mission) -> bool {
        !mission.state().is_terminal()
            && mission
                .dag()
                .tasks()
                .iter()
                .any(|t| t.state() != TaskState::Pending)
    }

    /// Whether `mission` is under way with nothing of it out: its robot finished a
    /// leg or let a try go, and the next has not gone out. Asked then, the robot
    /// need say nothing of the mission.
    pub(super) fn between_tries(mission: &Mission) -> bool {
        Self::under_way(mission) && !mission.dag().tasks().iter().any(Self::is_out)
    }

    /// Whether `task` is out at a robot.
    pub(super) fn is_out(task: &Task) -> bool {
        matches!(
            task.state(),
            TaskState::Assigned | TaskState::Dispatched | TaskState::InProgress
        )
    }

    /// Cancel the waiting missions whose targets the new world does not have.
    /// They were admitted on the old world; their orders are cancelled for the
    /// swap rather than sending a robot to a place that no longer exists. One a
    /// robot may have, its answer still to come, waits for that robot's word.
    ///
    /// A held mission stays held: its robot may carry the payload, so only a
    /// person who finds it ends the order. The swap turns what the order ends
    /// as into cancelled, which no resume can undo.
    fn drop_missions_the_world_lost(&mut self) {
        let Some(world) = self.world.as_ref() else {
            return;
        };
        let lost: Vec<(Uuid, String)> = self
            .missions
            .iter()
            .filter(|m| !m.state().is_terminal() && !self.withdrawn.contains_key(&m.id()))
            .filter_map(|m| {
                // A hold cancels the leg it stopped; a resume runs it again.
                let held = self.held.contains_key(&m.id());
                m.dag()
                    .tasks()
                    .iter()
                    .filter(|t| {
                        if held {
                            t.state() != TaskState::Completed
                        } else {
                            !t.state().is_terminal()
                        }
                    })
                    // An update hold drives nowhere: the robot stands where it is
                    // whatever the world draws. Its drive names the same place.
                    .filter(|t| t.task_type() != SOFTWARE_UPDATE)
                    .filter_map(Task::target)
                    .find(|place| !world.knows_place(place) || world.forbids_ending_at(place))
                    .map(|place| (m.id().as_uuid(), place.to_owned()))
            })
            .collect();
        // The last received first, as a stop ends them.
        for (mission, place) in lost.into_iter().rev() {
            if let Some(hold) = self.held.get_mut(&MissionId::from_uuid(mission)) {
                if hold.outcome == HeldOutcome::MissionFailed {
                    hold.outcome = HeldOutcome::Cancelled {
                        stage: CancelKind::InFlight,
                    };
                }
                hold.place_given = false;
                tracing::warn!(
                    %mission,
                    %place,
                    "the new world has no such place to stand on: held mission waits to be settled"
                );
                continue;
            }
            tracing::warn!(
                %mission,
                %place,
                "the new world has no such place to stand on: mission cancelled"
            );
            let mission = MissionId::from_uuid(mission);
            let _ = self.take_away_alone(mission, EndReason::WorldSwap);
            self.tell_as_it_settles(mission);
        }
    }

    /// While a swap is reserved, an order is judged and built on the reserved
    /// world, where it will run. Lends it into `self.world` for the call.
    pub(super) fn process_order_on_admission_world(
        &mut self,
        source: OrderSource,
        host_order: HostOrder,
        inputs: &[RobotInput],
    ) -> ProcessOutcome {
        let lent = self.swap_in_reserved_world();
        let outcome = self.process_order(source, host_order, inputs);
        if lent {
            self.swap_in_reserved_world();
        }
        outcome
    }

    /// Exchange the current and the reserved world. Returns whether it did.
    pub(super) fn swap_in_reserved_world(&mut self) -> bool {
        let (Some(reserved), Some(current)) = (self.reserved_world.as_mut(), self.world.as_mut())
        else {
            return false;
        };
        std::mem::swap(current, &mut reserved.world);
        self.refresh_charger_stands();
        self.judge_routes_known();
        true
    }
}

impl SwapBlockers {
    /// Whether nothing runs on the current world.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.missions.is_empty() && self.charging.is_empty() && self.parking.is_empty()
    }
}

#[cfg(test)]
mod tests;
