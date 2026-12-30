//! Interrupts: cancelling, withdrawing and stopping missions, the fleet's own
//! moves, course changes and reroutes.

use super::keep_off::{Barred, KeepOff, nodes_of, off_nodes, on_its_way};
use super::withdrawals::cancels_of;
use super::{
    Aside, BTreeMap, BTreeSet, BarredThen, CapabilityId, ChargeCommand, ClosedHop, Closes,
    CourseChange, DriveRound, EndReason, FleetCore, GiveWay, HashMap, HashSet, HeldFrom,
    HeldOutcome, Interrupt, InterruptIntent, MissionId, ON_LINK_HEADING_TOLERANCE_RAD, ParkMove,
    RELEASE_DECEL_MPS2, ROUTE_CHANGED_CODE, RobotInput, RobotTaskEvent, RouteProgress,
    SAME_NODE_CHANGE_AFTER_MS, SWITCHED_OFF_PASSED_CODE, Shut, Task, TaskId, TaskState, Uuid,
    WaitedFor, WaysTried, alarm_params, drives_by_release, robot_outline, stopping_way_by,
};

/// Where a robot lets go of its drive for the fleet to change its course.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LetsGo {
    /// Where it is now.
    Now,
    /// At the end of what it was let drive, short of its route's end.
    AtReleaseEnd,
    /// It was let drive to its route's end already.
    AtRouteEnd,
}

impl FleetCore {
    /// Cancel an active mission (operator request, ADR-015): mark it
    /// `Cancelled` so it is no longer allocated, cancel its in-flight tasks, and
    /// return the `(robot_uuid, task_uuid)` pairs the I/O layer should interrupt
    /// (`CancelTask`) for a hard cancel — robots stop their current task instead
    /// of finishing it.
    ///
    /// A mission sent on from its hold, by a person or as the upstream gave its payload
    /// another destination, is stopped and held again as it was held, not cancelled: its robot may still carry the payload. See
    /// ADR-035.
    ///
    /// The mission of an order ends as the order does when the upstream withdraws it: held
    /// if its robot may carry the payload, and otherwise once its robot has said what
    /// became of it ([`Self::wait_for_robots`]). Cancelling one that waits for that again
    /// changes nothing.
    ///
    /// # Errors
    /// [`FleetDomainError::MissionNotFound`](crate::FleetDomainError) if no
    /// active mission has that id, `InvalidMissionTransition` if it is already
    /// terminal, or `MissionHeld` if it is held.
    pub fn cancel_mission(
        &mut self,
        mission_uuid: Uuid,
    ) -> Result<Vec<(Uuid, Uuid)>, crate::FleetDomainError> {
        let mission_id = MissionId::from_uuid(mission_uuid);
        if (self.redirects.contains_key(&mission_id) || self.winding_up.contains_key(&mission_id))
            && let Some(interrupts) = self.try_hold(
                mission_id,
                EndReason::OperatorCancel,
                HeldOutcome::MissionFailed,
            )
        {
            return Ok(interrupts);
        }
        if self.orders.record_of_mission(mission_id).is_some()
            && !self.held.contains_key(&mission_id)
        {
            let (cause, missions) = (EndReason::OperatorCancel, [mission_id]);
            let stage = self.stage_of(&missions);
            if let Some(held) = self.try_hold(mission_id, cause, HeldOutcome::Cancelled { stage }) {
                return Ok(held);
            }
            return Ok(cancels_of(self.take_away_alone(mission_id, cause)));
        }
        let stage = self.stage_of(&[mission_id]);
        let interrupts = self.stop_mission(mission_id)?;
        // A person cancelled it: when it was the order's last mission, the order
        // ends cancelled, not failed (the upstream still hears it).
        self.release_cancelled_mission(mission_id, stage);
        Ok(interrupts)
    }

    /// End a mission the fleet takes away itself (a solution stop, a world
    /// swap, a withdrawn or expired order, the siblings of a held mission):
    /// cancelled like a person's cancel, the reason noted beforehand by the
    /// caller. A withdrawn or expired order is already terminal and stays as it
    /// ended.
    pub(super) fn withdraw_mission(
        &mut self,
        mission_id: MissionId,
    ) -> Result<Vec<(Uuid, Uuid)>, crate::FleetDomainError> {
        let stage = self.stage_of(&[mission_id]);
        let interrupts = self.stop_mission(mission_id)?;
        self.release_cancelled_mission(mission_id, stage);
        Ok(interrupts)
    }

    /// Mark a mission `Cancelled` and cancel its in-flight tasks, dropping their
    /// robots' bindings and traffic state. Returns the `(robot, task)` pairs to
    /// interrupt, none for an update hold, which its robot was never sent; the
    /// order behind the mission is left to the caller.
    ///
    /// A held mission is refused: it ends only where its hold is settled or
    /// its order withdrawn, which take the hold first. Ended here, the hold
    /// would outlive it, its robot locked and its order out of a person's reach.
    pub(super) fn stop_mission(
        &mut self,
        mission_id: MissionId,
    ) -> Result<Vec<(Uuid, Uuid)>, crate::FleetDomainError> {
        if self.held.contains_key(&mission_id) {
            return Err(crate::FleetDomainError::MissionHeld(mission_id));
        }
        let idx = self
            .missions
            .iter()
            .position(|m| m.id() == mission_id)
            .ok_or(crate::FleetDomainError::MissionNotFound(mission_id))?;
        self.missions[idx].cancel()?;
        self.withdrawn.remove(&mission_id);
        // Noted before its tasks are cancelled, which the place judgement reads.
        self.note_ending(mission_id, EndReason::OperatorCancel);

        let task_uuids: Vec<Uuid> = {
            let mission = &mut self.missions[idx];
            let in_flight: Vec<TaskId> = mission
                .dag()
                .tasks()
                .iter()
                .filter(|t| !t.state().is_terminal())
                .map(Task::id)
                .collect();
            for task_id in &in_flight {
                if let Some(task) = mission.dag_mut().task_mut(*task_id) {
                    let _ = task.cancel();
                }
            }
            in_flight.iter().map(TaskId::as_uuid).collect()
        };

        let mut interrupts = Vec::new();
        for task in task_uuids {
            let Some(robot) = self.task_robot.remove(&task) else {
                if let Some(robot) = self.sent_unanswered(task) {
                    self.end_route(robot, task);
                    interrupts.push((robot, task));
                }
                continue;
            };
            // Drop the cancelled robot's route / pause / grant state so the next
            // tick doesn't run phantom per-hop traffic for a robot with no task
            // (parity with the TaskCompleted / TaskFailed paths).
            self.end_route(robot, task);
            if !self.is_update_hold(task) {
                interrupts.push((robot, task));
            }
        }
        Ok(interrupts)
    }

    /// The robot `task` was sent to that has not said whether it took it, and so may
    /// have it.
    pub(super) fn sent_unanswered(&self, task: Uuid) -> Option<Uuid> {
        let awaited = self.awaited_answers.get(&task);
        awaited.or_else(|| self.unanswered.get(&task)).copied()
    }

    /// Whether the fleet's move `task` may be sent to `robot` now: the robot has
    /// answered for it if it went out before, and reports no other task. A robot
    /// still driving another refuses a second drive, and a move of the fleet's own
    /// it refuses is given up for good.
    ///
    /// A robot yet to answer may be on the way it was sent. Planned again from where
    /// it has come to, the move would be let go anew behind the robots that wait for
    /// it, and they onto the way it drives.
    pub(super) fn may_send_own_move(&self, robot: Uuid, task: Uuid, inputs: &[RobotInput]) -> bool {
        self.sent_unanswered(task).is_none()
            && inputs
                .iter()
                .find(|i| i.robot_id == robot)
                .is_none_or(|i| i.said_on().is_none_or(|running| running == task))
    }

    /// `robot`'s park move or wait move driven as `task`, if it is one.
    pub(super) fn own_move(&self, robot: Uuid, task: Uuid) -> Option<&ParkMove> {
        [&self.park_moves, &self.wait_moves]
            .into_iter()
            .find_map(|moves| moves.get(&robot).filter(|park| park.task == task))
    }

    /// Where `input`'s robot stands for the fleet to change its course off
    /// `task`, a call back from its move or a send round: `Some(true)` to cancel
    /// the task now, `Some(false)` to let it drive on to the end of its release
    /// and stop there, `None` while its release reaches its route's end. One that
    /// does not drive by releases is cancelled now. See ADR-106.
    pub(super) fn where_course_changes(&self, input: &RobotInput, task: Uuid) -> Option<bool> {
        let release = self
            .releases
            .get(&input.robot_id)
            .filter(|release| release.task == task && drives_by_release(input));
        let (Some(release), Some(route), Some(world)) = (
            release,
            self.routes.get(&input.robot_id),
            self.world.as_ref(),
        ) else {
            return Some(true);
        };
        if release.until + 1 >= route.len() {
            return None;
        }
        let at = input.place_now().and_then(|(x, y)| world.node_at(x, y));
        Some(at.is_some_and(|at| at == route[release.until]))
    }

    /// Where `input`'s robot lets go of `drive` for its course to be changed; `None` while
    /// that cannot be told or is not to be: the robot does not say that it is on it, has yet
    /// to answer another cancel of it, or stands where it could not set off again.
    pub(super) fn lets_go(&self, input: &RobotInput, drive: Uuid) -> Option<LetsGo> {
        let says_so = input.heard && !input.silent && input.said_on() == Some(drive);
        if !says_so || self.cancel_out(drive) || !self.may_be_called_back(input) {
            return None;
        }
        Some(match self.where_course_changes(input, drive) {
            Some(true) => LetsGo::Now,
            Some(false) => LetsGo::AtReleaseEnd,
            None => LetsGo::AtRouteEnd,
        })
    }

    /// Whether the fleet may change `input`'s robot's course of its own accord
    /// now: not at the node where it last did once the robot has turned there
    /// for that change, for a second change would turn it twice in a row, and
    /// the error turns gather would take it off its place, until it has reached
    /// another node. A robot that still faces the way it did when its course
    /// was changed has not turned: held short of its next link, it never set
    /// off on the changed course, and changing it again turns it once. One that
    /// has turned and left as it is would stand for good (`would_stand`), held
    /// in a ring of waits or idle in a held robot's way, is changed there again
    /// once it has stood there [`SAME_NODE_CHANGE_AFTER_MS`]. See ADR-106.
    ///
    /// Policy TP-17.
    pub(super) fn may_change_course(&self, input: &RobotInput, would_stand: bool) -> bool {
        let Some(change) = self.changed_at.get(&input.robot_id) else {
            return true;
        };
        let world = self.world.as_ref().zip(input.place());
        let here = world.and_then(|(world, (x, y))| world.node_at(x, y));
        if here.is_some_and(|here| here != change.node) {
            return true;
        }
        let turned = input.theta - change.theta;
        if turned.sin().atan2(turned.cos()).abs() <= ON_LINK_HEADING_TOLERANCE_RAD {
            return true;
        }
        would_stand
            && self.clock.sim_time_ms().saturating_sub(change.since) >= SAME_NODE_CHANGE_AFTER_MS
    }

    /// Settles the course change an ending in `event`, one of `input`'s
    /// robot's reports, answers (see [`Self::settle_course_change`]), and says
    /// whether the report is spent here: an earlier try's report dropped, word of work
    /// taken away, word of work another robot has, or the answer to a cancel the fleet
    /// sent to end work, to go round a door or robots in the way, or to give way.
    pub(super) fn take_answer(&mut self, input: &RobotInput, event: &RobotTaskEvent) -> bool {
        if matches!(
            event,
            RobotTaskEvent::TaskCompleted { .. } | RobotTaskEvent::TaskFailed { .. }
        ) {
            let why = self.settle_course_change(input.robot_id, event.task_id());
            // One that ended its work before the cancel reached it drove the
            // route it had.
            if let Some(why) = why
                && matches!(event, RobotTaskEvent::TaskFailed { error, .. }
                    if error == probe_fleet_interface::CANCELLED)
            {
                self.note_route_changed(input.robot_id, why);
            }
        }
        self.is_stale_failure(event)
            || self.take_withdrawn_event(input.robot_id, event)
            || self.take_late_event(input.robot_id, event)
            || self.is_of_anothers(input.robot_id, event)
            || self.is_cancel_answer(event)
            || self.detour_door(input, event)
            || self.reroute_answer(input, event)
            || self.take_back_answer(input, event)
            || self.give_way_answer(input, event)
            || self.called_off_and_forgot(input, event)
    }

    /// Settles the course change of `robot` that `task`'s cancel made, now
    /// that the robot reports the task's try ended: the change stands, and no
    /// cancel of the task that goes undelivered later undoes it. Returns why the
    /// cancel was to change the robot's route, the first time it is answered.
    pub(super) fn settle_course_change(
        &mut self,
        robot: Uuid,
        task: Uuid,
    ) -> Option<BTreeMap<String, String>> {
        let change = self
            .changed_at
            .get_mut(&robot)
            .filter(|change| change.by == Some(task))?;
        change.by = None;
        change.why.take()
    }

    /// Notes on the timeline that `robot`'s route was changed on its way, `why`
    /// being the values [`ROUTE_CHANGED_CODE`] is worded with.
    pub(super) fn note_route_changed(&mut self, robot: Uuid, why: BTreeMap<String, String>) {
        self.note_event(
            &robot.to_string(),
            ROUTE_CHANGED_CODE,
            "Caution",
            "the robot was sent on by another route".to_owned(),
            why,
        );
    }

    /// [`Self::note_course_change`] by the cancel of `task`, which changes the
    /// robot's route because of `why` (see [`ROUTE_CHANGED_CODE`]).
    pub(super) fn change_route(
        &mut self,
        input: &RobotInput,
        task: Uuid,
        why: BTreeMap<String, String>,
    ) {
        self.note_course_change(input, Some(task));
        if let Some(holders) = why.get("holders") {
            self.keep_way_made(input, task, holders);
        }
        if let Some(change) = self.changed_at.get_mut(&input.robot_id) {
            change.why = Some(why);
        }
    }

    /// The robots of `robots` as people read them, by the serial of each that
    /// has one.
    pub(super) fn names_of(robots: &[Uuid], inputs: &[RobotInput]) -> String {
        let name = |robot: &Uuid| {
            inputs
                .iter()
                .find(|i| i.robot_id == *robot)
                .and_then(|i| i.serial_number.clone())
                .unwrap_or_else(|| robot.to_string())
        };
        robots.iter().map(name).collect::<Vec<_>>().join(", ")
    }

    /// Records that the fleet changes `input`'s robot's course now, at the
    /// node it stands at, or the nearest one if it stands at none, by
    /// cancelling task `by` if a cancel does it. A second change at the node of
    /// the last one is logged with how long the robot stood there first: each
    /// is a robot that would have stood for good, and their count is what
    /// holding changes back at a node costs.
    pub(super) fn note_course_change(&mut self, input: &RobotInput, by: Option<Uuid>) {
        let world = self.world.as_ref().zip(input.place());
        let Some(node) = world.and_then(|(world, (x, y))| {
            world
                .node_at(x, y)
                .or_else(|| world.nearest_node_id(x, y))
                .map(str::to_owned)
        }) else {
            return;
        };
        let now = self.clock.sim_time_ms();
        if let Some(last) = self.changed_at.get(&input.robot_id)
            && last.node == node
        {
            tracing::info!(
                robot = %input.robot_id,
                %node,
                stood_ms = now.saturating_sub(last.since),
                "the robot's course is changed again at the node where it was last changed"
            );
        }
        self.changed_at.insert(
            input.robot_id,
            CourseChange {
                node,
                since: now,
                theta: input.theta,
                by,
                why: None,
            },
        );
    }

    /// Forgets, for each robot that has reached a node other than the one
    /// where the fleet last changed its course, that change: it may be changed
    /// again (see [`Self::may_change_course`]).
    pub(super) fn forget_course_changes(&mut self, inputs: &[RobotInput]) {
        let Some(world) = self.world.as_ref() else {
            return;
        };
        self.changed_at.retain(|robot, change| {
            inputs
                .iter()
                .find(|i| i.robot_id == *robot)
                .is_some_and(|input| {
                    let here = input.place().and_then(|(x, y)| world.node_at(x, y));
                    here.is_none_or(|here| here == change.node)
                })
        });
    }

    /// Whether the fleet holds a move of its own for `robot` other than a charge
    /// cycle: to a park node before a swap, to a wait node or back onto the
    /// network, taken or not yet.
    pub(super) fn holds_own_move(&self, robot: Uuid) -> bool {
        self.own_move_of(robot).is_some()
    }

    /// Which move of its own the fleet holds for `robot`, as the console names
    /// why it is given no other work: `park`, `wait` or `rejoin`. The same
    /// reading as [`Self::holds_own_move`], so what the screen shows is what
    /// keeps work from the robot.
    #[must_use]
    pub fn own_move_of(&self, robot: Uuid) -> Option<&'static str> {
        if self.park_moves.contains_key(&robot) {
            Some("park")
        } else if self.wait_moves.contains_key(&robot) {
            Some("wait")
        } else if self.rejoin_moves.contains_key(&robot) {
            Some("rejoin")
        } else {
            None
        }
    }

    /// Re-arms the traffic edge of a Pause or Resume the robot did not take, so
    /// the next tick's same verdict sends it again.
    ///
    /// Both go out once, on the edge where the verdict changes. A lost Pause would
    /// leave the robot driving into a zone the fleet believes it is holding it out
    /// of; a lost Resume would leave it held after the zone was granted, with no
    /// edge left to send another. A Resume lost after the robot's route ended is
    /// a release and goes out again as one. A cancel that sends a task round
    /// robots in its way, or makes its robot give way, is dropped, so the next tick judges the robot again and
    /// sends another while it still waits for them. A cancel that never reached
    /// the robot changed nothing of its course, so it is no change the fleet
    /// made there (see [`Self::may_change_course`]); the change another
    /// cancel made, or a move the fleet sent, stands. Other interrupts are not
    /// traffic's: an ended task the robot keeps reporting is cancelled again by
    /// the reconnect check.
    pub fn interrupt_undelivered(&mut self, robot_id: Uuid, interrupt: &Interrupt) {
        match interrupt {
            Interrupt::CancelTask { task_id } => {
                if self.yield_cancels.contains_key(task_id) {
                    *self.yields_undelivered.entry(robot_id).or_default() += 1;
                }
                self.forget_cancels(*task_id);
                // Only the cancel that made the change undoes it: once the
                // task's try ended, the change stood (see
                // `settle_course_change`), and a cancel of the task that goes
                // out after, a stop of the ended task or of a later try, is
                // another.
                let made = |change: &CourseChange| change.by == Some(*task_id);
                if self.changed_at.get(&robot_id).is_some_and(made)
                    && let Some(change) = self.changed_at.remove(&robot_id)
                    && change.why.is_some_and(|why| why.contains_key("holders"))
                {
                    self.was_not_sent_off(robot_id);
                }
            }
            Interrupt::Pause => {
                self.paused.remove(&robot_id);
            }
            Interrupt::Resume if self.routes.contains_key(&robot_id) => {
                self.paused.insert(robot_id);
            }
            Interrupt::Resume => {
                self.released.insert(robot_id);
            }
            _ => {}
        }
    }

    /// Lets go the fleet's own moves nothing will ever be heard of: of a robot people took
    /// off the roster, of one that did not come back after a restart, and those a stop
    /// finds not sent yet.
    pub(super) fn settle_own_moves_unheard(&mut self, inputs: &[RobotInput]) {
        self.let_go_moves_of_robots_gone(inputs);
        self.free_work_of_robots_gone(inputs);
        self.settle_restored_own_moves(inputs);
        self.let_held_moves_go_on_stop();
    }

    /// Lets go the fleet's own moves a restart read back (a charge cycle, a
    /// move before a swap, to a wait node or back onto the network, and the
    /// work held while it gives way or is called back) of each robot not
    /// heard since, once the claim window after the hand-over has passed,
    /// with the cancels out on them and the charger. A robot that never comes
    /// back, as one of an earlier run the fleet no longer has, would otherwise
    /// hold them for good, and with them every stop and world swap (see
    /// [`Self::swap_blockers`]). A robot heard within the window is judged as
    /// any other. Its orders are not touched here: the restored work of a
    /// robot that never reclaims it ends as unclaimed and is reported (see
    /// [`Self::settle_unclaimed_work`]). See ADR-051.
    fn settle_restored_own_moves(&mut self, inputs: &[RobotInput]) {
        if self.own_moves_restored.is_empty() {
            return;
        }
        let now = self.clock.sim_time_ms();
        let window = self.claim_window_ms;
        let mut gone = Vec::new();
        self.own_moves_restored.retain(|robot, since| {
            if inputs.iter().any(|i| i.robot_id == *robot && i.heard) {
                return false;
            }
            if since.is_none_or(|since| now.saturating_sub(since) < window) {
                return true;
            }
            gone.push(*robot);
            false
        });
        gone.sort_unstable();
        for robot in gone {
            tracing::warn!(%robot, "a robot not heard since the restart did not come back within the claim window: the fleet's own moves for it are let go");
            self.let_own_moves_go(robot);
        }
    }

    /// Lets go the fleet's own moves of each robot people took off the roster that is not
    /// heard any more (see [`Self::is_gone`]): it will never say that one ended, and a stop,
    /// a world swap and the next robot for its charger would wait for that for good.
    fn let_go_moves_of_robots_gone(&mut self, inputs: &[RobotInput]) {
        let input_of = |robot: Uuid| inputs.iter().find(|i| i.robot_id == robot);
        let mut gone: Vec<Uuid> = self
            .taken_off
            .keys()
            .copied()
            .filter(|&r| self.holds_own_move(r) || self.charge_assignments.contains_key(&r))
            .filter(|&robot| self.is_gone(robot, input_of(robot)))
            .collect();
        gone.sort_unstable();
        for robot in gone {
            tracing::warn!(%robot, "a robot taken off the roster is not heard any more: the fleet's own moves for it are let go");
            self.let_own_moves_go(robot);
        }
    }

    /// Offers anew the work kept for a robot ([`Self::kept_for_robot`]) that people took off
    /// the roster and that is not heard any more ([`Self::is_gone`]), nothing of it done and
    /// nothing out: it would wait for that robot for good. Work an order names a robot for
    /// waits for that one, on the roster or not.
    fn free_work_of_robots_gone(&mut self, inputs: &[RobotInput]) {
        let input_of = |robot: Uuid| inputs.iter().find(|i| i.robot_id == robot);
        let gone: Vec<(MissionId, Uuid)> = self
            .kept_waiting()
            .filter(|(_, robot)| self.is_gone(*robot, input_of(*robot)))
            .collect();
        for (mission, robot) in gone {
            tracing::warn!(%mission, %robot, "a robot taken off the roster is not heard any more: work kept for it is offered again");
            self.mission_robot.remove(&mission);
            self.kept_for_robot.remove(&mission);
        }
    }

    /// The missions kept for a robot that wait for it with nothing done and nothing out, but
    /// for those an order names it for.
    pub(super) fn kept_waiting(&self) -> impl Iterator<Item = (MissionId, Uuid)> {
        let out = |task: &Task| {
            let task = task.id().as_uuid();
            self.unanswered.contains_key(&task) || self.awaited_answers.contains_key(&task)
        };
        let kept = self.kept_for_robot.iter();
        kept.filter_map(move |id| {
            let id = *id;
            let mission = self.missions.of_id(id)?;
            let robot = self.mission_robot.get(&id)?;
            let waits = !mission.state().is_terminal()
                && !Self::under_way(mission)
                && !self.held.contains_key(&id)
                && !self.withdrawn.contains_key(&id)
                && !self.named_missions.contains(&id)
                && !mission.dag().tasks().iter().any(out);
            waits.then_some((id, *robot))
        })
    }

    /// Lets go the fleet's own moves of each robot that says it is running work
    /// the fleet has out with it: a robot drives one thing at a time. The two
    /// are held together only where one was taken back apart from the other, as
    /// a ledger reached late restores into a running fleet. Held on, the move
    /// would go out again over the route of the work, the robot, busy, would
    /// refuse it for good, and the work would be let drive no further. A silent
    /// robot's last word says nothing of what it runs now.
    pub(super) fn let_go_moves_of_robots_at_work(&mut self, inputs: &[RobotInput]) {
        let at_work: Vec<(Uuid, Uuid)> = inputs
            .iter()
            .filter(|input| !input.silent)
            .filter_map(|input| {
                let robot = input.robot_id;
                let task = input.reported_executing?;
                (self.task_robot.get(&task) == Some(&robot)
                    && (self.holds_own_move(robot) || self.charge_assignments.contains_key(&robot)))
                .then_some((robot, task))
            })
            .collect();
        for (robot, task) in at_work {
            tracing::warn!(%robot, %task, "the robot runs work of the fleet's with a move of the fleet's own held for it: the move is let go");
            self.let_own_moves_go(robot);
        }
    }

    /// Lets go every own move of `robot` and what hangs on them: the charger its
    /// charge cycle holds, the cancels out on their tasks and the route held or
    /// kept for them.
    pub(super) fn let_own_moves_go(&mut self, robot: Uuid) {
        let mut tasks: Vec<Uuid> = [&self.park_moves, &self.wait_moves, &self.rejoin_moves]
            .iter()
            .filter_map(|moves| moves.get(&robot).map(|m| m.task))
            .collect();
        if let Some(cycle) = self.charge_assignments.remove(&robot) {
            let _ = self.command_charger(&cycle.charger, ChargeCommand::Idle);
            tasks.extend([cycle.nav_task, cycle.charge_task]);
        }
        self.park_moves.remove(&robot);
        self.wait_moves.remove(&robot);
        self.rejoin_moves.remove(&robot);
        self.giving_way.remove(&robot);
        self.calling_back.remove(&robot);
        self.restored_own_routes.remove(&robot);
        for task in &tasks {
            self.end_route(robot, *task);
            self.forget_reroute_cancel(*task);
            self.yield_cancels.remove(task);
            self.take_backs.remove(task);
            self.switched_off_cancels.remove(task);
            self.restored_cancels.remove(task);
        }
        self.note_ended_tasks(tasks);
    }

    /// Holds work whose dispatch to `robot_id` had no answer for that robot,
    /// with the route taken for it, until the robot is heard (see
    /// [`Self::settle_unanswered`]). No answer is no word either way: the
    /// dispatch may have reached the robot with only its answer lost, and work
    /// given to another would then run twice. Work called off since is held all the
    /// same, for the way its robot may drive, whether it is still in memory or not.
    ///
    /// A move of the fleet's own is held the same way, and sent again by what made it
    /// once its robot is heard without it.
    ///
    /// Work the robot's report has under way already was taken, as
    /// [`Self::settle_unanswered`] judges it: its route is the one the robot drives,
    /// and let go, it would keep no other robot off that way.
    pub fn dispatch_unanswered(&mut self, task_uuid: Uuid, robot_id: Uuid) {
        if self.reported_at_work(task_uuid, robot_id) {
            self.confirm_dispatch(task_uuid, robot_id);
            return;
        }
        let may_have_it = match self.find_task(task_uuid) {
            Some(task) => matches!(task.state(), TaskState::Pending | TaskState::Cancelled),
            None => {
                self.own_move_awaits_acceptance(robot_id, task_uuid)
                    || !self.is_own_task(robot_id, task_uuid)
            }
        };
        if !may_have_it {
            self.dispatch_not_taken(task_uuid, robot_id);
            return;
        }
        tracing::warn!(task = %task_uuid, robot = %robot_id, "no answer to a dispatch: held for the robot until it is heard");
        self.unanswered.insert(task_uuid, robot_id);
        self.unanswered_doubted.remove(&task_uuid);
        self.unanswered_marks.remove(&task_uuid);
    }

    /// Settles each dispatch [held](Self::dispatch_unanswered) for want of an
    /// answer once its robot is heard: a robot that says it runs the work took
    /// it; one that does not, did not, and the work is offered again. A robot
    /// no longer listed, or not heard and taken off the roster, was taken off the
    /// site: its work is offered again. It may have begun it all the same, so an order called
    /// off meanwhile does not end as one that never started.
    ///
    /// Being off the work counts only once the robot has been heard steadily
    /// since the doubt the missing answer put on its link: seen in doubt
    /// (silent or settling) since the hold and heard steadily after, or with
    /// its link's marks saying it has been, which holds however seldom the
    /// tick reads it. A report taken in before the doubt reads steady: over a
    /// link quiet for less than the offline threshold it says nothing of a
    /// dispatch still on its way, and the work given to another would run
    /// twice. Nor does it count while the robot may be on the work and not say so
    /// ([`Self::may_work_unsaid`]). Being on the work counts whenever the robot is heard,
    /// and so does its word of how the work ended: it took it, and the tick goes on to
    /// read that end like any other.
    ///
    /// Work a restart read back waits for its robot to connect and report again, however
    /// long that takes: as with no restart, only the robot can say it does not have it.
    pub(super) fn settle_unanswered(&mut self, inputs: &[RobotInput]) {
        let mut heard = Vec::new();
        for (task, robot) in &self.unanswered {
            let input = inputs.iter().find(|i| i.robot_id == *robot);
            if self.is_gone(*robot, input) {
                heard.push((*task, *robot, None));
                continue;
            }
            let ended = |event: &RobotTaskEvent| {
                matches!(
                    event,
                    RobotTaskEvent::TaskCompleted { .. } | RobotTaskEvent::TaskFailed { .. }
                ) && event.task_id() == *task
                    && !self.is_stale_failure(event)
            };
            if input.is_some_and(|i| i.task_events.iter().any(ended)) {
                heard.push((*task, *robot, Some(true)));
                continue;
            }
            // What stands for a robot until its first report says nothing.
            if self.unheard_since_restart.contains_key(robot) {
                continue;
            }
            let Some(input) = input else {
                heard.push((*task, *robot, None));
                continue;
            };
            if input.link.doubted > 0 {
                self.unanswered_marks
                    .entry(*task)
                    .or_insert(input.link.doubted);
            }
            let steady_since = self
                .unanswered_marks
                .get(task)
                .is_some_and(|doubt| input.link.steady >= *doubt);
            let runs =
                input.reported_executing == Some(*task) || input.reported_task == Some(*task);
            if !input.silent && runs {
                heard.push((*task, *robot, Some(true)));
            } else if input.silent || input.settling {
                self.unanswered_doubted.insert(*task);
            } else if (self.unanswered_doubted.contains(task) || steady_since)
                && !self.may_work_unsaid(input)
            {
                heard.push((*task, *robot, Some(false)));
            }
        }
        for (task, robot, runs) in heard {
            self.unanswered.remove(&task);
            self.unanswered_doubted.remove(&task);
            self.unanswered_marks.remove(&task);
            match runs {
                Some(true) => self.confirm_dispatch(task, robot),
                Some(false) => {
                    self.let_go_withdrawn(robot, task);
                    self.dispatch_not_taken(task, robot);
                }
                None => {
                    self.never_hear_of_withdrawn(robot, task);
                    self.let_dispatch_go(task, robot);
                }
            }
        }
    }

    /// What the robot that takes `task` must be able to do, for the whole of its
    /// mission, while the mission has done none of its work and no order named
    /// its robot; `None` otherwise, or for a task of no mission.
    pub(super) fn unstarted_needs(&self, task: Uuid) -> Option<Vec<CapabilityId>> {
        let id = self.mission_of_task(task)?;
        if self.named_missions.contains(&id) {
            return None;
        }
        let mission = self.missions.iter().find(|m| m.id() == id)?;
        let tasks = mission.dag().tasks();
        if tasks.iter().any(|t| t.state() == TaskState::Completed) {
            return None;
        }
        let mut needs = self.needs_of(mission);
        needs.extend(self.not_kept_off(id));
        Some(needs)
    }

    /// Puts `task` back to go out again, as `robot` answered that it let this try go. Its
    /// answer is its claim to work a restart brought back: the mission stays bound to it
    /// and waits for it, however long something else keeps it standing.
    pub(super) fn goes_again(&mut self, robot: Uuid, task: Uuid) {
        let mission = self.mission_of_task(task);
        let bound = mission.and_then(|mission| self.mission_robot.get(&mission));
        if bound.is_some_and(|bound| *bound != robot) {
            return;
        }
        if let Some(task) = self.find_task_mut(task) {
            task.go_again();
        }
        self.task_robot.remove(&task);
        let Some(mission) = mission else {
            return;
        };
        self.mission_robot.insert(mission, robot);
        if let Some(unclaimed) = &mut self.unclaimed {
            unclaimed.missions.remove(&mission);
        }
    }

    /// Whether `error` ended the try of `task` out now by the fleet's own doing, of which
    /// this run has no note (see [`Self::called_off_and_forgot`]), or for a person who took
    /// the robot over.
    pub(super) fn is_wanted_back(&self, task: Uuid, error: &str) -> bool {
        let attempt = self.find_task(task).map_or(0, Task::attempt);
        error == probe_fleet_interface::ROUTE_UNKNOWN
            || error == probe_fleet_interface::TAKEN_OVER
            || error == probe_fleet_interface::CANCELLED
                && self.read_back.get(&task) == Some(&attempt)
    }

    /// Takes `event`, the end of a task the fleet's side called off with no note of why,
    /// and says whether it was one: the run that did went down before the ledger had it, or
    /// this one could not tell the robot the rest of its route. The work is still wanted,
    /// as the task of an order that ended is over before its robot answers, so it goes out
    /// again. Asked last, after each cancel this run knows of. Work this run sent is not
    /// it: a robot that cancels that of its own accord failed it.
    ///
    /// So does work whose robot a person took over: it stays that robot's, whatever the
    /// person does with the robot meanwhile, and goes out from where it stands once it takes
    /// work again. See ADR-018.
    fn called_off_and_forgot(&mut self, input: &RobotInput, event: &RobotTaskEvent) -> bool {
        let RobotTaskEvent::TaskFailed { task_id, error, .. } = event else {
            return false;
        };
        if !self.is_wanted_back(*task_id, error)
            || !self
                .find_task(*task_id)
                .is_some_and(|t| t.state().can_transition_to(TaskState::Failed))
        {
            return false;
        }
        tracing::info!(robot = %input.robot_id, task = %task_id, error, "the task was let go with nothing of it done, and is still wanted: it goes out again");
        self.forget_cancels(*task_id);
        self.goes_again(input.robot_id, *task_id);
        if error == probe_fleet_interface::TAKEN_OVER {
            self.keep_for_its_robot(*task_id);
        }
        self.end_route(input.robot_id, *task_id);
        true
    }

    /// Notes that the work of `task` stays its robot's though that lets it go (see
    /// [`Self::kept_for_robot`]).
    fn keep_for_its_robot(&mut self, task: Uuid) {
        self.kept_for_robot.extend(self.mission_of_task(task));
    }

    /// Takes `event`, a robot's answer to the cancel that takes its drive back
    /// (see [`Self::take_back_behind_idle`]), and says whether it did: the task
    /// goes out again, its mission bound to no robot. The robot stopped short of
    /// the idle robots, so nothing of the work is done.
    fn take_back_answer(&mut self, input: &RobotInput, event: &RobotTaskEvent) -> bool {
        let RobotTaskEvent::TaskFailed { task_id, error, .. } = event else {
            return false;
        };
        if error != probe_fleet_interface::CANCELLED
            || !self.take_backs.contains_key(task_id)
            || !self
                .find_task(*task_id)
                .is_some_and(|t| t.state().can_transition_to(TaskState::Failed))
        {
            return false;
        }
        tracing::info!(robot = %input.robot_id, task = %task_id, "the robot let its drive go to be offered again");
        self.take_backs.remove(task_id);
        self.forget_cancels(*task_id);
        self.goes_again(input.robot_id, *task_id);
        if let Some(mission) = self.mission_of_task(*task_id) {
            self.mission_robot.remove(&mission);
        }
        self.end_route(input.robot_id, *task_id);
        true
    }

    /// Takes `robot`'s answer to a cancel that let its park or wait move go to
    /// be sent round robots in its way (see [`Self::reroute_blocked`]), or its
    /// wait move go to give way to them (see [`Self::give_way`]), and says
    /// whether it was one. Sent round, the move goes out again to the same
    /// node; giving way, to the node it gives way at, a wait node or a plain
    /// one. Either way it goes under a new task id, its route kept off them: a
    /// late copy of the cancel (MQTT delivers at least once) then answers a
    /// task that ended, not the move under way again.
    pub(super) fn own_move_let_go(
        &mut self,
        robot: Uuid,
        event: &RobotTaskEvent,
        park: bool,
    ) -> bool {
        let RobotTaskEvent::TaskFailed { task_id, error, .. } = event else {
            return false;
        };
        if error != probe_fleet_interface::CANCELLED {
            return false;
        }
        let (node, off) = if let Some(off) = self.answered_reroute(robot, *task_id) {
            tracing::info!(%robot, task = %task_id, "the robot let its move go to be sent round robots standing in its way");
            (None, off)
        } else if !park && let Some(GiveWay { node, off }) = self.yield_cancels.remove(task_id) {
            tracing::info!(%robot, task = %task_id, %node, "the robot let its move go to give way");
            (Some(node), off)
        } else {
            return false;
        };
        let task = Uuid::new_v4();
        let sent_round = node.is_none();
        let moves = if park {
            &mut self.park_moves
        } else {
            &mut self.wait_moves
        };
        if let Some(again) = moves.get_mut(&robot) {
            again.task = task;
            again.accepted = false;
            if let Some(node) = node {
                again.node = node;
                again.keeps_off_ends = false;
                again.aside = true;
            }
        }
        if sent_round {
            self.goes_out_again_as(robot, (*task_id, task), Some(off));
        } else {
            self.reroutes.insert(task, off);
        }
        self.note_ended_tasks([*task_id]);
        self.clear_route(robot);
        true
    }

    /// What `task` is to keep off, now that `robot` has let it go to be sent round (see
    /// [`Self::reroute_blocked`]), noting the ways it has tried with the one it takes now.
    /// `None` where no cancel to send it round is out.
    pub(super) fn answered_reroute(&mut self, robot: Uuid, task: Uuid) -> Option<KeepOff> {
        let off = self.reroute_cancels.remove(&task)?;
        if let Some(tried) = self.ways_to_try.remove(&task) {
            self.ways_tried.insert(robot, tried);
        }
        Some(off)
    }

    /// Forgets the cancel out to send `task` round, and the way its robot was to take by it.
    pub(super) fn forget_reroute_cancel(&mut self, task: Uuid) {
        self.reroute_cancels.remove(&task);
        self.ways_to_try.remove(&task);
    }

    /// Has `robot`'s move, let go or lost as the task `was`, go out again as the task `now`
    /// kept off `off`, and off what it was sent round before where that is `None`. What the
    /// robot met on the ways it has tried goes with it: the move is the same one, and with
    /// that forgotten it would be sent from one shut way to the next and back without end. A
    /// cancel still out to send `was` round is for a task there is no more.
    pub(super) fn goes_out_again_as(
        &mut self,
        robot: Uuid,
        (was, now): (Uuid, Uuid),
        off: Option<KeepOff>,
    ) {
        self.forget_reroute_cancel(was);
        let before = self.reroutes.remove(&was);
        if let Some(off) = off.or(before) {
            self.reroutes.insert(now, off);
        }
        let tried = self.ways_tried.get_mut(&robot);
        if let Some(tried) = tried.filter(|tried| tried.task == was) {
            tried.task = now;
        }
    }

    /// Takes `event`, a robot's answer to the cancel that sends its task round
    /// robots standing in its way (see [`Self::reroute_blocked`]), and says
    /// whether it did: the task goes out again, its next route kept off their
    /// nodes. The robot stopped short of them, so nothing of the task's work
    /// is done. See ADR-103.
    fn reroute_answer(&mut self, input: &RobotInput, event: &RobotTaskEvent) -> bool {
        let RobotTaskEvent::TaskFailed { task_id, error, .. } = event else {
            return false;
        };
        if error != probe_fleet_interface::CANCELLED
            || !self.reroute_cancels.contains_key(task_id)
            || !self
                .find_task(*task_id)
                .is_some_and(|t| t.state().can_transition_to(TaskState::Failed))
        {
            return false;
        }
        tracing::info!(robot = %input.robot_id, task = %task_id, "the robot let its task go to be sent round robots standing in its way");
        if let Some(off) = self.answered_reroute(input.robot_id, *task_id) {
            self.reroutes.insert(*task_id, off);
        }
        self.forget_cancels(*task_id);
        self.goes_again(input.robot_id, *task_id);
        self.end_route(input.robot_id, *task_id);
        true
    }

    /// Sends round each robot held short of other robots' node or lane that
    /// stand there with no way on, or wait for it in turn round a ring, and are
    /// not being moved aside (see [`Self::standing_in_the_way`]), once it has
    /// waited there [`SitePolicy::reroute_after_ms`], where it can reach its
    /// task's place keeping off their nodes, and off those its earlier tries
    /// were sent round that a robot still stands on or closes from where it stands (see
    /// [`Self::closed_yet`]): its task is cancelled, to go out
    /// again on such a route once its robot lets it go, and the cancel goes
    /// out again should it not reach the robot (see
    /// [`Self::interrupt_undelivered`]). Those robots have
    /// nothing to move them, so waiting would only hold it for good. Of the
    /// robots in one ring, one is sent round at a time: the others then wait
    /// behind a robot that drives on. One held by a robot that
    /// drives on waits, as behind a robot ahead; one with no way round is noted
    /// for [`Self::give_way`], and waits under the stall alarm, which names what
    /// holds it, when no robot of its ring can give way. A move of the fleet's own, to a
    /// wait node or a park node, is sent round the same way: it carries no
    /// work, so no new work would come to end it, and two robots on their way
    /// to wait nodes would wait for each other until some order called one
    /// away. A charge trip is sent round the same way: the robot keeps its
    /// charger and drives to it again on a route kept off them, and letting
    /// the trip go is no failed charge (see [`Self::charge_trip_sent_round`]).
    /// A robot that waits for zones alone is sent round them only where one in
    /// them has stopped where it cannot drive on (see
    /// [`Self::stopped_in_its_zones`]). A robot that has stopped itself is sent
    /// nowhere. A robot is not sent round again at the node where the fleet last
    /// changed its course until it has stood there
    /// [`SAME_NODE_CHANGE_AFTER_MS`] (see [`Self::may_change_course`]), and one
    /// still driving to the end of its release is sent round once it stands
    /// there, never on a link (see [`Self::where_course_changes`]). Nor is one sent round
    /// whose drive would only go out again the way it came (see
    /// [`Self::would_go_out_as_before`]). Runs after
    /// the idle robots in the way were moved aside. See ADR-103 and ADR-106.
    ///
    /// Policy TP-06.
    pub(super) fn reroute_blocked(&mut self, inputs: &[RobotInput]) -> Vec<InterruptIntent> {
        self.no_way_round.clear();
        let now = self.clock.sim_time_ms();
        let waited_for = self.waited_for();
        self.node_wait_since
            .retain(|robot, (what, _)| waited_for.get(robot) == Some(what));
        for (robot, what) in waited_for {
            self.node_wait_since.entry(robot).or_insert((what, now));
        }
        let mut held: Vec<Uuid> = self
            .node_waits
            .keys()
            .chain(self.traffic_waits.keys())
            .filter(|robot| !self.has_stopped(**robot))
            .copied()
            .collect();
        held.sort_unstable();
        held.dedup();
        let mut shut = Shut {
            stood_on: self.nodes_stood_on(inputs),
            stopped: self.kept_by_all_stopped(inputs),
            off_stopped: Vec::new(),
            idle: None,
            closers: None,
        };
        self.ways_tried
            .retain(|robot, _| inputs.iter().any(|input| input.robot_id == *robot));
        let mut cancels = Vec::new();
        for robot in held {
            let Some(mut off) = self.standing_in_the_way(robot, inputs) else {
                continue;
            };
            if self.one_ahead_is_sent_round(robot, &cancels) {
                continue;
            }
            let waited = self
                .node_wait_since
                .get(&robot)
                .map_or(0, |(_, since)| now.saturating_sub(*since));
            let Some(task) = self.route_heads.get(&robot).map(|head| head.task) else {
                continue;
            };
            let Some(input) = inputs.iter().find(|input| input.robot_id == robot) else {
                continue;
            };
            if !self.may_change_course(input, true)
                || self.where_course_changes(input, task) != Some(true)
            {
                continue;
            }
            if waited < self.site.reroute_after_ms || self.cancel_out(task) {
                continue;
            }
            let sent = self.reroutes.get(&task).cloned().unwrap_or_default();
            off = self.links_for_ends(robot, off, &mut shut, inputs);
            // It is no way round to keep off the node it sets off from.
            if let Some(here) = self.node_stood_at(input) {
                off.remove(&Barred::Node(here));
            }
            // Sent round these already and held by them again: going
            // round frees nothing, so the ring is one for giving way.
            if off.is_subset(&sent) {
                self.no_way_round.insert(robot);
                continue;
            }
            let Some(target) = self.drive_target(robot, task) else {
                continue;
            };
            if self.waits_for_its_end(robot, (&target, waited), &shut, inputs) {
                self.no_way_round.insert(robot);
                continue;
            }
            // Kept off what its route ahead never meets, the robot would be
            // planned the same way again: no way round.
            if !on_its_way(&self.route_ahead(input), &off) {
                self.no_way_round.insert(robot);
                continue;
            }
            let drive = (task, target.as_str());
            let Some((keep_off, tried)) = self.way_round(input, drive, &off, &mut shut, inputs)
            else {
                self.no_way_round.insert(robot);
                continue;
            };
            tracing::warn!(%robot, %task, off = ?keep_off, "robots stand in a robot's way with no way on: its task is sent round them");
            let holders = self.holders_of_wait(robot);
            self.ways_to_try.insert(task, tried);
            self.reroute_cancels.insert(task, keep_off);
            let stopped = holders.iter().any(|holder| self.has_stopped(*holder));
            let variant = if stopped { "stopped" } else { "robots" };
            let mut why = alarm_params([
                ("variant", variant.to_owned()),
                ("holders", Self::names_of(&holders, inputs)),
            ]);
            self.add_wait_values(robot, &mut why);
            self.change_route(input, task, why);
            cancels.push(InterruptIntent {
                robot_id: robot,
                interrupt: Interrupt::CancelTask { task_id: task },
            });
        }
        self.note_zone_waits_in_rings(inputs, &cancels);
        self.find_stuck_behind_stopped(inputs);
        cancels
    }

    /// Whether a robot that `robot` waits for, or one of its ring, is already being sent
    /// round, this tick or with the cancel still unanswered: it frees the way once it goes, and
    /// sending `robot` too would only stir the ring. One that has stopped does not go,
    /// whatever was asked of it.
    fn one_ahead_is_sent_round(&self, robot: Uuid, cancels: &[InterruptIntent]) -> bool {
        let ring = self.traffic_rings.get(&robot).into_iter().flatten();
        self.holders_of_wait(robot)
            .iter()
            .chain(ring.filter(|member| **member != robot))
            .any(|other| !self.has_stopped(*other) && self.being_sent_round(*other, cancels))
    }

    /// What to keep `drive` of `input`'s robot off (its task, and where that leads), so
    /// as to go round the robots that bar `off`, and what the robot has met on its way
    /// since; `None` where there is no way round.
    ///
    /// Of what earlier tries kept off, only the nodes a robot still stands on, and what one
    /// still closes from where it stands (see [`Self::closed_yet`]), count: a way one closed opens
    /// again once that robot has gone. Forgotten while it is closed, the way would be taken
    /// again from the next one closed, and that one from it, without end.
    ///
    /// Where every way is closed and the one the robot is on is so for good, it goes back to
    /// one closed for now, once: the robot there may wait for this one, and gives way only to
    /// it, or be moved aside only for it.
    pub(super) fn way_round(
        &mut self,
        input: &RobotInput,
        drive: (Uuid, &str),
        off: &KeepOff,
        shut: &mut Shut,
        inputs: &[RobotInput],
    ) -> Option<(KeepOff, WaysTried)> {
        let robot = input.robot_id;
        let sent = self.reroutes.get(&drive.0).cloned().unwrap_or_default();
        let of_this_task = |tried: &&WaysTried| tried.task == drive.0 && !sent.is_empty();
        let tried = self.ways_tried.get(&robot).filter(of_this_task);
        let mut tried = tried.cloned().unwrap_or(WaysTried {
            task: drive.0,
            ..WaysTried::default()
        });
        let idle = shut.idle.take();
        let idle = idle.unwrap_or_else(|| self.idle_with_nowhere(inputs));
        // A way round a robot that leads up to one that has stopped is none.
        let outline = robot_outline(input);
        if !shut.off_stopped.iter().any(|(size, _)| *size == outline) {
            let read = self.off_with_beside(&shut.stopped, robot, inputs);
            shut.off_stopped.push((outline, read));
        }
        let known = shut.off_stopped.iter().find(|(size, _)| *size == outline);
        let mut keep_off = known.map_or_else(|| off.clone(), |(_, stopped)| off | stopped);
        // It is no way round to keep off the node it sets off from.
        let here = self.node_stood_at(input);
        keep_off.retain(|barred| here.is_none() || barred.node() != here.as_ref());
        let mut closed = BTreeMap::new();
        if !sent.is_empty() {
            let closers = match &mut shut.closers {
                Some(closers) => closers,
                none => none.insert(self.closers(inputs, &idle)),
            };
            let going = DriveRound {
                task: drive.0,
                target: drive.1,
                off: &keep_off,
            };
            closed = self.closed_yet(input, going, &sent, &tried, inputs, closers);
        }
        for node in nodes_of(&sent).filter(|node| here.as_ref() != Some(*node)) {
            if shut.stood_on.contains(node) {
                let by_one_that_drives = (Closes::ForGood, HeldFrom::new());
                let node = Barred::Node(node.clone());
                closed.entry(node).or_insert(by_one_that_drives);
            }
        }
        let for_good = closed
            .iter()
            .filter(|(_, (how, _))| *how == Closes::ForGood);
        keep_off.extend(for_good.map(|(barred, _)| barred.clone()));
        let for_now = closed.keys().filter(|barred| !keep_off.contains(*barred));
        let mut for_now: KeepOff = for_now.cloned().collect();
        let every = &keep_off | &for_now;
        let goes_round = |off: &KeepOff| self.goes_round(input, drive, off, &idle);
        let mut found = goes_round(&every);
        if found {
            keep_off = every;
            for_now.clear();
        } else if let Some(closers) = shut.closers.as_ref().filter(|_| !for_now.is_empty()) {
            found = self.held_for_good(robot, inputs, closers) && goes_round(&keep_off);
        }
        if !found {
            shut.idle = Some(idle);
            return None;
        }
        let ends: BTreeSet<&String> = nodes_of(&keep_off).collect();
        tried.held_on.retain(|(_, to)| ends.contains(to));
        tried.held_on.extend(self.link_held_on(robot));
        tried
            .in_vain
            .retain(|barred, _| off.contains(barred) || closed.contains_key(barred));
        let gone_back_to = closed
            .into_iter()
            .filter(|(barred, _)| for_now.contains(barred));
        tried
            .in_vain
            .extend(gone_back_to.map(|(barred, (_, held_by))| (barred, held_by)));
        let mut holders = self.holders_of_wait(robot);
        holders.retain(|holder| self.unpushed.contains(holder));
        if !holders.is_empty() {
            let as_held = |holder: Uuid| BarredThen {
                aside: Aside::Nowhere,
                held: self.held_now_by(holder, input, inputs),
            };
            let unpushed: HeldFrom = holders.iter().map(|h| (*h, as_held(*h))).collect();
            let waited_at = off.iter().map(|barred| (barred.clone(), unpushed.clone()));
            tried.in_vain.extend(waited_at);
        }
        shut.idle = Some(idle);
        Some((keep_off, tried))
    }

    /// The node `input`'s robot stands at.
    fn node_stood_at(&self, input: &RobotInput) -> Option<String> {
        let (x, y) = input.place()?;
        self.world.as_ref()?.node_at(x, y).map(str::to_owned)
    }

    /// Whether `drive` of `input`'s robot, sent out again kept off `off`, would
    /// reach its place another way, `idle` being the nodes of the idle robots with nowhere to
    /// go (see [`Self::would_go_out_as_before`]).
    fn goes_round(
        &self,
        input: &RobotInput,
        (task, target): (Uuid, &str),
        off: &KeepOff,
        idle: &BTreeMap<String, Uuid>,
    ) -> bool {
        let doors = self.door_detours.get(&task).cloned().unwrap_or_default();
        self.world
            .as_ref()
            .is_some_and(|world| world.reaches_round(input, target, &doors, off))
            && !self.would_go_out_as_before(input, task, target, off, idle)
    }

    /// Whether the drive `task` of `input`'s robot to `target`, sent round
    /// `keep_off`, would be planned over them again: every way round them runs through an
    /// idle robot with nowhere to go, which keeps work off as well (see
    /// [`Self::plan_route_round_idle`]), and the way over them does not. Sent round all the
    /// same, the robot would let its task go and get it back without end, and its stall alarm
    /// would never stand. A move of the fleet's own is not kept off idle robots.
    fn would_go_out_as_before(
        &self,
        input: &RobotInput,
        task: Uuid,
        target: &str,
        keep_off: &KeepOff,
        idle: &BTreeMap<String, Uuid>,
    ) -> bool {
        let Some(world) = self.world.as_ref() else {
            return false;
        };
        if self.mission_of_task(task).is_none() {
            return false;
        }
        let at = input.place_now().and_then(|(x, y)| world.node_at(x, y));
        let elsewhere = idle
            .iter()
            .filter(|(node, robot)| **robot != input.robot_id && Some(node.as_str()) != at);
        let idle = off_nodes(elsewhere.map(|(node, _)| node.clone()));
        let doors = self.door_detours.get(&task).cloned().unwrap_or_default();
        let reaches = |off: &KeepOff| world.reaches_round(input, target, &doors, off);
        !idle.is_empty() && !reaches(&(keep_off | &idle)) && reaches(&idle)
    }

    /// The nodes the robots in `inputs` stand at, or say they do and are not believed.
    pub(super) fn nodes_stood_on(&self, inputs: &[RobotInput]) -> HashSet<String> {
        let world = self.world.as_ref();
        inputs
            .iter()
            .flat_map(|input| input.place().into_iter().chain(input.placing.unsure))
            .filter_map(|(x, y)| world?.stood_at(x, y))
            .map(str::to_owned)
            .collect()
    }

    /// What each robot traffic holds waits for: the node it is held short of, or
    /// the zones of one that waits for zones alone.
    fn waited_for(&self) -> HashMap<Uuid, WaitedFor> {
        let zones = self.traffic_waits.iter().map(|(robot, waits)| {
            let zones = waits.iter().map(|w| w.zone.clone()).collect();
            (*robot, WaitedFor::Zones(zones))
        });
        let nodes = self
            .node_waits
            .iter()
            .map(|(robot, wait)| (*robot, WaitedFor::Node(wait.node.clone())));
        zones.chain(nodes).collect()
    }

    /// Counts a robot that waits in a ring for a zone alone among those with no
    /// way round, once its course may change: it is let in when the robots in the
    /// zone have gone, and they wait for it in turn. Left out, a ring of zone and
    /// node waits would be no ring for [`Self::give_way`] and stand for good. No
    /// way round the zone is looked for, as none is for a robot that waits for a
    /// zone outside a ring. So is one that waits to set off, whatever for: it has
    /// no route yet to be sent round on.
    fn note_zone_waits_in_rings(&mut self, inputs: &[RobotInput], cancels: &[InterruptIntent]) {
        let now = self.clock.sim_time_ms();
        let held: Vec<Uuid> = self
            .traffic_rings
            .iter()
            .filter(|(robot, ring)| {
                self.traffic_waits.contains_key(robot)
                    && !self.node_waits.contains_key(robot)
                    && !ring
                        .iter()
                        .any(|member| self.being_sent_round(*member, cancels))
            })
            .filter(|(robot, _)| {
                let waited = self
                    .node_wait_since
                    .get(robot)
                    .map_or(0, |(_, since)| now.saturating_sub(*since));
                let head = self.route_heads.get(robot);
                let input = inputs.iter().find(|input| input.robot_id == **robot);
                waited >= self.site.reroute_after_ms
                    && head.zip(input).is_some_and(|(head, input)| {
                        self.may_change_course(input, true)
                            && self.where_course_changes(input, head.task) == Some(true)
                    })
            })
            .map(|(robot, _)| *robot)
            .collect();
        self.no_way_round.extend(held);
        let setting_off: Vec<Uuid> = self
            .traffic_rings
            .keys()
            .copied()
            .filter(|robot| self.waits_to_set_off(*robot))
            .collect();
        self.no_way_round.extend(setting_off);
    }

    /// Whether a cancel the fleet sent to change `task`'s course is out and
    /// unanswered: to send it round ([`Self::reroute_cancels`]), to make it give
    /// way ([`Self::yield_cancels`]), to take it back ([`Self::take_backs`]) or
    /// to steer it off a switched-off link ([`Self::switched_off_cancels`]).
    /// Every judgement that would send another goes by this one answer: one
    /// that reads some of them sends a second cancel over the first.
    pub(super) fn cancel_out(&self, task: Uuid) -> bool {
        self.reroute_cancels.contains_key(&task)
            || self.yield_cancels.contains_key(&task)
            || self.take_backs.contains_key(&task)
            || self.switched_off_cancels.contains(&task)
    }

    /// Sends once more each cancel a restart took back (see
    /// [`Self::cancel_out`]) as its robot is heard, while it is still out.
    ///
    /// The run that sent it may have stopped before the cancel reached the
    /// robot, and the word that it was not delivered, which lets the fleet
    /// judge the robot again, went with that run. Left as it was, a robot still
    /// on the task would keep the cancel out for good, and no judgement would
    /// send it round or make it give way again. A robot no longer on the task
    /// passes the cancel over, so one that did arrive loses nothing. One not
    /// delivered now is forgotten as any other (see
    /// [`Self::interrupt_undelivered`]).
    pub(super) fn resend_restored_cancels(
        &mut self,
        inputs: &[RobotInput],
    ) -> Vec<InterruptIntent> {
        if self.restored_cancels.is_empty() {
            return Vec::new();
        }
        let mut due: Vec<(Uuid, Uuid)> = Vec::new();
        let restored = std::mem::take(&mut self.restored_cancels);
        for (task, robot) in restored {
            if !self.cancel_out(task) {
                continue;
            }
            if inputs
                .iter()
                .any(|i| i.robot_id == robot && i.heard && !i.silent)
            {
                due.push((task, robot));
            } else {
                self.restored_cancels.insert(task, robot);
            }
        }
        due.sort_unstable();
        due.into_iter()
            .map(|(task, robot_id)| InterruptIntent {
                robot_id,
                interrupt: Interrupt::CancelTask { task_id: task },
            })
            .collect()
    }

    /// Forgets every cancel out on `task` ([`Self::cancel_out`]): its try is
    /// over, answered, held, stopped or sent out again. Kept, a cancel spent on
    /// one try would be read against the next one under the same id.
    pub(super) fn forget_cancels(&mut self, task: Uuid) {
        self.forget_reroute_cancel(task);
        self.yield_cancels.remove(&task);
        self.take_backs.remove(&task);
        self.switched_off_cancels.remove(&task);
    }

    /// Whether `robot` is being sent round or asked to give way: by one of
    /// `cancels`, out this tick, or by a cancel still unanswered.
    pub(super) fn being_sent_round(&self, robot: Uuid, cancels: &[InterruptIntent]) -> bool {
        cancels.iter().any(|c| c.robot_id == robot)
            || self
                .route_heads
                .get(&robot)
                .is_some_and(|head| self.cancel_out(head.task))
    }

    /// Turns robots off links switched off since their route was planned, or
    /// whose end node was: the graph in force no longer has a hop ahead of
    /// them. So it does off links a zone switched on since closes to their route
    /// (see [`WorldContext::keeps_off_hop`]). A robot on that link, or let drive onto it and nearer its start
    /// than it needs to stop, drives on, and its passing is noted on the
    /// timeline once. One let drive onto it, further off than that, has its
    /// move cancelled now: it stops on its own deceleration and goes out again
    /// on a route the graph has. One not yet let drive onto it is let drive no
    /// further than the node before it, however near that node it is, and has
    /// its move cancelled once it stands at the end of what it holds. Work and the fleet's own moves go out again as when sent round
    /// robots in the way; a charge trip ends as no failed charge and the robot
    /// is sent to charge again. A cancel here is no failure: nothing of the
    /// work is lost. See ADR-068.
    pub(super) fn steer_off_switched(&mut self, inputs: &[RobotInput]) -> Vec<InterruptIntent> {
        let mut cancels = Vec::new();
        let mut passing = HashSet::new();
        let mut robots: Vec<&RobotInput> = inputs.iter().collect();
        robots.sort_unstable_by_key(|input| input.robot_id);
        for input in robots {
            let robot = input.robot_id;
            let Some(task) = self.route_heads.get(&robot).map(|head| head.task) else {
                continue;
            };
            if self.cancel_out(task) {
                continue;
            }
            let next = match self.route_progress(input) {
                Some(RouteProgress::Next(next)) => next,
                Some(RouteProgress::Unsaid { approaching }) => usize::from(!approaching),
                None => continue,
            };
            let Some(hop) = self.switched_off_ahead(input, next) else {
                continue;
            };
            let ClosedHop {
                start,
                way,
                on_it,
                zone,
            } = hop;
            let route = &self.routes[&robot];
            let (from, to) = (route[start].clone(), route[start + 1].clone());
            let speed = input.drive.speed.abs();
            let decel = input.drive.decel.unwrap_or(RELEASE_DECEL_MPS2);
            // One never let drive past the hop's start brakes to stop there,
            // however near it is.
            let beyond = self
                .releases
                .get(&robot)
                .filter(|release| release.task == task && drives_by_release(input))
                .is_some_and(|release| start >= release.until);
            // A robot standing still stops short of a link it stands at.
            if on_it || (!beyond && way < stopping_way_by(speed, decel)) {
                passing.insert((robot, task));
                if !self.passing_switched_off.contains(&(robot, task)) {
                    self.note_passing_switched_off(robot, task, (from, to), zone);
                }
                continue;
            }
            if beyond && self.where_course_changes(input, task) != Some(true) {
                continue;
            }
            if self.driving_task(task).is_some() || self.own_move(robot, task).is_some() {
                self.reroute_cancels.insert(task, KeepOff::new());
            } else if self
                .charge_assignments
                .get(&robot)
                .is_some_and(|assignment| assignment.nav_task == task)
            {
                self.switched_off_cancels.insert(task);
            } else {
                continue;
            }
            tracing::warn!(%robot, %task, %from, %to, ?zone, "a link ahead of a robot was switched off, or closed by a zone switched on: its move is cancelled to keep off it");
            let variant = if zone.is_some() { "zone" } else { "link" };
            let mut why =
                alarm_params([("variant", variant.to_owned()), ("from", from), ("to", to)]);
            why.extend(zone.map(|zone| ("zone".to_owned(), zone)));
            self.change_route(input, task, why);
            cancels.push(InterruptIntent {
                robot_id: robot,
                interrupt: Interrupt::CancelTask { task_id: task },
            });
        }
        self.passing_switched_off = passing;
        cancels
    }

    /// Calls off the drive of each robot that says it does not stand on its route any more
    /// ([`RobotInput::awaits_route`]) once its key is on automatic: it lets the drive go and
    /// is sent out again from where it stands, as when sent round robots in its way. The
    /// work stays bound to it meanwhile. That it is off its route is for the robot to say:
    /// nothing here is judged by its place. Off automatic a person may still move it, and it
    /// judges anew once it is back. See ADR-018.
    pub(super) fn call_off_moved(&mut self, inputs: &[RobotInput]) -> Vec<InterruptIntent> {
        let mut cancels = Vec::new();
        for input in inputs {
            let robot = input.robot_id;
            let heard = input.reported_executing.filter(|_| !input.silent);
            let Some(task) = heard else { continue };
            let work = self.task_robot.get(&task) == Some(&robot);
            if !input.awaits_route && work {
                // It goes on with the drive after all, and may begin what that is for.
                if let Some(mission) = self.mission_of_task(task) {
                    self.kept_for_robot.remove(&mission);
                }
            }
            if !input.awaits_route || !input.automatic {
                continue;
            }
            let drives = work && self.driving_task(task).is_some()
                || self.own_move(robot, task).is_some()
                || self
                    .charge_assignments
                    .get(&robot)
                    .is_some_and(|cycle| cycle.nav_task == task);
            if !drives {
                continue;
            }
            // For whatever a cancel is out already, the robot lets it go off its route.
            self.keep_for_its_robot(task);
            if self.cancel_out(task) {
                continue;
            }
            tracing::info!(%robot, %task, "a robot was moved off its route: its drive is called off to go out again from where it stands");
            self.reroute_cancels.insert(task, KeepOff::new());
            cancels.push(InterruptIntent {
                robot_id: robot,
                interrupt: Interrupt::CancelTask { task_id: task },
            });
        }
        cancels
    }

    /// Notes on the timeline that `robot` drives on, on `task`, over the hop from
    /// one node to the other of `hop`, switched off, or closed by `zone`.
    fn note_passing_switched_off(
        &mut self,
        robot: Uuid,
        task: Uuid,
        (from, to): (String, String),
        zone: Option<String>,
    ) {
        let (message, params) = match zone {
            None => (
                "the robot drove on over a link switched off ahead of it: it was on it, or too near to stop short of it",
                alarm_params([("from", from), ("to", to)]),
            ),
            Some(zone) => (
                "the robot drove on into a zone switched on ahead of it: it was on its way in, or too near to stop short of it",
                alarm_params([
                    ("from", from),
                    ("to", to),
                    ("variant", "zone".to_owned()),
                    ("zone", zone),
                ]),
            ),
        };
        tracing::warn!(%robot, %task, ?params, "{message}");
        let source = robot.to_string();
        self.note_event(
            &source,
            SWITCHED_OFF_PASSED_CODE,
            "Caution",
            message.to_owned(),
            params,
        );
    }

    /// The first hop of `input`'s robot's route ahead, driving to route index
    /// `next`, that the graph in force no longer has or a zone in force closes to
    /// the route. One standing at the hop's start node has not set off on it,
    /// whatever node it says it drives to next. The rest of a link the robot
    /// joined as it set off is not judged by zones: its plan let it drive on from
    /// where it stood.
    fn switched_off_ahead(&self, input: &RobotInput, next: usize) -> Option<ClosedHop> {
        let world = self.world.as_ref()?;
        let route = self.routes.get(&input.robot_id)?;
        let head = self.route_heads.get(&input.robot_id)?;
        let first = usize::from(head.sent.starts_on_link);
        let at = input.place()?;
        let (end, zone) = (next.max(1)..route.len()).find_map(|i| {
            if !world.drives(&route[i - 1], &route[i]) {
                return Some((i, None));
            }
            let zone = world
                .keeps_off_hop(route, first, at, i)
                .filter(|_| i > first)?;
            Some((i, Some(zone.to_owned())))
        })?;
        let start = end - 1;
        let hop = |way: f64, on_it: bool| ClosedHop {
            start,
            way,
            on_it,
            zone,
        };
        let (x, y) = at;
        if world.node_at(x, y) == Some(route[start].as_str()) {
            return Some(hop(0.0, false));
        }
        let to_next = route
            .get(next)
            .and_then(|id| world.graph.get_node(id))
            .map_or(0.0, |n| (n.position.x - x).hypot(n.position.y - y));
        let way = to_next
            + (next..start)
                .map(|k| world.hop_m(&route[k], &route[k + 1]))
                .sum::<f64>();
        Some(hop(way, end <= next))
    }

    /// Whether `event` is a robot's answer to a cancel of work the fleet no
    /// longer runs: the task already ended here (cancelled with its mission,
    /// settled, or retired), so the robot stopping it is not a failure. A task
    /// still running that a robot ends as cancelled on its own is.
    pub(super) fn is_cancel_answer(&self, event: &RobotTaskEvent) -> bool {
        let RobotTaskEvent::TaskFailed { task_id, error, .. } = event else {
            return false;
        };
        if error != probe_fleet_interface::CANCELLED {
            return false;
        }
        let id = TaskId::from_uuid(*task_id);
        match self.missions.iter().find_map(|m| m.dag().task(id)) {
            Some(task) => task.state().is_terminal(),
            None => self.ended_tasks.1.contains(task_id),
        }
    }
}

#[cfg(test)]
mod moved_tests;
#[cfg(test)]
mod tests;
