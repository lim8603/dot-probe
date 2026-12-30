//! Allocation: how soon each robot would finish a task, choosing the robot, and
//! calling one back from a wait.

use super::views::WantedDocks;
use super::{
    Allocation, AllocationContext, Arc, Bound, Capabilities, CapabilityId, ChargeCommand,
    ChargeStage, Closed, DispatchIntent, Exit, FleetCore, HashMap, HashSet, HeldBack, Interrupt,
    InterruptIntent, Lap, LeftWaiting, Mission, NodeHolds, Phase, PlaceEstimates, PlanError, Reach,
    RobotInput, RobotView, TaskView, Uuid, drive_ms, drives_by_release,
};
use crate::order::{OrderPriority, PrioritySetBy};
use std::cmp::Reverse;

impl FleetCore {
    /// How soon each robot of `robots` would finish work at each place `tasks`
    /// send their robots to, for the scheduler to pick by: the time it takes to
    /// drive there by the quickest route for its drive grade, from the node it
    /// would set off from, as a dispatch would route it. A robot with no
    /// way there is left out of the place's estimates. A place no robot has a
    /// way to is not estimated: its work goes out as before, and the robot it
    /// goes to finds no route and raises the alarm a drive with no route raises,
    /// where left out of every estimate it would wait without a word. A task
    /// with no place, and every task with no world, is not estimated either:
    /// the scheduler allocates it knowing nothing of where the robots stand.
    /// One estimate serves every
    /// task sent to its place, and each robot's ways onto the network are read
    /// once: a backlog of thousands of tasks to a few places costs a few
    /// estimates. See ADR-109.
    fn estimate(
        &mut self,
        tasks: &[TaskView],
        robots: &[RobotView],
        inputs: &[RobotInput],
    ) -> Vec<PlaceEstimates> {
        let Some(world) = self.world.as_ref() else {
            return Vec::new();
        };
        let candidates: Vec<(&RobotInput, Reach, Vec<Exit>)> = robots
            .iter()
            .filter_map(|r| inputs.iter().find(|i| i.robot_id == r.robot_id))
            .map(|input| (input, Reach::of(input), world.exits(input, Bound::Outside)))
            .collect();
        if candidates.is_empty() {
            return Vec::new();
        }
        let mut places: Vec<&str> = Vec::new();
        let mut seen: HashSet<&str> = HashSet::new();
        for place in tasks.iter().filter_map(|t| t.place.as_deref()) {
            if seen.insert(place) {
                places.push(place);
            }
        }
        let mut closed_by: HashMap<(Reach, Option<String>), Closed> = HashMap::new();
        let mut checked: HashSet<(String, Reach)> = HashSet::new();
        let mut out = Vec::with_capacity(places.len());
        for place in places {
            let goal = world.ports.node_of(place).to_owned();
            let admitted = world.admits_toward(&goal);
            let entry = world.dock_entry(&goal);
            let mut estimated = Vec::new();
            for (input, reach, outside) in &candidates {
                let key = (goal.clone(), reach.clone());
                if !checked.contains(&key) {
                    let closed = closed_by
                        .entry((reach.clone(), admitted.then(|| goal.clone())))
                        .or_insert_with(|| world.closed_toward(&goal, reach))
                        .clone();
                    if self.route_costs.get(&key).is_none_or(|c| {
                        c.closed != closed || !Arc::ptr_eq(&c.busy, &world.costing.busy)
                    }) {
                        self.route_costs
                            .insert(key.clone(), world.costs_back(&goal, closed, reach));
                    }
                    checked.insert(key.clone());
                }
                let toward;
                // Work in a dock begins at its entry node, which a robot in it backs out to.
                let by_the_dock = entry.is_some_and(|entry| {
                    let nodes = [entry, goal.as_str()];
                    outside
                        .iter()
                        .any(|(to, _, _)| nodes.contains(&to.as_str()))
                });
                let exits = if admitted || by_the_dock {
                    toward = world.exits(input, Bound::To(place));
                    &toward
                } else {
                    outside
                };
                if let Some(seconds) = world.cost_from(exits, &goal, reach, &self.route_costs[&key])
                {
                    estimated.push((input.robot_id, drive_ms(seconds)));
                }
            }
            if !estimated.is_empty() {
                out.push(PlaceEstimates {
                    place: place.to_owned(),
                    robots: estimated,
                });
            }
        }
        out
    }

    /// Takes the place off each task that no robot in its place's estimate
    /// could perform, so it is allocated as work to a place no robot has a way
    /// to: to the first robot that can perform it, which finds no route and
    /// raises the alarm. Estimates are by place, not by task, so a robot that
    /// reaches the place but cannot do the work would otherwise keep the place
    /// estimated, and the work would wait among robots none of which takes it,
    /// without a word.
    ///
    /// Only capabilities are judged, not whether the robot is free this tick:
    /// work an estimated robot can perform waits for it as any work waits for
    /// a robot. See ADR-109.
    ///
    /// Tasks at one place asking for the same capabilities get one answer, so
    /// a backlog of waiting work costs a lookup a task, not a pass over the
    /// estimated robots for each.
    fn unestimated_where_none_can(
        tasks: Vec<TaskView>,
        robots: &[RobotView],
        estimates: &[PlaceEstimates],
    ) -> Vec<TaskView> {
        let by_id: HashMap<Uuid, &RobotView> = robots.iter().map(|r| (r.robot_id, r)).collect();
        let mut by_place: HashMap<&str, &PlaceEstimates> = HashMap::new();
        for estimate in estimates {
            by_place.entry(estimate.place.as_str()).or_insert(estimate);
        }
        let mut judged: HashMap<(String, Vec<CapabilityId>), bool> = HashMap::new();
        tasks
            .into_iter()
            .map(|mut task| {
                let none_can = task
                    .place
                    .as_deref()
                    .and_then(|place| by_place.get(place))
                    .is_some_and(|estimate| {
                        let key = (estimate.place.clone(), task.required_capabilities.clone());
                        *judged.entry(key).or_insert_with(|| {
                            !estimate.robots.iter().any(|(robot, _)| {
                                by_id.get(robot).is_some_and(|r| {
                                    task.required_capabilities
                                        .iter()
                                        .all(|cap| r.capabilities.has(cap.as_str()))
                                })
                            })
                        })
                    });
                if none_can {
                    task.place = None;
                }
                task
            })
            .collect()
    }

    /// The robots on their way to a wait node that work among `pinned` names.
    fn named_while_waiting(&self, pinned: &[TaskView]) -> Vec<Uuid> {
        pinned
            .iter()
            .filter_map(|view| self.pinned_robot(view.task_id))
            .filter(|robot| self.wait_moves.contains_key(robot))
            .collect()
    }

    /// Allocates this tick's work and turns it into dispatches, each with its
    /// route; settles what is held back. Returns how many allocations were made
    /// and the work still waiting. `unroutable` = drives whose restored route
    /// found no way.
    ///
    /// Policy TP-13.
    pub(super) fn allocate(
        &mut self,
        inputs: &[RobotInput],
        dispatches: &mut Vec<DispatchIntent>,
        unroutable: Vec<(Uuid, PlanError)>,
    ) -> (usize, LeftWaiting) {
        // A mission already under way keeps its robot: the second leg of a
        // transport carries what the first leg picked up. Those tasks never
        // reach the scheduler — first-fit would hand them to whichever robot is
        // listed first, and the payload would be left behind.
        let part = Lap::start(self.tick_times.as_ref());
        self.raise_waiting_orders();
        self.judge_left_out(inputs);
        let views = if self.awaiting_handover {
            Vec::new()
        } else {
            self.gather_task_views()
        };
        let idle = self.idle_with_nowhere(inputs);
        let now_ms = self.clock.sim_time_ms();
        let (pinned_tasks, mut free_tasks): (Vec<TaskView>, Vec<TaskView>) = views
            .into_iter()
            // Sent, its answer awaited: a robot may have it already, and offered
            // on it would take a robot from other work.
            .filter(|view| !self.awaited_answers.contains_key(&view.task_id))
            .filter(|view| !self.held_for_giving_way(view.task_id))
            .filter(|view| !self.waits_out_break_off(view.task_id))
            .filter(|view| !self.still_behind_idle(view.task_id, &idle, now_ms))
            .partition(|view| self.pinned_robot(view.task_id).is_some());
        // Work is offered in this order, so the most urgent has the first pick of
        // the robots. The sort is stable and the missions stand as they came in,
        // after a restart too, so of two alike the one received first goes first.
        free_tasks.sort_by_cached_key(|view| Reverse(self.task_priority(view.task_id)));
        let pinned_tasks = self.hold_back_pinned(self.pinned_by_urgency(pinned_tasks));
        let mut allocations = self.allocate_pinned(&pinned_tasks, inputs);
        let named = self.named_while_waiting(&pinned_tasks);
        let claimed: HashSet<Uuid> = allocations.iter().map(|a| a.robot_id).collect();
        part.end(Phase::AllocateViews);

        let part = Lap::start(self.tick_times.as_ref());
        let free_tasks = self.hold_back_unstarted(free_tasks);
        let robots: Vec<RobotView> = self
            .gather_robot_views(inputs)
            .into_iter()
            .filter(|robot| !claimed.contains(&robot.robot_id))
            .collect();
        let estimates = if free_tasks.is_empty() {
            Vec::new()
        } else {
            self.estimate(&free_tasks, &robots, inputs)
        };
        let free_tasks = Self::unestimated_where_none_can(free_tasks, &robots, &estimates);
        let context = AllocationContext {
            tasks: free_tasks.clone(),
            robots,
            estimates,
        };
        part.end(Phase::AllocateEstimate);
        let part = Lap::start(self.tick_times.as_ref());
        allocations.extend(self.scheduler.allocate(&context));
        part.end(Phase::AllocateSchedule);

        let part = Lap::start(self.tick_times.as_ref());
        let mut held = HeldBack {
            unroutable,
            idle,
            ..HeldBack::default()
        };
        self.dispatch_allocations(&allocations, inputs, dispatches, &mut held);
        self.offer_elsewhere(
            &free_tasks,
            &context.estimates,
            inputs,
            &mut allocations,
            dispatches,
            &mut held,
        );
        self.give_held_robots_on(
            &free_tasks,
            &context,
            inputs,
            &mut allocations,
            dispatches,
            &mut held,
        );
        let planned: HashSet<Uuid> = allocations.iter().map(|a| a.task_id).collect();
        self.hold_for_unannounced_pio(&free_tasks, &planned, inputs, &mut held);
        self.judge_held(&held, &planned, inputs);
        part.end(Phase::AllocateDispatch);
        let free = free_tasks
            .into_iter()
            .filter(|t| !planned.contains(&t.task_id))
            .collect();
        (allocations.len(), LeftWaiting { free, named })
    }

    /// Calls back robots on their way to a wait node for the work `left`
    /// waiting this tick: each robot that work names, and one robot that could
    /// take it for each task no free robot took. Once a robot has let its move
    /// go, the work is allocated to it as to any idle robot. See ADR-095.
    ///
    /// The fit is judged on capabilities, as the scheduler judges it, rather
    /// than by asking the scheduler: allocation may keep state, and a robot
    /// called back may still be passed over for another when it stops.
    ///
    /// A robot that needs charging, idle and moved out of the way or sent to wait
    /// because no charger was free, is called back as well once one is free for it:
    /// a wait move keeps a robot from its charge cycle until it ends, and the nearest
    /// node that clears another robot's way can be minutes off while its battery
    /// runs down. Its charge trip moves it out of the way as the wait move
    /// would. One that gives way is not: it goes to charge once it has (see
    /// [`Self::callable_from_wait`]). See ADR-085.
    ///
    /// A robot that drives by releases is not stopped where it is: its release
    /// is grown no further, and its move is cancelled once it stands at the end
    /// of what it was let drive, a node it faces the link it came along on, so
    /// it never stops on a link or partway through a turn. One let drive to its
    /// wait node already arrives and takes the work idle. A call no longer
    /// needed, the work taken by another or the move ended, is withdrawn, and
    /// the robot drives on. See ADR-106 D3.
    ///
    /// One that does not drive by releases is cancelled where it is, and is
    /// called back only from where it can set off: not where it could set off
    /// by no node, as on a link it cannot turn on (stopped there, it could take
    /// no work and be moved by no one but a person), nor while it turns on the
    /// spot at a node (see [`WorldContext::turning_on_a_node`]). No robot is
    /// called back at the node where the fleet last changed its course (see
    /// [`Self::may_change_course`]).
    pub(super) fn call_back_from_wait(
        &mut self,
        inputs: &[RobotInput],
        left: &LeftWaiting,
    ) -> Vec<InterruptIntent> {
        let mut picked = Vec::new();
        let work_left = !left.free.is_empty() || !left.named.is_empty();
        if work_left && !self.wait_moves.is_empty() {
            let mut waiting: Vec<RobotView> = self
                .robot_views(inputs, true)
                .into_iter()
                .filter(|r| self.callable_from_wait(r.robot_id, inputs))
                .collect();
            waiting.sort_unstable_by_key(|r| r.robot_id);
            // Work naming a robot has no other to go to: it takes its robot
            // before work any of them could do.
            for robot in &left.named {
                if let Some(at) = waiting.iter().position(|r| r.robot_id == *robot) {
                    picked.push(waiting.remove(at).robot_id);
                } else if self.goes_on_with_work(*robot) && self.callable_from_wait(*robot, inputs)
                {
                    picked.push(*robot);
                }
            }
            for task in &left.free {
                let Some(at) = waiting.iter().position(|r| {
                    task.required_capabilities
                        .iter()
                        .all(|cap| r.capabilities.has(cap.as_str()))
                }) else {
                    continue;
                };
                picked.push(waiting.swap_remove(at).robot_id);
            }
        }
        if !self.wait_moves.is_empty() {
            let carrying = self.carrying_robots();
            let mut to_charge: Vec<Uuid> = inputs
                .iter()
                .filter(|input| {
                    !picked.contains(&input.robot_id)
                        && input.battery.is_finite()
                        && input.battery <= self.low_soc
                        && !input.tripped
                        && input.reported_fault.is_clear()
                        && !carrying.contains(&input.robot_id)
                        && !self.charge_assignments.contains_key(&input.robot_id)
                        && !self.waits_out_a_charge(input.robot_id, self.clock.sim_time_ms())
                        && self.callable_from_wait(input.robot_id, inputs)
                        && self.pick_free_charger(input, inputs).is_some()
                })
                .map(|input| input.robot_id)
                .collect();
            to_charge.sort_unstable();
            picked.extend(to_charge);
        }
        self.calling_back.retain(|robot, _| picked.contains(robot));
        let mut called = Vec::new();
        for robot in picked {
            let Some(input) = inputs.iter().find(|i| i.robot_id == robot) else {
                continue;
            };
            let task = self.wait_moves[&robot].task;
            // A cancel out on the move already is answered first; the call
            // back goes out on the move it leaves.
            if self.cancel_out(task) {
                continue;
            }
            match self.where_course_changes(input, task) {
                Some(true) => {
                    self.calling_back.remove(&robot);
                    self.note_course_change(input, Some(task));
                    called.push(InterruptIntent {
                        robot_id: robot,
                        interrupt: Interrupt::CancelTask { task_id: task },
                    });
                }
                Some(false) => {
                    self.calling_back.insert(robot, task);
                }
                None => {}
            }
        }
        called
    }

    /// Lets charging robots go for work no other robot took this tick: one for
    /// each task left that no robot on its way to a wait node could take
    /// instead (see [`Self::call_back_from_wait`]) and none already let go
    /// for work is freeing itself to take. Of those charging with at least what
    /// the task asks (see [`Self::release_floor`]) that can do it, the fullest
    /// goes. It is
    /// let go as a charge that reached its target is, and takes the work once
    /// it has freed itself, before it would be sent to a wait node.
    ///
    /// A site's work waits otherwise while robots stand on chargers filling up
    /// past what the work needs: with fewer chargers than robots, round the
    /// clock, that wait is throughput lost.
    pub(super) fn release_charging_for_work(
        &mut self,
        inputs: &[RobotInput],
        left: &[TaskView],
    ) -> Vec<InterruptIntent> {
        if left.is_empty() || self.charge_assignments.is_empty() {
            return Vec::new();
        }
        let floors: Vec<f64> = left.iter().map(|t| self.release_floor(t.task_id)).collect();
        let lowest = floors.iter().copied().fold(f64::INFINITY, f64::min);
        // Most ticks none is charging past the release mark: with work left
        // over, one that reaches it is let go the tick it does. Nothing more
        // is worked out then.
        let ready = |input: &RobotInput| {
            self.charge_assignments
                .get(&input.robot_id)
                .is_some_and(|cycle| {
                    !cycle.for_work
                        && cycle.stage == ChargeStage::Charging
                        && input.battery.is_finite()
                        && input.battery >= lowest
                        // At or below it, the robot would go back to charge first.
                        && input.battery > self.low_soc
                        // What it holds by now is anybody's guess, however lately it said.
                        && input.battery_said
                        && !input.silent
                        && !input.tripped
                })
        };
        if !inputs.iter().any(ready) {
            return Vec::new();
        }
        let docks = self.wanted_docks();
        let payloads = self.wanted_payloads();
        let can = |caps: &Capabilities, task: &TaskView| {
            task.required_capabilities
                .iter()
                .all(|cap| caps.has(cap.as_str()))
        };
        let waiting: Vec<Capabilities> = self
            .robot_views_of(inputs, true, &docks, &payloads, |input| {
                self.callable_from_wait(input.robot_id, inputs)
            })
            .into_iter()
            .map(|r| r.capabilities)
            .collect();
        let mut freeing: Vec<Capabilities> = Vec::new();
        let mut charging: Vec<(Uuid, f64, Capabilities)> = Vec::new();
        for input in inputs {
            if self
                .charge_assignments
                .get(&input.robot_id)
                .is_some_and(|cycle| cycle.for_work)
                // One whose charge is not known takes no work once off its charger.
                && !self.charge_unknown(input)
            {
                freeing.push(self.work_capabilities(input, &docks, &payloads));
            } else if ready(input) {
                let caps = self.work_capabilities(input, &docks, &payloads);
                charging.push((input.robot_id, input.battery, caps));
            }
        }
        // The fullest first.
        charging.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        // Worked out only once a charging robot would be let go.
        let mut holds: Option<NodeHolds> = None;
        let mut let_go = Vec::new();
        for (task, floor) in left.iter().zip(floors) {
            if charging.is_empty() {
                break;
            }
            if waiting.iter().any(|caps| can(caps, task)) {
                continue;
            }
            if let Some(at) = freeing.iter().position(|caps| can(caps, task)) {
                freeing.swap_remove(at);
                continue;
            }
            while let Some(at) = charging
                .iter()
                .position(|(_, soc, caps)| *soc >= floor && can(caps, task))
            {
                let (robot, soc, _) = charging.remove(at);
                if self.backs_out_now(robot, inputs, &mut holds) {
                    let_go.push((robot, soc, task.task_id));
                    break;
                }
            }
        }
        let now_ms = self.clock.sim_time_ms();
        let mut interrupts = Vec::new();
        for (robot, soc, task) in let_go {
            let Some(cycle) = self.charge_assignments.get_mut(&robot) else {
                continue;
            };
            cycle.stage = ChargeStage::Releasing;
            cycle.releasing_since_ms = Some(now_ms);
            cycle.for_work = true;
            let (charger, charge_task) = (cycle.charger.clone(), cycle.charge_task);
            let _ = self.command_charger(&charger, ChargeCommand::Idle);
            self.charged(robot, &charger);
            tracing::info!(
                %robot, soc, %task, charger = %charger,
                "a charging robot is let go for work no other robot can take",
            );
            interrupts.push(InterruptIntent {
                robot_id: robot,
                interrupt: Interrupt::CancelTask {
                    task_id: charge_task,
                },
            });
        }
        interrupts
    }

    /// Whether charging `robot` can back out of its charger now. One that
    /// cannot is not let go for work: the work would wait for it while another
    /// robot could be found (see `Self::may_back_out`). `holds` is worked out
    /// on first need and kept for the next robot asked about.
    fn backs_out_now(
        &mut self,
        robot: Uuid,
        inputs: &[RobotInput],
        holds: &mut Option<NodeHolds>,
    ) -> bool {
        let Some(entry) = self.charging_dock_entry(robot) else {
            return true;
        };
        let holds = match holds {
            Some(holds) => holds,
            None => holds.insert(self.holds_of_others(Uuid::nil(), inputs)),
        };
        holds.holders_of(&entry, robot).is_empty()
    }

    /// Whether work `robot` had begun waits for it: held for a while with its payload
    /// aboard, and since let go on. That the robot is loaded keeps it from any other work,
    /// not from this.
    fn goes_on_with_work(&self, robot: Uuid) -> bool {
        let its = |m: &&Mission| self.mission_robot.get(&m.id()) == Some(&robot);
        let mut its = self.missions.iter().filter(its);
        its.any(|m| Self::under_way(m) && !self.held.contains_key(&m.id()))
    }

    /// Whether `robot`, on its way to a wait node, can be called back for work
    /// now: its move is accepted, it is not giving way (stopped at the end of
    /// its release, it may still stand in the way it moves out of), and it may
    /// be called back from where it stands. Both calling a robot back and
    /// letting a charging robot go for work judge by this, so neither counts
    /// on a robot the other would not call. See ADR-095.
    fn callable_from_wait(&self, robot: Uuid, inputs: &[RobotInput]) -> bool {
        self.wait_moves
            .get(&robot)
            .is_some_and(|w| w.accepted && !w.aside)
            && inputs
                .iter()
                .find(|i| i.robot_id == robot)
                .is_some_and(|input| self.may_be_called_back(input))
    }

    /// Whether `input`'s robot, on its way to a wait node, may be called back
    /// for work from where it is now (see [`Self::call_back_from_wait`]).
    pub(super) fn may_be_called_back(&self, input: &RobotInput) -> bool {
        if !self.may_change_course(input, false) {
            return false;
        }
        drives_by_release(input) && self.releases.contains_key(&input.robot_id)
            || self.sets_off_from(input)
    }

    /// Whether `input`'s robot, stopped where it is now, could set off again from there: not
    /// by no node, as on a link it cannot turn on, nor from partway through a turn at a node.
    pub(super) fn sets_off_from(&self, input: &RobotInput) -> bool {
        self.world
            .as_ref()
            .is_none_or(|world| !world.starts(input).is_empty() && !world.turning_on_a_node(input))
    }

    /// The robot a task's mission is bound to, if that binding exists.
    pub(super) fn pinned_robot(&self, task_uuid: Uuid) -> Option<Uuid> {
        let mission_id = self.mission_of_task(task_uuid)?;
        self.mission_robot.get(&mission_id).copied()
    }

    /// Resolve an order's pinned-robot name (a serial) to the session `Uuid` the
    /// allocator keys on. `None` if no connected robot carries that serial.
    ///
    /// An order names a robot by its stable master-data serial
    /// ([`RobotInput::serial_number`]), never by the ephemeral session id it
    /// cannot know — this is where the two meet.
    pub(super) fn resolve_robot(serial: &str, inputs: &[RobotInput]) -> Option<Uuid> {
        inputs
            .iter()
            .find(|input| input.serial_number.as_deref() == Some(serial))
            .map(|input| input.robot_id)
    }

    /// Allocate tasks whose mission is already bound to a robot, honouring the
    /// binding. A bound robot that is busy, tripped, charging, held for a move
    /// of the fleet's own, or out of service simply waits — the task stays
    /// pending and is offered again next tick, which is what a transport wants
    /// (the payload is on that robot and nowhere else). A switched-off robot is
    /// the same case: the work waits for it to come back rather than going to a
    /// robot the order did not name.
    ///
    /// A robot's report alone does not free it of a move the fleet holds: one
    /// back from a reboot, or not yet sent the move, reads idle. Work sent then
    /// would go out beside the move, and the two would take over each other's
    /// route.
    ///
    /// Its payload is judged again here: the tick judged it before it took in this
    /// tick's orders, and an order may say a payload is aboard.
    ///
    /// A robot a held mission locks starts nothing new, an update included: where
    /// the payload it may carry is comes first. See ADR-035. One it keeps where it is
    /// ([`Self::kept_robots`]) goes on with nothing, and one that is to make a pick or a drop
    /// again does that first ([`Self::to_make_again`]). Nothing goes out in the tick work of
    /// its fails ([`Self::has_work_broken_off`]).
    fn allocate_pinned(&self, tasks: &[TaskView], inputs: &[RobotInput]) -> Vec<Allocation> {
        if tasks.is_empty() {
            return Vec::new();
        }
        let bound = self.bound_missions();
        let locked = self.held_robots();
        let kept = self.kept_robots(inputs);
        let mut claimed: HashSet<Uuid> = HashSet::new();
        let mut allocations = Vec::new();
        for view in tasks {
            let Some(robot_id) = self.pinned_robot(view.task_id) else {
                continue;
            };
            let regardless = self.goes_on_regardless(view.task_id);
            if !regardless && !self.takes_work(robot_id) {
                continue;
            }
            let Some(mission) = self.mission_of(view.task_id) else {
                continue;
            };
            if locked.contains(&robot_id) && !Self::under_way(mission) || kept.contains(&robot_id) {
                continue;
            }
            let again = self.to_make_again(robot_id);
            let is_next = again.is_empty() || again.contains(&mission.id());
            if !is_next || self.has_work_broken_off(robot_id) {
                continue;
            }
            let free = inputs.iter().any(|input| {
                input.robot_id == robot_id
                    && (regardless || self.payload_fits(input, mission, &bound))
                    && self.handles_load_of(input, mission)
                    && !self.waits_for_charge(mission, input)
                    && input.available
                    && !input.tripped
                    && self.robot_in_service(input)
            }) && !self.charge_assignments.contains_key(&robot_id)
                && !self.holds_own_move(robot_id)
                && !self.has_work_out(robot_id)
                && claimed.insert(robot_id);
            if free {
                allocations.push(Allocation {
                    task_id: view.task_id,
                    robot_id,
                });
            }
        }
        allocations
    }

    /// Whether `mission`, naming `input`'s robot, waits because the robot is low or
    /// its charge is not known. The robot finishes what it began, and puts down a
    /// payload it carries, which keeps it from a charger; it takes nothing else. A
    /// payload it has yet to take on keeps it from none ([`Self::drops_later`]). An
    /// update has a rule of its own for a low robot, once it arrives.
    fn waits_for_charge(&self, mission: &Mission, input: &RobotInput) -> bool {
        let puts_down = crate::payload_hold::starts_laden(mission) && !self.drops_later(mission);
        !Self::under_way(mission)
            && !puts_down
            && (self.charge_unknown(input)
                || self.needs_charging(input) && !Self::updates_software(mission))
    }

    /// The robots with nothing to do but work that waits for their charge
    /// ([`Self::waits_for_charge`]). That work is not one they are on: they can be
    /// moved out of the way, and wait for a charger as an idle robot does. Work sent
    /// whose answer has not come may be under way, so it is not waiting.
    pub(super) fn waiting_on_charge(&self, inputs: &[RobotInput]) -> HashSet<Uuid> {
        let mut waiting = HashSet::new();
        let mut on_other_work = self.held_robots();
        on_other_work.extend(self.task_robot.values());
        for mission in self.missions.iter().filter(|m| !m.state().is_terminal()) {
            let Some(robot) = self.mission_robot.get(&mission.id()) else {
                continue;
            };
            let sent = mission.dag().tasks().iter().any(|task| {
                let id = task.id().as_uuid();
                self.awaited_answers.contains_key(&id) || self.unanswered.contains_key(&id)
            });
            let waits = !sent
                && inputs
                    .iter()
                    .any(|i| i.robot_id == *robot && self.waits_for_charge(mission, i));
            if waits {
                waiting.insert(*robot);
            } else {
                on_other_work.insert(*robot);
            }
        }
        &waiting - &on_other_work
    }

    /// Whether the site has this robot in service, and it stands where it can be sent from
    /// and moved by no hand but the fleet's. See ADR-068.
    ///
    /// Robots are the one override kind with no design layer: `enabled` for a
    /// robot is the override or nothing, and nothing means available. The row
    /// names the robot by its instance id, which a serial correction leaves
    /// alone.
    ///
    /// Switching a robot off does **not** interrupt what it is carrying. It stops
    /// being given *new* work, the same shape as upstream, where an override
    /// cannot recall an order already published.
    pub(super) fn robot_in_service(&self, input: &RobotInput) -> bool {
        !self.off_graph.contains(&input.robot_id)
            && !self.stranded.contains(&input.robot_id)
            && !self.is_stray(input.robot_id)
            && self.overrides.robot_available(input.robot_id)
    }

    /// Whether the fleet has work out with `robot` (see [`Self::robots_with_work_out`]).
    pub(super) fn has_work_out(&self, robot: Uuid) -> bool {
        self.robots_with_work_out().any(|has| has == robot)
    }

    /// The robots with a task they accepted that has not ended, one they have yet to answer
    /// for, or one taken away that they may still have, in no order. Such a robot is
    /// not free, whatever its last report says: a report a frame behind the acceptance
    /// still reads idle, one that moves may leave its work out, and work decided for it then
    /// would take over the route it drives.
    pub(super) fn robots_with_work_out(&self) -> impl Iterator<Item = Uuid> {
        self.task_robot
            .values()
            .chain(self.unanswered.values())
            .chain(self.awaited_answers.values())
            .copied()
            .chain(self.robots_withdrawn_from())
    }

    /// What `input`'s robot can do as work asks for it: what it may use now,
    /// with the docks it can drive among `docks`, the payloads it carries
    /// among `payloads` and the work it is not kept off.
    pub(super) fn work_capabilities(
        &self,
        input: &RobotInput,
        docks: &WantedDocks,
        payloads: &[(String, String)],
    ) -> Capabilities {
        self.with_docks_and_payloads(self.usable_capabilities(input), input, docks, payloads)
    }

    /// `capabilities` of `input`'s robot with the docks and payloads of
    /// [`Self::work_capabilities`] that it does as well.
    pub(super) fn with_docks_and_payloads(
        &self,
        mut capabilities: Capabilities,
        input: &RobotInput,
        docks: &WantedDocks,
        payloads: &[(String, String)],
    ) -> Capabilities {
        for (cap, dock) in &docks.docks {
            if Self::drives_docks(input, std::iter::once(dock)) {
                capabilities.add(cap.clone());
            }
        }
        for ask in &docks.slots {
            if self.has_a_slot_for(input, ask.payload.as_deref(), &ask.docks, ask.takes_in) {
                capabilities.add(ask.capability.clone());
            }
        }
        for (cap, payload) in payloads {
            if self.payload_facts.carries(input.robot_id, payload)
                && Self::handles_load(input, payload)
            {
                capabilities.add(cap.clone());
            }
        }
        self.add_work_not_kept_off(&mut capabilities, input.robot_id);
        capabilities
    }

    /// Whether `input`'s robot is down to where it is sent to charge, on a site
    /// with a charger: it takes no new work then, but waits for a charger, as
    /// work given to it would drain it on past the threshold job after job while
    /// every charger was taken at the moment each job ended. With no charger on
    /// the site it works on: nothing would ever take it back. An unreadable
    /// charge is not low (see [`Self::start_charge_cycles`]).
    pub(super) fn needs_charging(&self, input: &RobotInput) -> bool {
        !self.chargers.is_empty() && input.battery.is_finite() && input.battery <= self.low_soc
    }

    /// Whether the fleet does not know how charged `input`'s robot is, on a site
    /// with a charger: the robot has not said it since it started, or has left it
    /// unsaid for [`SOC_UNKNOWN_AFTER_MS`], the time it was not heard counted in. It
    /// takes no new work then. The fleet
    /// cannot tell when to send it to charge, and a robot run flat on the road
    /// blocks the ones behind it, where one left out costs only its own work.
    /// Work it already has it finishes. With no charger on the site, charging it
    /// is not the fleet's to do. See ADR-114.
    pub(super) fn charge_unknown(&self, input: &RobotInput) -> bool {
        let long_unsaid = || {
            !input.battery_said
                && self
                    .soc_said_at
                    .get(&input.robot_id)
                    .is_some_and(|(said, _)| {
                        self.clock.sim_time_ms().saturating_sub(*said)
                            >= super::SOC_UNKNOWN_AFTER_MS
                    })
        };
        !self.chargers.is_empty() && (!input.battery.is_finite() || long_unsaid())
    }

    /// The least `SoC` a charging robot is let go at for `task`: lower for an
    /// order as urgent as the site's policy names, unless only its waiting made
    /// it so.
    fn release_floor(&self, task: Uuid) -> f64 {
        let urgent = self.release_for_urgent.is_some_and(|level| {
            self.mission_of_task(task)
                .and_then(|mission| self.orders.record_of_mission(mission))
                .is_some_and(|r| {
                    r.order().spec().priority >= level && r.priority_by() != PrioritySetBy::Waiting
                })
        });
        if urgent {
            self.release_for_urgent_soc.min(self.release_for_work_soc)
        } else {
            self.release_for_work_soc
        }
    }

    /// How urgent the order `task` works for is (higher = more urgent); normal
    /// for a task of no order.
    pub(super) fn task_priority(&self, task: Uuid) -> OrderPriority {
        self.mission_of_task(task)
            .and_then(|mission| self.orders.record_of_mission(mission))
            .map_or(OrderPriority::Normal, |r| r.order().spec().priority)
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod turn_tests;
