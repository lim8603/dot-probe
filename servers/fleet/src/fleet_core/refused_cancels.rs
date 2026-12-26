//! Withdrawals the fleet refuses since a robot carries, or may carry, the payload, and the
//! robots that wait after one for a word of where the payload is to go.
//!
//! Taking the withdrawal would leave a loaded robot with nowhere to take the payload to.
//! What becomes of the robot is the site's choice ([`LadenCancel`]). See ADR-035.

use super::{
    EndReason, ExceptionReport, FleetCore, HashSet, HeldOutcome, Hold, HostOrderState,
    HostWithdrawal, Interrupt, InterruptIntent, LadenCancel, MissionId, NAVIGATE, OrderId,
    OrderStatusReport, PayloadJudgement, PayloadPlace, RobotInput, Task, TaskId, TaskState, Uuid,
    WAIT_RETRY_MS,
};
use probe_host_interface::{HostCancelRefusal, HostCancelRefusalReason};

/// How far a mission that is to stop and wait has got to where it can.
enum Turn {
    /// There is nothing left to wait with: the mission ended, or a person has said since
    /// where its payload goes.
    Over,
    /// Not where it is now: it hands its payload over, or its robot does not say.
    NotYet,
    /// Its robot drives on to the end of what it was let drive, and no further.
    AtReleaseEnd(Uuid, Uuid),
    /// Now, its robot let go of this drive if it is on one.
    Now(Option<Uuid>),
}

impl FleetCore {
    /// Refuses `requests`, the upstream's withdrawals of an order whose payload is, or may
    /// be, aboard a robot as `judgement` says, at `place`. Each is answered with a status of
    /// its own.
    ///
    /// Nothing goes to the robot here: under [`LadenCancel::RefuseWait`] those of `missions`
    /// that carry are noted, and stop once they can ([`Self::hold_those_to_wait`]).
    pub(super) fn refuse_withdrawal(
        &mut self,
        order_id: OrderId,
        missions: &[MissionId],
        requests: &[HostWithdrawal],
        judgement: PayloadJudgement,
        place: &PayloadPlace,
    ) {
        let reason = if judgement == PayloadJudgement::Present {
            HostCancelRefusalReason::PayloadAboard
        } else {
            HostCancelRefusalReason::PayloadMayBeAboard
        };
        tracing::info!(%order_id, ?reason, ?place, "the upstream's withdrawal is refused: the payload is, or may be, aboard a robot");
        self.orders
            .note_cancel_refused(order_id, reason, (self.wall_clock)());
        for request in requests {
            self.report_cancel_refused(order_id, missions, request, reason, place.clone());
        }
        if self.site.on_cancel == LadenCancel::RefuseWait {
            let carry = missions.iter().copied();
            let carry = carry.filter(|m| self.payload_of(*m).is_some());
            // Where a person sent a payload on to is where it goes.
            let carry = carry.filter(|m| !self.redirects.contains_key(m));
            let waits = |m: &MissionId| self.held.get(m).is_some_and(Hold::waits_for_place);
            let to_wait: Vec<MissionId> = carry.filter(|m| !waits(m)).collect();
            self.to_wait.extend(to_wait);
        }
    }

    /// Whether a robot carries, or may carry, a payload of `missions`, and where that is.
    /// One known to be aboard speaks for the order before one that may be. `None` where no
    /// robot does.
    pub(super) fn payload_kept_by(
        &self,
        missions: &[MissionId],
    ) -> Option<(PayloadJudgement, PayloadPlace)> {
        let payloads = missions.iter().filter_map(|m| self.payload_of(*m));
        payloads.min_by_key(|(judged, _)| *judged != PayloadJudgement::Present)
    }

    /// [`Self::payload_kept_by`] for one mission: as its hold has it, for one that is held.
    /// `None` for one taken away already, whose robot has yet to say what became of it: the
    /// order is ending.
    fn payload_of(&self, mission: MissionId) -> Option<(PayloadJudgement, PayloadPlace)> {
        if self.withdrawn.contains_key(&mission) {
            return None;
        }
        let Some(hold) = self.held.get(&mission) else {
            let (_, judgement, place) = self.may_carry(mission)?;
            return Some((judgement, place));
        };
        let aboard = !hold.robot.is_nil() && hold.judgement != PayloadJudgement::Absent;
        aboard.then(|| (hold.judgement, hold.place.clone()))
    }

    /// Tells the upstream that `request` is refused for `reason`, with the order as it
    /// stands: under way, or held where the site has the upstream hear of holds.
    fn report_cancel_refused(
        &mut self,
        order_id: OrderId,
        missions: &[MissionId],
        request: &HostWithdrawal,
        reason: HostCancelRefusalReason,
        place: PayloadPlace,
    ) {
        let refusal = HostCancelRefusal::new(request.message_id.clone(), reason);
        let external_id = request.external_id.as_str();
        let hold = missions.iter().find_map(|m| self.held.get(m));
        let told = hold.filter(|_| self.site.exception_report == ExceptionReport::Notify);
        let (state, cause) = match told {
            Some(hold) => (HostOrderState::Exception, Some(hold.cause.into())),
            None => (HostOrderState::Processing, None),
        };
        let now = self.clock.sim_time_ms();
        let report = OrderStatusReport::new(external_id, order_id.as_uuid(), state, now)
            .with_missions(missions.iter().map(MissionId::as_uuid).collect())
            .with_ending(cause, Some(place.into()))
            .with_cancel_refusal(refusal);
        self.send_report(&report);
    }

    /// Stops each mission that is to wait for its payload's new destination
    /// ([`Self::to_wait`]) and holds it, once it can be stopped. Returns the cancels to
    /// deliver.
    ///
    /// A pick or drop under way is left to end: stopped in the middle, the payload would lie
    /// between the robot and the equipment. A robot on a drive is let no further and lets go
    /// of it where its course may change (see [`Self::where_course_changes`]). One let drive
    /// to its route's end already is stopped on the way, but not where it could set off for
    /// no wait node. See ADR-085 and ADR-106.
    pub(super) fn hold_those_to_wait(&mut self, inputs: &[RobotInput]) -> Vec<InterruptIntent> {
        let mut interrupts = Vec::new();
        for mission in self.to_wait.clone() {
            match self.turn_to_wait(mission, inputs) {
                Turn::Over => {
                    self.to_wait.remove(&mission);
                }
                Turn::NotYet => {}
                Turn::AtReleaseEnd(robot, drive) => {
                    self.calling_back.insert(robot, drive);
                }
                Turn::Now(drive) => {
                    self.to_wait.remove(&mission);
                    interrupts.extend(self.hold_to_wait(mission, drive, inputs));
                }
            }
        }
        interrupts
    }

    fn turn_to_wait(&self, mission: MissionId, inputs: &[RobotInput]) -> Turn {
        if self.held.contains_key(&mission) {
            // Held for something else: it is to wait still once that clears by itself.
            return Turn::NotYet;
        }
        if self.redirects.contains_key(&mission) || self.withdrawn.contains_key(&mission) {
            return Turn::Over;
        }
        let Some((robot, judgement, _)) = self.may_carry(mission) else {
            return Turn::Over;
        };
        let Some(step) = self.step_of(mission) else {
            return Turn::NotYet;
        };
        let task = step.id().as_uuid();
        let aboard = judgement == PayloadJudgement::Present;
        if self.sent_unanswered(task).is_some() {
            return Turn::NotYet;
        }
        if step.state() == TaskState::Pending {
            // Short of its drop, the payload its robot came with is aboard all the same.
            let stops = aboard || step.task_type() == "drop";
            return if stops { Turn::Now(None) } else { Turn::NotYet };
        }
        let drives = Self::is_out(step) && step.task_type() == NAVIGATE;
        if !drives || !aboard || self.cancel_out(task) {
            return Turn::NotYet;
        }
        let on_it = |i: &&RobotInput| i.robot_id == robot && i.heard && !i.silent;
        let input = inputs.iter().find(on_it);
        let Some(input) = input.filter(|i| i.said_on() == Some(task)) else {
            return Turn::NotYet;
        };
        if !self.may_be_called_back(input) {
            return Turn::NotYet;
        }
        match self.where_course_changes(input, task) {
            Some(true) => Turn::Now(Some(task)),
            Some(false) => Turn::AtReleaseEnd(robot, task),
            // Let drive to where its payload was to go, it would come there and be done.
            None if self.sets_off_from(input) => Turn::Now(Some(task)),
            None => Turn::NotYet,
        }
    }

    /// The step `mission` is at: the first in its order that is not done.
    fn step_of(&self, mission: MissionId) -> Option<&Task> {
        let dag = self.missions.of_id(mission)?.dag();
        let order = dag.topological_order().ok()?;
        let mut steps = order.into_iter().filter_map(|id| dag.task(id));
        steps.find(|t| t.state() != TaskState::Completed)
    }

    /// Holds `mission` for a new destination, its robot let go of `drive`.
    ///
    /// The outcome is that of work that stopped, not of an order withdrawn: the order is
    /// still wanted as far as the fleet has told the upstream, so a person may have the work
    /// go on.
    fn hold_to_wait(
        &mut self,
        mission: MissionId,
        drive: Option<Uuid>,
        inputs: &[RobotInput],
    ) -> Vec<InterruptIntent> {
        let robot = self.mission_robot.get(&mission);
        let input = robot.and_then(|robot| inputs.iter().find(|i| i.robot_id == *robot));
        if let (Some(drive), Some(input)) = (drive, input) {
            self.note_course_change(input, Some(drive));
        }
        if let Some(leg) = self.drive_to_step(mission) {
            // Its robot goes elsewhere to wait, so it drives there again before it goes on.
            if let Some(task) = self.find_task_mut(leg.as_uuid()) {
                task.go_again();
            }
        }
        let held = self.try_hold(
            mission,
            EndReason::UpstreamCancel,
            HeldOutcome::MissionFailed,
        );
        let cancel = |(robot_id, task_id)| InterruptIntent {
            robot_id,
            interrupt: Interrupt::CancelTask { task_id },
        };
        held.unwrap_or_default().into_iter().map(cancel).collect()
    }

    /// The drive, done, that brought `mission`'s robot to where its step is worked. `None`
    /// for a step that is a drive, and where the payload was taken on at the same stand:
    /// driving there again would read as before that.
    fn drive_to_step(&self, mission: MissionId) -> Option<TaskId> {
        let dag = self.missions.of_id(mission)?.dag();
        let mut at = self.step_of(mission)?;
        while at.task_type() != NAVIGATE {
            at = at.dependencies().iter().find_map(|id| dag.task(*id))?;
            if at.task_type() == "pick" {
                return None;
            }
        }
        (at.state() == TaskState::Completed).then(|| at.id())
    }

    /// Sends each robot held for its payload's new destination to the nearest wait node it
    /// can reach, by the wait move an idle robot makes: a loaded robot left standing where
    /// it stopped would be in the way of the others. With no such node it stands where it is
    /// and looks again after [`WAIT_RETRY_MS`]. The hold does not hang on the move: it
    /// stands whatever becomes of that, and a person may end it at any time, the robot
    /// called back from its way as for any work.
    ///
    /// None is sent while a swap is reserved, the fleet stops or a hand-over is awaited, as
    /// with idle robots, ahead of which these choose ([`Self::send_idle_to_wait`]).
    pub(super) fn send_held_to_wait(&mut self, inputs: &[RobotInput], given: &HashSet<Uuid>) {
        if self.reserved_world.is_some() || self.stopping || self.awaiting_handover {
            return;
        }
        let waits = self.held.values().filter(|hold| hold.waits_for_place());
        let mut robots: Vec<Uuid> = waits.map(|hold| hold.robot).collect();
        if robots.is_empty() {
            return;
        }
        robots.sort_unstable();
        robots.dedup();
        let now = self.clock.sim_time_ms();
        self.wait_retry.retain(|_, at| now < *at);
        let out = self.robots_sent_out();
        for robot in robots {
            let Some(input) = inputs.iter().find(|i| i.robot_id == robot) else {
                continue;
            };
            if !Self::park_candidate(input, &out)
                || given.contains(&robot)
                || !input.localized
                || input.reported_executing.is_some()
                || self.wait_retry.contains_key(&robot)
                || self.on_a_wait_node(input)
            {
                continue;
            }
            let Some(node) = self.free_wait_node(input, inputs) else {
                self.wait_retry.insert(robot, now + WAIT_RETRY_MS);
                continue;
            };
            tracing::info!(%robot, %node, "sending a robot held with its payload to a wait node, to wait there for where the payload is to go");
            let wait = self.wait_move_keeping_off_ends(input, node);
            self.wait_moves.insert(robot, wait);
        }
    }
}

#[cfg(test)]
mod tests;
