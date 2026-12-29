//! Mission progress: reading task progress off state reports and robot events, and
//! work a robot lost.

use super::{
    Alarm, AlarmCode, AlarmGrade, AlarmOrigin, AlarmRecovery, ChargeStage, EndReason, EndedStop,
    FleetCore, HashMap, HashSet, InitIntent, Interrupt, InterruptIntent, LOST, MissionId, ParkMove,
    ProbeEvent, ReclaimAction, ReclaimVerdict, ReportedAlarm, RobotFaultState, RobotInput,
    RobotTaskEvent, SOFTWARE_UPDATE, TASK_MISMATCH_CODE, Task, TaskBinding, TaskId, TaskState,
    Uuid, alarm_params, capability, drives_by_release,
};

impl FleetCore {
    /// Applies the task events each robot reported this tick, keeping a failure's
    /// handshake, whether it failed before it started, and its cause.
    pub(super) fn apply_task_events(&mut self, inputs: &[RobotInput]) {
        for input in inputs {
            for event in &input.task_events {
                // An earlier try's report is dropped first: it says nothing of
                // the try out now, nor of the hold that try may stand under.
                if self.take_answer(input, event) {
                    continue;
                }
                if self.charged_enough(input, event) {
                    let task_id = event.task_id();
                    self.watch_before_charge_done(input, task_id);
                    self.apply_robot_event(&RobotTaskEvent::TaskCompleted {
                        robot_id: input.robot_id,
                        task_id,
                    });
                    continue;
                }
                if let RobotTaskEvent::TaskFailed {
                    task_id,
                    error,
                    handshake,
                    ..
                } = event
                {
                    // Only a failure the task can take now is evidence of this run. A
                    // copy that lands while the task already failed (held, say) would
                    // outlive the hold and speak for the run a person resumes; one for
                    // work already over, or for the fleet's own moves, which no mission
                    // holds, would be read by nothing and left by nothing.
                    let takes_it = self
                        .find_task(*task_id)
                        .is_some_and(|t| t.state().can_transition_to(TaskState::Failed));
                    if !takes_it {
                        self.apply_robot_event(event);
                        continue;
                    }
                    if let Some(handshake) = handshake {
                        self.handshake_failures.insert(*task_id, handshake.clone());
                    }
                    if self.find_task(*task_id).is_some_and(|t| {
                        matches!(t.state(), TaskState::Assigned | TaskState::Dispatched)
                    }) {
                        self.failed_unstarted.insert(*task_id);
                    }
                    // The robot's own word counts whatever its state says by now: the
                    // stop may have been released before the ending was heard, and one
                    // an alarm called for reads as a fault.
                    let cause = if input.reported_fault == RobotFaultState::EmergencyStop
                        || error == probe_fleet_interface::EMERGENCY_STOP
                    {
                        EndReason::EmergencyStop
                    } else {
                        EndReason::TaskFailed
                    };
                    self.failure_causes.insert(*task_id, cause);
                }
                if let RobotTaskEvent::TaskCompleted { task_id, .. } = event {
                    self.watch_before_charge_done(input, *task_id);
                }
                self.apply_robot_event(event);
            }
        }
    }

    /// Whether `event` says that `input`'s robot ended its charge by itself with the
    /// `SoC` the fleet was charging it to: the charge is done, whoever ended it.
    fn charged_enough(&self, input: &RobotInput, event: &RobotTaskEvent) -> bool {
        let ended = matches!(event, RobotTaskEvent::TaskFailed { error, .. }
            if error == probe_fleet_interface::CHARGE_ENDED);
        let cycle = self.charge_assignments.get(&input.robot_id);
        ended
            && cycle.is_some_and(|cycle| {
                cycle.charge_task == event.task_id() && input.battery >= cycle.target_soc
            })
    }

    /// Watches the `SoC` of `input`'s frame before the charger's word that its
    /// charge `task` is done is taken, by task event or by the frame's list of
    /// finished tasks: the frame may show the charge's last rise, and a jump in
    /// it is no normal end.
    fn watch_before_charge_done(&mut self, input: &RobotInput, task: Uuid) {
        if self
            .charge_assignments
            .get(&input.robot_id)
            .is_some_and(|cycle| cycle.charge_task == task && cycle.stage == ChargeStage::Charging)
        {
            let now = self.clock.sim_time_ms();
            self.watch_charge_progress(input, now);
        }
    }

    /// Takes the fleet's own tasks a robot lists as finished on its state
    /// stream, as the task event a robot of the other kind sends. Without this a
    /// robot that reports completion only there never arrives at the charger
    /// and never finishes a park move, so the cycle and the swap wait for good.
    /// The list repeats every frame; a task taken once is no longer the fleet's
    /// own or no longer awaited, so a repeat changes nothing.
    fn take_own_task_endings(&mut self, input: &RobotInput) {
        let finished: Vec<Uuid> = input
            .reported_completed
            .iter()
            .copied()
            .filter(|task| self.is_own_task(input.robot_id, *task))
            .collect();
        for task_id in finished {
            self.watch_before_charge_done(input, task_id);
            self.settle_course_change(input.robot_id, task_id);
            self.apply_robot_event(&RobotTaskEvent::TaskCompleted {
                robot_id: input.robot_id,
                task_id,
            });
        }
    }

    /// Reconstruct a task→robot binding from a robot's **reported** execution,
    /// not from a dispatch we sent. See ADR-051.
    ///
    /// The binding (`task_robot`/`mission_robot`) is built at [`confirm_dispatch`]
    /// and lives only in memory, so a reconnect leaves the fleet holding the task
    /// with no record of who is driving it. When the robot re-reports the task it
    /// is executing, this re-pins it — but **only fills a gap**: an existing
    /// binding is never moved, so a stale or lying report cannot steal a task the
    /// fleet already pinned at intake or dispatch (the same rule
    /// [`confirm_dispatch`]'s `or_insert` keeps). Nor does it bind a task that
    /// has ended or that the fleet does not hold: a robot may keep naming a task
    /// the fleet already failed, and binding it would hand the robot work that is
    /// over. Returns whether it reconstructed a binding that was missing.
    ///
    /// [`reconcile_mission_progress`](Self::reconcile_mission_progress) calls it
    /// with the task the robot names in `RobotStateUpdated::executing_task`.
    ///
    /// [`confirm_dispatch`]: Self::confirm_dispatch
    #[must_use]
    pub fn reconcile_binding(&mut self, task_uuid: Uuid, robot_id: Uuid) -> bool {
        if self.task_robot.contains_key(&task_uuid)
            || self.find_task(task_uuid).is_none_or(|task| {
                matches!(
                    task.state(),
                    TaskState::Completed | TaskState::Failed | TaskState::Cancelled
                )
            })
        {
            return false;
        }
        self.task_robot.insert(task_uuid, robot_id);
        if let Some(mission_id) = self.mission_of_task(task_uuid) {
            self.mission_robot.entry(mission_id).or_insert(robot_id);
        }
        true
    }

    /// A tripped robot is excluded from dispatch and cannot be relied on to
    /// report a terminal event for what it already holds — without this sweep
    /// its in-flight task (and the `task_robot` entry pinning it) leaks forever
    /// and the owning mission can never resolve. Parity with the energy path,
    /// which abandons a tripped robot's charge cycle in `energy_tick`. An update
    /// hold stands: the install's outcome or a person ends it.
    pub(super) fn fail_tripped_robots_work(&mut self, inputs: &[RobotInput]) {
        for input in inputs {
            if !input.tripped {
                continue;
            }
            // Sorted: `HashMap` iteration order is per-instance random and the
            // emitted event order must not depend on it (determinism gate).
            let mut held: Vec<Uuid> = self
                .task_robot
                .iter()
                .filter(|(_, robot)| **robot == input.robot_id)
                .map(|(task, _)| *task)
                .filter(|task| !self.is_update_hold(*task))
                .collect();
            held.sort_unstable();
            for task_uuid in held {
                if let Some(task) = self.find_task_mut(task_uuid) {
                    let _ = task.fail();
                }
                self.failure_causes
                    .insert(task_uuid, EndReason::CircuitBreaker);
                self.task_robot.remove(&task_uuid);
                self.end_route(input.robot_id, task_uuid);
                let envelope = self.envelope();
                self.append(ProbeEvent::TaskFailed {
                    envelope,
                    task_id: task_uuid.to_string(),
                    robot_id: input.robot_id.to_string(),
                    error: "robot circuit breaker tripped".into(),
                });
            }
        }
    }

    /// A robot re-reporting its execution rebuilds the mission state lost on a
    /// restart, before the tick's decisions read it (ADR-051): the
    /// `task_robot`/`mission_robot` bindings the fleet forgot, and the frontier it
    /// missed (tasks the robot finished while the fleet was down). Gap-fill and
    /// forward-only, so a stale report cannot move a pinned task or un-complete
    /// one; a report of a mission the fleet no longer holds is skipped (the
    /// upstream-resubmit aggregate problem). For a robot that reports completion
    /// on the state stream (conduit) this is also the normal completion path; for
    /// one that sends task events the list is empty and this is inert.
    /// Restored work no robot reclaims is taken from its robot once the claim window closes.
    pub(super) fn reconcile_reports(&mut self, inputs: &[RobotInput]) -> Vec<InterruptIntent> {
        let mut stops = Vec::new();
        // Before anything a report ends: a reading that comes with its pick's end
        // is in what the order's end says.
        self.take_scans(inputs);
        self.note_unsaid_drives(inputs);
        // One read back is kept until its robot is there to be judged.
        let taken_off = &self.taken_off;
        self.uncommanded.retain(|robot, watch| {
            inputs.iter().any(|i| i.robot_id == *robot)
                || watch.stray.is_some() && !taken_off.contains_key(robot)
        });
        for input in inputs {
            self.take_own_task_endings(input);
            let remembered = match self.memory_not_held(input) {
                Some(task) => {
                    self.forgotten.push((input.robot_id, task));
                    None
                }
                None => input.reported_task,
            };
            // Work the fleet ended that the robot still runs, such as a cancel it
            // is carrying out through a door, shows only in its raw report: the
            // fleet let go of its own memory of the task when it ended it.
            let executing = input
                .reported_executing
                .filter(|task| self.reported_task_variant(input.robot_id, *task) == Some("ended"))
                .or(remembered);
            stops.extend(self.watch_uncommanded(input, executing));
            stops.extend(self.judge_reported_task(
                input.robot_id,
                executing,
                input.silent,
                input.handover.heard_wall_ms,
            ));
            self.reconcile_mission_progress(
                input.robot_id,
                input.reported_task,
                input.reported_mission,
                &input.reported_completed,
            );
        }
        self.settle_unclaimed_work(inputs);
        self.watch_lost_work(inputs);
        self.let_go_moves_of_robots_at_work(inputs);
        self.watch_lost_moves(inputs);
        stops
    }

    /// The task the robot's session remembers it on that the robot is not on
    /// and that is not its live work: one that ended, one the fleet does not
    /// hold, or one another robot holds. Such a task is to be forgotten, not
    /// judged as the robot's report.
    ///
    /// The session's memory stands for the robot's word only where the robot
    /// cannot say it holds nothing. A robot whose state is full fidelity, heard
    /// saying it runs no such task since it took it, has none: it may have rebooted without it,
    /// or been cancelled off a task it no longer held, and either way no ending
    /// of the task will come to clear the memory. Left standing, the memory
    /// would tell the robot to stop work it does not have, raise
    /// `robot_task_mismatch` and keep it busy for good. The robot's own live
    /// work is left to [`Self::watch_lost_work`] and its claim window.
    fn memory_not_held(&self, input: &RobotInput) -> Option<Uuid> {
        let task = input.reported_task?;
        (!input.silent
            && input.capabilities.has(capability::FULL_FIDELITY_STATE)
            && input.said_on() != Some(task)
            && self.reported_task_variant(input.robot_id, task).is_some())
        .then_some(task)
    }

    /// End the work a robot came back without (ADR-088): a mission bound to a
    /// robot with a task out with it, while the robot is on none of the
    /// mission's tasks and lists none of those out as finished, for a whole
    /// claim window. It ends the way restored work no robot
    /// reclaims does ([`Self::end_unclaimed_mission`]), and the robot's
    /// session forgets the lost tasks.
    ///
    /// Only a robot whose state is full fidelity counts: for any other, saying
    /// nothing is not saying it holds nothing. Nor is it for one that may be on the work
    /// and not say so ([`Self::may_work_unsaid`]): the window counts from where it stands.
    /// The window absorbs the frames a robot sends before it has taken a dispatch in. An
    /// update hold is never out with a robot that way: it was sent none.
    fn watch_lost_work(&mut self, inputs: &[RobotInput]) {
        if self.awaiting_handover {
            return;
        }
        let now = self.clock.sim_time_ms();
        let mut seen: HashSet<MissionId> = HashSet::new();
        let mut lost: Vec<(MissionId, Uuid, Vec<Uuid>)> = Vec::new();
        for input in inputs
            .iter()
            .filter(|i| !i.silent && i.capabilities.has(capability::FULL_FIDELITY_STATE))
        {
            if self.may_work_unsaid(input) {
                continue;
            }
            for (mission_id, robot) in &self.mission_robot {
                if *robot != input.robot_id || self.held.contains_key(mission_id) {
                    continue;
                }
                let Some(mission) = self
                    .missions
                    .iter()
                    .find(|m| m.id() == *mission_id && !m.state().is_terminal())
                else {
                    continue;
                };
                let out: Vec<Uuid> = mission
                    .dag()
                    .tasks()
                    .iter()
                    .filter(|t| t.task_type() != SOFTWARE_UPDATE)
                    .filter(|t| matches!(t.state(), TaskState::Dispatched | TaskState::InProgress))
                    .map(|t| t.id().as_uuid())
                    .filter(|t| self.task_robot.get(t) == Some(robot))
                    .collect();
                if out.is_empty() {
                    continue;
                }
                // Known = the robot is on a task of the mission, lists a task that
                // is out as finished, or reports how one ended: a failure a robot
                // kept across a reboot comes in the frame that shows it running
                // nothing, and the task events after this judge it by its cause.
                // A leg it finished earlier, or the mission id alone, says
                // nothing of the task now out.
                let of_mission = |task: &Uuid| self.mission_of_task(*task) == Some(*mission_id);
                let ended = |event: &RobotTaskEvent| ends_one_of(event, &out);
                let knows = input.reported_executing.iter().any(of_mission)
                    || input.reported_completed.iter().any(|t| out.contains(t))
                    || input.task_events.iter().any(ended);
                if knows {
                    continue;
                }
                seen.insert(*mission_id);
                let since = *self.lost_work.entry(*mission_id).or_insert(now);
                let booted_since = input.handover.report.boot_id.as_ref().is_some_and(|boot| {
                    out.iter()
                        .any(|task| self.task_boot.get(task).is_some_and(|sent| sent != boot))
                });
                if booted_since || now.saturating_sub(since) >= self.lost_work_window_ms {
                    lost.push((*mission_id, input.robot_id, out));
                }
            }
        }
        self.lost_work.retain(|mission, _| seen.contains(mission));
        let own: HashSet<Uuid> = [&self.wait_moves, &self.park_moves, &self.rejoin_moves]
            .into_iter()
            .flat_map(|moves| moves.values().map(|m| m.task))
            .chain(
                self.charge_assignments
                    .values()
                    .flat_map(|cycle| [cycle.nav_task, cycle.charge_task]),
            )
            .collect();
        let mut boots = std::mem::take(&mut self.task_boot);
        boots.retain(|task, _| {
            self.task_robot.contains_key(task) || own.contains(task) || self.is_withdrawn_out(*task)
        });
        self.task_boot = boots;
        lost.sort_unstable_by_key(|(mission, _, _)| mission.as_uuid());
        for (mission, robot, tasks) in lost {
            self.lost_work.remove(&mission);
            tracing::warn!(%mission, %robot, "the robot came back without its work");
            self.end_unclaimed_mission(mission, Some(robot), inputs, LOST);
            self.forgotten
                .extend(tasks.into_iter().map(|task| (robot, task)));
            self.end_route_of(robot, mission);
        }
    }

    /// Sends again, under a new id, each move of the fleet's own (to a wait
    /// node, a park node or back onto the network) a robot took and came back
    /// without: as [`Self::watch_lost_work`] judges lost work, the robot is
    /// on none of it and lists it as finished in none of its full-fidelity
    /// reports for a whole claim window, or reports a boot other than the one
    /// it took the move on. Left taken, the move would keep the robot busy for
    /// good, and keep back the work of a robot giving way (see
    /// [`Self::held_for_giving_way`]). Here too the window counts from where the robot
    /// stands. The old id is noted ended, so a late
    /// report of it is told to stop. A charge cycle's drive or charge lost the
    /// same way is taken back by [`Self::lost_charge`]: left taken, it would
    /// keep the charger as well.
    ///
    /// A move the robot drives by releases with no route the fleet holds for
    /// it is sent again, as lost the other way: its robot stands at the end of
    /// what it was let on, and with no route traffic lets it no further, waits
    /// for nothing and raises no stall, so it would stand there for good. Sent
    /// again, the move is routed afresh from where it stands. It is sent again
    /// only when a whole tick has not given it a route: this runs before the
    /// tick takes routes back ([`Self::restore_routes`]), and on a robot's first
    /// report after a restart that is what gives the move its kept route under
    /// its own id, the robot's release with it. Nor is it sent again while its
    /// robot, which says what route it holds, is asked for that route (see
    /// [`Self::ask_routes`]): the answer gives the move its route under its
    /// own id.
    fn watch_lost_moves(&mut self, inputs: &[RobotInput]) {
        if self.awaiting_handover {
            return;
        }
        let now = self.clock.sim_time_ms();
        let mut seen = HashSet::new();
        let mut lost = Vec::new();
        let mut routeless_now = HashMap::new();
        for input in inputs
            .iter()
            .filter(|i| !i.silent && i.capabilities.has(capability::FULL_FIDELITY_STATE))
        {
            let robot = input.robot_id;
            let Some(task) = self.own_move_taken(robot) else {
                continue;
            };
            let routeless = sends_routeless_move_again(input, task)
                && !self.routes.contains_key(&robot)
                && !self.awaits_route_word(input);
            // Let go only once it stands, at the end of what it was let on:
            // stopped by it on a link, it may face no way it can set off on.
            if routeless {
                if self.routeless_moves.get(&robot) == Some(&task) && self.may_turn_here(input) {
                    tracing::warn!(%robot, %task, "the robot drives the fleet's move with no route the fleet holds for it");
                    lost.push((robot, task));
                } else {
                    routeless_now.insert(robot, task);
                }
                continue;
            }
            // As with an order's work, a word of how it ended is no silence about it.
            if input.reported_executing == Some(task)
                || input.reported_completed.contains(&task)
                || input.task_events.iter().any(|e| ends_one_of(e, &[task]))
                || self.may_work_unsaid(input)
            {
                continue;
            }
            seen.insert(robot);
            let watched = self.lost_moves.entry(robot).or_insert((task, now));
            if watched.0 != task {
                *watched = (task, now);
            }
            let since = watched.1;
            let booted_since = input
                .handover
                .report
                .boot_id
                .as_ref()
                .is_some_and(|boot| self.task_boot.get(&task).is_some_and(|sent| sent != boot));
            if booted_since || now.saturating_sub(since) >= self.lost_work_window_ms {
                lost.push((robot, task));
            }
        }
        self.lost_moves.retain(|robot, _| seen.contains(robot));
        self.routeless_moves = routeless_now;
        for (robot, task) in lost {
            self.lost_moves.remove(&robot);
            if self.lost_charge(robot, task) {
                continue;
            }
            tracing::warn!(%robot, %task, "the robot came back without the fleet's move: it is sent again");
            let again = Uuid::new_v4();
            for moves in [
                &mut self.wait_moves,
                &mut self.park_moves,
                &mut self.rejoin_moves,
            ] {
                if let Some(m) = moves.get_mut(&robot).filter(|m| m.task == task) {
                    m.task = again;
                    m.accepted = false;
                }
            }
            if let Some(off) = self.reroutes.remove(&task) {
                self.reroutes.insert(again, off);
            }
            self.note_ended_tasks([task]);
            self.clear_route(robot);
        }
    }

    /// Compare the task `robot_id` reports it is on with what the fleet holds,
    /// the other half of taking a robot's report back (ADR-051). The same live
    /// task, or none: nothing to do. Work that ended: the robot is told to stop,
    /// once, and one heard keeping it past [`ENDED_TASK_GRACE_MS`] is for a
    /// person, unless it drives out the link it was on
    /// ([`Self::names_as_it_drives_out`]). A task the fleet does not hold, or one pinned to another robot:
    /// a person's (`robot_task_mismatch`); the robot stays out of assignment
    /// while it reports a task.
    ///
    /// A `silent` robot's report is the last it sent before it went quiet, so it
    /// is not judged until the robot is heard again: an alarm already standing
    /// stays, unless a person released the robot from what it says
    /// ([`Self::is_released_unheard`]), and a stop it could not hear is told again
    /// once it is heard, its grace counted from then. The same holds short of the
    /// offline threshold: the grace starts with the first report newer than the
    /// stop (`heard`, the robot's last-heard mark), so a robot whose link dropped
    /// as it was told is not taken for one that kept its task.
    pub(super) fn judge_reported_task(
        &mut self,
        robot_id: Uuid,
        executing: Option<Uuid>,
        silent: bool,
        heard: Option<i64>,
    ) -> Option<InterruptIntent> {
        if silent {
            self.ended_stops.retain(|(robot, _), _| *robot != robot_id);
            if !self.is_released_unheard(robot_id) {
                return None;
            }
        }
        let now_ms = self.clock.sim_time_ms();
        let source = robot_id.to_string();
        self.ended_stops
            .retain(|(robot, task), _| *robot != robot_id || Some(*task) == executing);
        let variant = executing.and_then(|task| self.reported_task_variant(robot_id, task));
        let (variant, stop) = match (variant, executing) {
            (Some("ended"), _) if silent => (None, None),
            (Some("ended"), Some(task)) => match self.ended_stops.get_mut(&(robot_id, task)) {
                None => {
                    // With no mark to tell reports apart, the grace runs from
                    // the stop.
                    let since = heard.is_none().then_some(now_ms);
                    self.ended_stops
                        .insert((robot_id, task), EndedStop { heard, since });
                    let stop = InterruptIntent {
                        robot_id,
                        interrupt: Interrupt::CancelTask { task_id: task },
                    };
                    (None, Some(stop))
                }
                Some(told) => {
                    if told.since.is_none() && told.heard != heard {
                        told.since = Some(now_ms);
                    }
                    let since = told.since;
                    let grace = self.stop_grace_ms(robot_id, task);
                    match since {
                        Some(since)
                            if now_ms.saturating_sub(since) > grace
                                && !self.names_as_it_drives_out(robot_id, task) =>
                        {
                            (Some("ended_kept"), None)
                        }
                        _ => (None, None),
                    }
                }
            },
            (variant, _) => (variant, None),
        };
        // One found moving on its own keeps its alarm until a person has it, whatever it
        // says of its work by then.
        let watch = self.uncommanded.get(&robot_id);
        let stray = watch.and_then(|watch| watch.stray.clone());
        let variant = variant.or(stray.as_ref().map(|stray| stray.variant));
        let transition = match variant {
            None => self
                .alarms
                .clear(&AlarmCode::new(TASK_MISMATCH_CODE), &source, now_ms),
            Some(variant) => {
                let detail = match variant {
                    _ if stray.is_some() => {
                        "The robot is heard on automatic and moves with no order of the fleet's — see whether a person drives it by hand, and check its mode switch and what it reports"
                    }
                    "taken" => "The robot reports a task another robot holds — check both",
                    "ended_kept" => {
                        "The robot keeps a task that ended after being told to stop — check it"
                    }
                    _ => "The robot reports a task the fleet does not hold — check it",
                };
                let named = stray.as_ref().and_then(|stray| stray.task);
                let task = executing.or(named).map(|t| t.to_string());
                let mut params = alarm_params([
                    ("variant", variant.to_owned()),
                    ("task", task.unwrap_or_default()),
                ]);
                params.extend(stray.into_iter().flat_map(|stray| stray.params));
                self.alarms.raise(
                    Alarm::new(
                        TASK_MISMATCH_CODE,
                        AlarmGrade::Danger,
                        detail,
                        &source,
                        now_ms,
                    )
                    .with_recovery(AlarmRecovery::Auto)
                    .with_origin(AlarmOrigin::Control)
                    .with_params(params),
                )
            }
        };
        if let Some(t) = transition {
            self.emit_alarm_transition(t);
        }
        stop
    }

    /// What is wrong with `task` as the one `robot_id` reports it holds: `None`
    /// for its own live task or a live one bound to no robot, `"ended"` for one
    /// that ended, `"taken"` for one another robot holds ([`Self::is_anothers`]),
    /// `"unknown"` for one the fleet does not hold.
    pub(super) fn reported_task_variant(&self, robot_id: Uuid, task: Uuid) -> Option<&'static str> {
        if self.is_own_task(robot_id, task) {
            return None;
        }
        let task_id = TaskId::from_uuid(task);
        let live = self.missions.iter().find_map(|m| {
            m.dag()
                .task(task_id)
                .map(|t| !t.state().is_terminal() && !m.state().is_terminal())
        });
        match live {
            Some(true) => self.is_anothers(task, robot_id).then_some("taken"),
            Some(false) => Some("ended"),
            None if self.ended_tasks.1.contains(&task) => Some("ended"),
            None => Some("unknown"),
        }
    }

    /// Whether a robot other than `robot` has `task`: the one it is bound to, or, where
    /// none is known to be on it, as after a restart, the one its mission is bound to.
    pub(super) fn is_anothers(&self, task: Uuid, robot: Uuid) -> bool {
        let of_mission = || self.mission_robot.get(&self.mission_of_task(task)?);
        let holder = self.task_robot.get(&task).or_else(of_mission);
        holder.is_some_and(|holder| *holder != robot)
    }

    /// Whether `event` is `robot`'s word of a task another robot has, which is left: a robot
    /// repeats how its last task ended until its next dispatch, and that task may have gone
    /// to another since, on the same try.
    pub(super) fn is_of_anothers(&self, robot: Uuid, event: &RobotTaskEvent) -> bool {
        let task = event.task_id();
        let anothers = self.is_anothers(task, robot);
        if anothers {
            tracing::info!(%robot, %task, "a robot's word of a task another robot has is left");
        }
        anothers
    }

    /// Decides the handovers to send this tick: every announcement is answered,
    /// and one a robot has not taken is sent again. Notes the boot each robot
    /// runs, for [`watch_lost_work`](Self::watch_lost_work). See ADR-088.
    ///
    /// The verdict on the task the robot holds follows the reconnect table
    /// (ADR-051): its own live task carries on, one that ended is dropped, and
    /// one the fleet does not hold or another robot holds is held for a person.
    /// A frame of another boot than the announced one says nothing of what this
    /// boot holds, so it gives no verdict.
    pub(super) fn plan_handovers(&mut self, inputs: &[RobotInput]) -> Vec<InitIntent> {
        let now = self.clock.sim_time_ms();
        let robots: HashSet<Uuid> = inputs.iter().map(|i| i.robot_id).collect();
        self.handovers.retain(&robots);
        self.robot_boot.retain(|robot, _| robots.contains(robot));
        let mut inits = Vec::new();
        for input in inputs {
            let handover = &input.handover;
            if let Some(boot) = &handover.report.boot_id {
                self.robot_boot.insert(input.robot_id, boot.clone());
            }
            let heard = !input.silent && handover.heard_wall_ms.is_some();
            if self
                .handovers
                .warn_unannounced(input.robot_id, handover, heard)
            {
                tracing::warn!(
                    robot = %input.robot_id,
                    "the robot does not announce itself: it runs without a handover",
                );
            }
            if self
                .handovers
                .warn_no_layout(input.robot_id, handover, heard)
            {
                tracing::warn!(
                    robot = %input.robot_id,
                    "the robot reports no layout: it is dispatched without the layout check and left out of the rollout",
                );
            }
            // Whether it stands for a stop still to be read only its own word tells, and
            // a handover without that lets it go.
            if self.kept_stopped.unread && !heard {
                continue;
            }
            if !self.handovers.due(input.robot_id, handover, heard, now) {
                continue;
            }
            let Some(announce) = &handover.announce else {
                continue;
            };
            let this_boot = handover.report.boot_id.as_deref() == Some(announce.boot_id.as_str());
            let reclaim = input
                .reported_executing
                .filter(|_| this_boot)
                .map(|task| ReclaimVerdict {
                    task_id: task,
                    action: match self.reported_task_variant(input.robot_id, task) {
                        None => ReclaimAction::Continue,
                        Some("ended") => ReclaimAction::Cancel,
                        Some(_) => ReclaimAction::Hold,
                    },
                })
                .into_iter()
                .collect();
            inits.push(InitIntent {
                robot_id: input.robot_id,
                boot_id: announce.boot_id.clone(),
                reclaim,
                // The robot takes the handover whole and lets go of a pause it
                // does not name, so a pause of the drive shadow is named too,
                // and so is one it holds while letting it go would drive a
                // route the fleet does not hold.
                paused: self.is_stray(input.robot_id)
                    || self.paused.contains(&input.robot_id)
                    || self.shadow_paused.contains_key(&input.robot_id)
                    || self.held_for_restore(input)
                    || (input.paused && self.pause_stands(input)),
                not_ready: self
                    .readiness
                    .get(&input.robot_id)
                    .map(|r| r.unready.iter().map(|u| u.code().to_owned()).collect())
                    .unwrap_or_default(),
            });
        }
        inits
    }

    /// Reconstruct a robot's mission **execution progress** from its recovery
    /// report (ADR-051) — the increment above
    /// [`reconcile_binding`](Self::reconcile_binding).
    ///
    /// After a restart the fleet's mission frontier is stale: it forgot which
    /// robot drives which task, and it missed any task the robot completed while
    /// the fleet was down. The robot holds that truth and re-reports it. This
    /// applies the report to a mission the fleet **still holds**:
    ///
    /// - each task in `completed` the fleet holds and has not already finished is
    ///   forced to `Completed`, so its successors become ready and dispatch and the
    ///   fleet does not re-run it (an explicit list, so a fan-in mission recovers
    ///   too — inference from the executing task alone could not tell which of
    ///   several parallel branches were done);
    /// - the `executing` task is pinned to the robot and forced to `InProgress`,
    ///   so the fleet neither re-dispatches it (the robot is already on it) nor
    ///   waits on a binding it forgot — and a later real `TaskCompleted` for it is
    ///   a valid `InProgress → Completed` move;
    /// - the `mission` binding is gap-filled to the robot, covering the moment the
    ///   robot is between tasks and names no `executing` one.
    ///
    /// Forward-only and gap-fill: it never un-completes a task, never moves a live
    /// binding, and ignores any reported task/mission the fleet no longer holds —
    /// that mission was not restored (the upstream-resubmit aggregate problem, out
    /// of scope: the upstream re-issues it with fresh ids). Returns whether it
    /// changed anything. Runs every tick. For a robot that reports progress only on
    /// the state stream (conduit) this is how its tasks complete in normal
    /// operation too; an adapter that sends task events reports an empty
    /// `completed` list, so for it this is inert.
    pub fn reconcile_mission_progress(
        &mut self,
        robot_id: Uuid,
        executing: Option<Uuid>,
        mission: Option<Uuid>,
        completed: &[Uuid],
    ) -> bool {
        let mut changed = false;

        // Tasks the robot finished during the outage: advance the frontier. One
        // pinned to another robot is not this robot's to finish. A finished task's
        // route goes with it, as on a `TaskCompleted` event: a robot reporting
        // over the state stream sends no such event. A held mission's late ending
        // needs none: holding the mission let go of the route already.
        //
        // The history hears the task end all the same, as it would from a task
        // event: the ops history, the rewind and the day's throughput count tasks
        // by these events whichever way the robot reports. One never seen running
        // is noted started first, so every completed task has its start.
        for &task_uuid in completed {
            // The try ended, as on a `TaskCompleted` event: a course change its
            // cancel made stands.
            self.settle_course_change(robot_id, task_uuid);
            if self.withdrawn_task_done(robot_id, task_uuid)
                || self.take_late_ending(robot_id, task_uuid, None)
            {
                changed = true;
                continue;
            }
            if self.is_anothers(task_uuid, robot_id) {
                continue;
            }
            let Some(was) = self
                .find_task(task_uuid)
                .map(Task::state)
                .filter(|state| !state.is_terminal())
            else {
                continue;
            };
            if let Some(task) = self.find_task_mut(task_uuid) {
                task.reconcile_state(TaskState::Completed);
                self.task_robot.remove(&task_uuid);
                self.end_route(robot_id, task_uuid);
                if was != TaskState::InProgress {
                    self.note_task_started(task_uuid, robot_id);
                }
                self.note_task_completed(task_uuid, robot_id);
                self.bind_by_its_word(task_uuid, robot_id);
                changed = true;
            }
        }

        // The task the robot is on now: pin it and mark it in-progress so it is
        // not re-offered. Only for a task the fleet still holds and wants, and no other
        // robot is pinned to.
        if let Some(task_uuid) = executing
            && self.mission_of_task(task_uuid).is_some()
            && !self.is_called_off(task_uuid)
            && !self.is_anothers(task_uuid, robot_id)
        {
            if self.reconcile_binding(task_uuid, robot_id) {
                changed = true;
            }
            if self.find_task(task_uuid).is_some_and(|task| {
                matches!(
                    task.state(),
                    TaskState::Pending | TaskState::Assigned | TaskState::Dispatched
                )
            }) && let Some(task) = self.find_task_mut(task_uuid)
            {
                task.reconcile_state(TaskState::InProgress);
                self.note_task_started(task_uuid, robot_id);
                changed = true;
            }
        }

        // The mission binding, for a robot reporting a mission but no task (between
        // legs). Gap-fill only — never moves a binding already pinned. A robot that broke the
        // mission off names it on, and does not have it for that.
        if let Some(mission_uuid) = mission {
            let mission_id = MissionId::from_uuid(mission_uuid);
            let mut missions = self.missions.iter();
            if missions.any(|m| m.id() == mission_id && !m.state().is_terminal())
                && !self.mission_robot.contains_key(&mission_id)
                && !self.has_let_go(mission_id, robot_id)
            {
                self.mission_robot.insert(mission_id, robot_id);
                changed = true;
            }
        }

        changed
    }

    /// The robots that carried a mission to its end since the last call, each
    /// once per mission: the runtime clears their circuit breakers.
    pub fn take_mission_successes(&mut self) -> Vec<Uuid> {
        std::mem::take(&mut self.mission_successes)
    }

    /// A mission reached a terminal state: drop its robot binding and, if it
    /// belonged to an order, resolve that order when it was the last one.
    pub(super) fn release_mission(&mut self, mission_id: MissionId, ok: bool) {
        let mut ok = ok;
        if let Some(hold) = self.winding_up.remove(&mission_id) {
            self.end_wound_up(mission_id, &hold, ok);
            // Carried where it was sent, the wrong payload is no delivery.
            ok &= !hold.is_wrong();
        }
        let carrier = self.mission_robot.remove(&mission_id);
        self.kept_for_robot.remove(&mission_id);
        if let Some(robot) = carrier {
            self.note_payload_left(mission_id, robot);
        }
        if let Some(outcome) = self.orders.note_mission_finished(mission_id, ok) {
            self.end_order(mission_id, carrier, &outcome);
        }
    }

    /// Whether `robot`'s failure report of `task` is a copy of one taken
    /// already, the task no longer able to fail: a robot carries its last
    /// failure in every state frame until its next dispatch, and a reconnect
    /// passes it on again. The first copy did the work; another records nothing.
    fn failure_taken_already(&self, task: Uuid, robot: Uuid) -> bool {
        let taken = !self
            .find_task(task)
            .is_some_and(|t| t.state().can_transition_to(TaskState::Failed));
        if taken {
            tracing::info!(%task, %robot, "a failure report of a task that cannot fail now is left");
        }
        taken
    }

    /// Binds the mission of `task`, which `robot` says ended just now, to `robot` where
    /// it is bound to none, as after a restart: its next leg, or its payload, is that
    /// robot's.
    pub(super) fn bind_by_its_word(&mut self, task: Uuid, robot: Uuid) {
        if let Some(mission) = self.mission_of_task(task) {
            self.mission_robot.entry(mission).or_insert(robot);
        }
    }

    /// Whether `event` is a late copy for a task the fleet ended and holds no
    /// more — a charge cycle, park, wait or rejoin move that finished or was let
    /// go, a move sent again under a new id, a retired mission's step — and is
    /// left: it surfaces as no
    /// mission task event. A route the robot still drives for the task ends
    /// with its completion.
    fn left_as_late(&mut self, event: &RobotTaskEvent) -> bool {
        let (robot, task) = (event.robot_id(), event.task_id());
        if !self.ended_tasks.1.contains(&task) || self.find_task(task).is_some() {
            return false;
        }
        tracing::info!(%robot, %task, "a late event of a task the fleet ended is left");
        if matches!(event, RobotTaskEvent::TaskCompleted { .. }) {
            self.task_robot.remove(&task);
            self.end_route(robot, task);
        }
        true
    }

    pub(super) fn apply_robot_event(&mut self, event: &RobotTaskEvent) {
        let robot_uuid = event.robot_id();
        // Synthetic charge tasks belong to the energy state machine, not the
        // mission DAG — absorb their events there so they never surface as
        // mission task events.
        if self.is_charge_task(robot_uuid, event.task_id()) {
            self.apply_charge_event(event);
            return;
        }
        if self.left_as_late(event) {
            return;
        }
        // A park move before a swap, or a move to a wait node, ends when the
        // robot arrives or gives up; a robot that gives up a park move is judged
        // off the graph after the swap, one that gives up a wait move is sent
        // again from where it stands.
        let own = |moves: &HashMap<Uuid, ParkMove>| {
            moves
                .get(&robot_uuid)
                .is_some_and(|park| park.task == event.task_id())
        };
        if own(&self.rejoin_moves) {
            self.apply_rejoin_event(event);
            return;
        }
        let (park, wait) = (own(&self.park_moves), own(&self.wait_moves));
        if (park || wait) && self.own_move_let_go(robot_uuid, event, park) {
            return;
        }
        if park || wait {
            if matches!(
                event,
                RobotTaskEvent::TaskCompleted { .. } | RobotTaskEvent::TaskFailed { .. }
            ) {
                if park {
                    self.park_moves.remove(&robot_uuid);
                } else {
                    self.wait_moves.remove(&robot_uuid);
                }
                self.reroutes.remove(&event.task_id());
                self.note_ended_tasks([event.task_id()]);
                self.clear_route(robot_uuid);
            }
            return;
        }
        let robot_id = robot_uuid.to_string();
        match event {
            // An event is noted only with the move it makes: one the task cannot
            // take — already moved there by the robot's state report (see
            // `reconcile_mission_progress`), already ended, or not yet running —
            // would note it twice or out of order, and the report notes whatever
            // move it makes itself. An event for a task the fleet does not hold
            // is noted as it comes.
            RobotTaskEvent::TaskStarted { task_id, .. } => {
                let moved = self
                    .find_task_mut(*task_id)
                    .is_none_or(|task| task.start().is_ok());
                if moved {
                    self.note_task_started(*task_id, robot_uuid);
                }
            }
            // A start the robot's report lost is noted ahead of the end, as the
            // state report does, so every completed task has its start; the late
            // start finds the task ended and notes nothing.
            RobotTaskEvent::TaskCompleted { task_id, .. } => {
                let was = self.find_task(*task_id).map(Task::state);
                let moved = self
                    .find_task_mut(*task_id)
                    .is_none_or(|task| task.complete().is_ok());
                self.task_robot.remove(task_id);
                self.end_route(robot_uuid, *task_id);
                if moved {
                    self.bind_by_its_word(*task_id, robot_uuid);
                    if was.is_some_and(|state| state != TaskState::InProgress) {
                        self.note_task_started(*task_id, robot_uuid);
                    }
                    self.note_task_completed(*task_id, robot_uuid);
                }
            }
            RobotTaskEvent::TaskFailed { task_id, error, .. } => {
                if self.failure_taken_already(*task_id, robot_uuid) {
                    return;
                }
                self.bind_by_its_word(*task_id, robot_uuid);
                if let Some(task) = self.find_task_mut(*task_id) {
                    let _ = task.fail();
                }
                self.task_robot.remove(task_id);
                self.end_route(robot_uuid, *task_id);
                let envelope = self.envelope();
                self.append(ProbeEvent::TaskFailed {
                    envelope,
                    task_id: task_id.to_string(),
                    robot_id,
                    error: error.clone(),
                });
            }
            // Progress and any future event kind (`RobotTaskEvent` is
            // `#[non_exhaustive]`, see ADR-019) do not move mission state.
            _ => {}
        }
    }

    /// Whether `event` is a robot's failure report on an earlier try of a task
    /// that has gone out again since: that try is over, and a late copy of its
    /// report (MQTT delivers at least once) says nothing of the one now under
    /// way. A report that gives no attempt is taken: a robot that does not number
    /// its tries cannot be told apart.
    pub(super) fn is_stale_failure(&self, event: &RobotTaskEvent) -> bool {
        let RobotTaskEvent::TaskFailed {
            task_id, attempt, ..
        } = event
        else {
            return false;
        };
        let current = self
            .missions
            .iter()
            .flat_map(|m| m.dag().tasks())
            .find(|t| t.id().as_uuid() == *task_id)
            .map(Task::attempt);
        let stale = *attempt != 0 && current.is_some_and(|now| *attempt < now);
        if stale {
            tracing::info!(
                task = %task_id,
                attempt,
                "a failure report of an earlier try is left: the task went out again since"
            );
        }
        stale
    }

    /// Whether `input`'s robot is at work at a port: it stands where its route
    /// ends, the fleet holds its task, routed to a port, it is not charging,
    /// and no fault or alarm stops it. The robot reports itself on its way
    /// through most of the work at the port, so its run state cannot say this.
    /// One still on its way to the port drives as any robot does, and may wait
    /// round a ring of waits with others on their way. A robot charging may
    /// stand for an hour, and one stopped needs a person: neither is one to
    /// wait behind.
    pub(super) fn at_port_work(&self, input: &RobotInput) -> bool {
        let Some(world) = self.world.as_ref() else {
            return false;
        };
        let at_route_end = input
            .place()
            .and_then(|(x, y)| world.node_at(x, y))
            .is_some_and(|at| {
                self.routes
                    .get(&input.robot_id)
                    .is_none_or(|route| route.last().is_some_and(|last| last == at))
            });
        at_route_end
            && input.reported_fault == RobotFaultState::None
            && !input
                .reported_alarms
                .iter()
                .any(ReportedAlarm::refuses_work)
            && !self.charge_assignments.contains_key(&input.robot_id)
            && self
                .route_heads
                .get(&input.robot_id)
                .and_then(|head| self.driving_task(head.task))
                .is_some_and(|(target, _)| {
                    matches!(world.binding_of(&target), TaskBinding::Port { .. })
                })
    }

    /// Notes that `robot` started task `task_uuid`, as a robot's task event
    /// would: for a robot whose progress the fleet reads off its state report.
    pub(super) fn note_task_started(&mut self, task_uuid: Uuid, robot: Uuid) {
        let envelope = self.envelope();
        self.append(ProbeEvent::TaskStarted {
            envelope,
            task_id: task_uuid.to_string(),
            robot_id: robot.to_string(),
        });
    }

    /// Notes that `robot` completed task `task_uuid`, as a robot's task event
    /// would: for a robot whose progress the fleet reads off its state report.
    pub(super) fn note_task_completed(&mut self, task_uuid: Uuid, robot: Uuid) {
        let hands_over = self
            .find_task(task_uuid)
            .is_some_and(|task| crate::payload_hold::HANDOVER_STEPS.contains(&task.task_type()));
        let now = self.wall_ms();
        let reads = self
            .find_task(task_uuid)
            .and_then(|task| self.reads_at(robot, task));
        if hands_over && let Some(task) = self.find_task_mut(task_uuid) {
            // Read with the first word of the end only: a later frame says nothing of it.
            if task.done_at_ms().is_none() {
                task.note_load_agreed(reads == Some(task.task_type() == "pick"));
            }
            task.note_done(now);
        }
        if hands_over {
            self.note_handover_done(task_uuid, robot);
        }
        let envelope = self.envelope();
        self.append(ProbeEvent::TaskCompleted {
            envelope,
            task_id: task_uuid.to_string(),
            robot_id: robot.to_string(),
        });
    }
}

/// Whether [`FleetCore::watch_lost_moves`] sends `task`, a move of the fleet's
/// own, again once `input`'s robot drives it a whole tick with no route the
/// fleet holds: a robot heard in full that drives by releases and says how far
/// it was let on.
pub(super) fn sends_routeless_move_again(input: &RobotInput, task: Uuid) -> bool {
    !input.silent
        && input.capabilities.has(capability::FULL_FIDELITY_STATE)
        && input.reported_executing == Some(task)
        && input.release.is_some()
        && drives_by_release(input)
}

/// Whether `event` says how one of `tasks` ended.
fn ends_one_of(event: &RobotTaskEvent, tasks: &[Uuid]) -> bool {
    matches!(
        event,
        RobotTaskEvent::TaskCompleted { .. } | RobotTaskEvent::TaskFailed { .. }
    ) && tasks.contains(&event.task_id())
}

#[cfg(test)]
mod tests;
