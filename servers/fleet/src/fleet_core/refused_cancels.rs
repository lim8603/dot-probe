//! Withdrawals the fleet refuses since a robot carries, or may carry, the payload, and the
//! robots that wait after one for a word of where the payload is to go.
//!
//! Taking the withdrawal would leave a loaded robot with nowhere to take the payload to.
//! What becomes of the robot is chosen for the payload's type, or else for the site
//! ([`LadenCancel`]). See ADR-035.

use super::interrupts::LetsGo;
use super::scans::IdentityStop;
use super::{
    EndReason, ExceptionReport, FleetCore, HashSet, HeldOutcome, HostOrderState, HostWithdrawal,
    Interrupt, InterruptIntent, Judged, LadenCancel, Located, MissionId, NAVIGATE, OrderId,
    OrderStatusReport, PayloadJudgement, RobotInput, Task, TaskState, Uuid, WAIT_RETRY_MS,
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
    /// What becomes of a withdrawal of `order` while its payload is aboard: as the payload's
    /// type says, or else the site. Asked as each withdrawal is judged: one refused before
    /// keeps what was made of it.
    pub(super) fn on_cancel_of(&self, order: OrderId) -> LadenCancel {
        let mut records = self.orders.records().iter();
        let of_type = records
            .find(|r| r.order().id() == order)
            .and_then(|r| r.order().spec().payload_type())
            .and_then(|payload| self.payload_facts.on_cancel(payload));
        of_type.unwrap_or(self.site.on_cancel)
    }

    /// Refuses `requests`, the upstream's withdrawals of an order whose payload is, or may
    /// be, aboard a robot, as `payload` says of it and of where it is. Each is answered with
    /// a status of its own.
    ///
    /// Nothing goes to the robot here: where `on_cancel` is [`LadenCancel::RefuseWait`],
    /// those of `missions` that carry are noted, and stop once they can
    /// ([`Self::hold_those_to_wait`]).
    pub(super) fn refuse_withdrawal(
        &mut self,
        order_id: OrderId,
        missions: &[MissionId],
        requests: &[HostWithdrawal],
        payload: &Judged,
        on_cancel: LadenCancel,
    ) {
        let (judgement, place) = (payload.judgement, &payload.at.place);
        let reason = if judgement == PayloadJudgement::Present {
            HostCancelRefusalReason::PayloadAboard
        } else {
            HostCancelRefusalReason::PayloadMayBeAboard
        };
        tracing::info!(%order_id, ?reason, ?place, "the upstream's withdrawal is refused: the payload is, or may be, aboard a robot");
        self.orders
            .note_cancel_refused(order_id, reason, (self.wall_clock)());
        if on_cancel == LadenCancel::RefuseWait {
            let carry = missions.iter().copied();
            let carry = carry.filter(|m| self.payload_of(*m).is_some());
            // Where a person sent a payload on to is where it goes.
            let carry = carry.filter(|m| !self.redirects.contains_key(m));
            let carry: Vec<MissionId> = carry.collect();
            for mission in carry {
                self.wait_for_a_new_place(mission);
            }
        }
        for request in requests {
            self.report_cancel_refused(order_id, missions, request, reason, &payload.at);
        }
    }

    /// Has the work of `mission`, which the upstream asked to withdraw and was refused,
    /// wait for where its payload is to go now. A place given before is none, and which
    /// payload it is says nothing of that: a hold that waits for its identifier waits for
    /// both, whichever came first.
    fn wait_for_a_new_place(&mut self, mission: MissionId) {
        let done = self.missions.of_id(mission).is_some_and(Self::is_done);
        let Some(hold) = self.held.get_mut(&mission) else {
            self.to_wait.insert(mission);
            return;
        };
        if hold.of_identity() {
            // With nothing left to do the payload goes nowhere by this order.
            if done {
                return;
            }
            hold.place_given = false;
        }
        match hold.cause {
            EndReason::PayloadUnread if hold.outcome == HeldOutcome::MissionFailed => {
                hold.cause = EndReason::UpstreamCancel;
            }
            EndReason::PayloadUnread | EndReason::PayloadMismatch => {}
            _ if hold.waits_for_place() => {}
            _ => {
                self.to_wait.insert(mission);
            }
        }
    }

    /// Whether a robot carries, or may carry, a payload of `missions`, and where that is.
    /// One known to be aboard speaks for the order before one that may be. `None` where no
    /// robot does.
    pub(super) fn payload_kept_by(&self, missions: &[MissionId]) -> Option<Judged> {
        let payloads = missions.iter().filter_map(|m| self.payload_of(*m));
        payloads.min_by_key(|p| p.judgement != PayloadJudgement::Present)
    }

    /// [`Self::payload_kept_by`] for one mission: as its hold has it, for one that is held.
    /// `None` for one taken away already, whose robot has yet to say what became of it: the
    /// order is ending.
    pub(super) fn payload_of(&self, mission: MissionId) -> Option<Judged> {
        if self.withdrawn.contains_key(&mission) {
            return None;
        }
        let Some(hold) = self.held.get(&mission) else {
            return Some(self.may_carry(mission)?.1);
        };
        let aboard = !hold.robot.is_nil() && hold.judgement != PayloadJudgement::Absent;
        aboard.then(|| Judged {
            judgement: hold.judgement,
            at: hold.located(),
        })
    }

    /// Tells the upstream that `request` is refused for `reason`, with the order as it
    /// stands: under way, or held where the site has the upstream hear of holds.
    fn report_cancel_refused(
        &mut self,
        order_id: OrderId,
        missions: &[MissionId],
        request: &HostWithdrawal,
        reason: HostCancelRefusalReason,
        at: &Located,
    ) {
        let refusal = HostCancelRefusal::new(request.message_id.clone(), reason);
        let external_id = request.external_id.as_str();
        let hold = missions.iter().find_map(|m| self.held.get(m));
        let told = hold.filter(|_| self.site.exception_report == ExceptionReport::Notify);
        let (state, cause) = match told {
            Some(hold) => (HostOrderState::Exception, hold.cause.told()),
            None => (HostOrderState::Processing, None),
        };
        let now = self.clock.sim_time_ms();
        let (location, grounds) = self.host_payload(at);
        let report = OrderStatusReport::new(external_id, order_id.as_uuid(), state, now)
            .with_missions(missions.iter().map(MissionId::as_uuid).collect())
            .with_ending(cause, Some(location))
            .with_payload_grounds(grounds)
            .with_cancel_refusal(refusal);
        self.send_report(&report);
    }

    /// Stops each mission that is to wait, for its payload's new destination
    /// ([`Self::to_wait`]) or for what was read of that payload
    /// ([`Self::to_stop_for_a_reading`]), and holds it, once it can be stopped. Returns
    /// the cancels to deliver.
    ///
    /// The first are remembered, as nothing else says that the upstream asked. The others
    /// are asked for anew each tick, so work goes on where the reason is gone: the payload
    /// was read again and is the order's, or the site has a wrong one carried on.
    ///
    /// A pick or drop under way is left to end: stopped in the middle, the payload would lie
    /// between the robot and the equipment. A robot on a drive is let no further and lets go
    /// of it where its course may change (see [`Self::where_course_changes`]). One let drive
    /// to its route's end already is stopped on the way, but not where it could set off for
    /// no wait node. See ADR-085 and ADR-106.
    pub(super) fn hold_those_to_wait(&mut self, inputs: &[RobotInput]) -> Vec<InterruptIntent> {
        self.take_up_readings(inputs);
        let mut interrupts = Vec::new();
        let mut to_stop = self.to_wait.clone();
        to_stop.extend(self.to_stop_for_a_reading());
        for mission in to_stop {
            match self.turn_to_wait(mission, inputs) {
                Turn::Over => {
                    self.to_wait.remove(&mission);
                }
                Turn::NotYet => {}
                Turn::AtReleaseEnd(robot, drive) => {
                    self.calling_back.insert(robot, drive);
                }
                Turn::Now(drive) => {
                    interrupts.extend(self.hold_to_wait(mission, drive, inputs));
                    self.to_wait.remove(&mission);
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
        let Some((robot, Judged { judgement, .. })) = self.may_carry(mission) else {
            return Turn::Over;
        };
        let aboard = judgement == PayloadJudgement::Present;
        let Some(step) = self.step_of(mission) else {
            // It ends with its payload aboard, for another order to put down. That one is
            // to wait for which payload it is, and a refused withdrawal takes it nowhere.
            let stops = aboard && self.identity_stop(mission).is_some();
            return if stops { Turn::Now(None) } else { Turn::NotYet };
        };
        let task = step.id().as_uuid();
        if self.sent_unanswered(task).is_some() {
            return Turn::NotYet;
        }
        if step.state() == TaskState::Pending {
            // Short of its drop, the payload its robot came with is aboard all the same.
            let stops = aboard || step.task_type() == "drop";
            return if stops { Turn::Now(None) } else { Turn::NotYet };
        }
        let drives = Self::is_out(step) && step.task_type() == NAVIGATE;
        if !drives || !aboard {
            return Turn::NotYet;
        }
        let Some(input) = inputs.iter().find(|i| i.robot_id == robot) else {
            return Turn::NotYet;
        };
        match self.lets_go(input, task) {
            Some(LetsGo::Now) => Turn::Now(Some(task)),
            Some(LetsGo::AtReleaseEnd) => Turn::AtReleaseEnd(robot, task),
            // Let drive to where its payload was to go, it would come there and be done.
            Some(LetsGo::AtRouteEnd) if self.sets_off_from(input) => Turn::Now(Some(task)),
            Some(LetsGo::AtRouteEnd) | None => Turn::NotYet,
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
        self.drive_there_again(mission);
        // Refused a withdrawal, the work waits for a new place whatever was read: the hold
        // says beside this what the reading makes of it.
        // One that is to end some other way already waits by the reading alone.
        let withdrawn = self.to_wait.contains(&mission)
            && self.step_of(mission).is_some()
            && !self.winding_up.contains_key(&mission);
        let stop = self.identity_stop(mission).filter(|_| !withdrawn);
        let cause = stop.map_or(EndReason::UpstreamCancel, IdentityStop::cause);
        let held = self.try_hold(mission, cause, HeldOutcome::MissionFailed);
        if self.site.exception_report != ExceptionReport::Notify {
            self.tell_unread_with_no_reading(mission);
        }
        let cancel = |(robot_id, task_id)| InterruptIntent {
            robot_id,
            interrupt: Interrupt::CancelTask { task_id },
        };
        held.unwrap_or_default().into_iter().map(cancel).collect()
    }

    /// Sends each robot held for its payload's new destination to the nearest wait node it
    /// can reach, by the wait move an idle robot makes: a loaded robot left standing where
    /// it stopped would be in the way of the others. With no such node it stands where it is
    /// and looks again after [`WAIT_RETRY_MS`]. The hold does not hang on the move: it
    /// stands whatever becomes of that, and a person may end it at any time, the robot
    /// called back from its way as for any work.
    ///
    /// Nor is one sent that other held work keeps where it is ([`Self::kept_robots`]), or that has
    /// the payload of other work to carry first.
    ///
    /// None is sent while a swap is reserved, the fleet stops or a hand-over is awaited, as
    /// with idle robots, ahead of which these choose ([`Self::send_idle_to_wait`]).
    pub(super) fn send_held_to_wait(&mut self, inputs: &[RobotInput], given: &HashSet<Uuid>) {
        if self.reserved_world.is_some() || self.stopping || self.awaiting_handover {
            return;
        }
        let waits = self.held.values().filter(|h| h.waits_at_a_wait_node());
        let mut robots: Vec<Uuid> = waits.map(|hold| hold.robot).collect();
        if robots.is_empty() {
            return;
        }
        robots.sort_unstable();
        robots.dedup();
        let now = self.clock.sim_time_ms();
        self.wait_retry.retain(|_, at| now < *at);
        let out = self.robots_sent_out();
        let kept = self.kept_robots(inputs);
        for robot in robots {
            let Some(input) = inputs.iter().find(|i| i.robot_id == robot) else {
                continue;
            };
            if !Self::park_candidate(input, &out)
                || kept.contains(&robot)
                || self.has_another_to_carry(robot)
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
            // It is not where it stopped any more: the next step of all it carries is a drive
            // away.
            let its = self.held.iter().filter(|(_, hold)| {
                hold.robot == robot && hold.judgement == PayloadJudgement::Present
            });
            let its: Vec<MissionId> = its.map(|(mission, _)| *mission).collect();
            for mission in its {
                self.drive_there_again(mission);
            }
        }
    }
}

#[cfg(test)]
pub(super) mod tests;
