//! What a pick is asked to read of the payload it takes on, and what becomes of the
//! reading: kept once on its mission, compared with the id the order names and told
//! to the upstream. A robot that took on another payload than the order's, or one
//! nobody could read, is held with it at a wait node until it is said where that
//! goes, or which it is. See ADR-115.

use std::collections::BTreeMap;

use probe_fleet_interface::handover::features::PAYLOAD_SCAN;
use probe_fleet_interface::{ScanRequest, TaskSpec};
use probe_host_interface::{HostIdentityState, HostPayloadIdentity};

use super::{
    Alarm, AlarmGrade, AlarmRecovery, ExceptionReport, FleetCore, Hold, HoldError, HostOrderState,
    MissionId, OrderId, PayloadJudgement, RobotInput, Uuid, alarm_params,
};
use crate::ids::TaskId;
use crate::mission::{Mission, PayloadConfirmation, TaskScan};
use crate::order::StepKind;
use crate::payload_hold::{EndReason, HeldOutcome};
use crate::site_policy::OnMismatch;

/// How many readings a robot makes of an identifier before it gives up.
const SCAN_TRIES: u8 = 3;

/// Alarm code standing on an order whose robot carries another payload than the
/// one the order names.
pub const PAYLOAD_ID_MISMATCH_CODE: &str = "order_payload_id_mismatch";
/// Alarm code standing on an order whose robot carries a payload whose
/// identifier nobody could read.
pub const PAYLOAD_ID_UNREAD_CODE: &str = "order_payload_id_unread";

/// Why the work is not to take a payload where the order says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum IdentityStop {
    /// It is another payload than the order names.
    Mismatch,
    /// Nobody could read which it is.
    Unread,
}

impl IdentityStop {
    /// What holds work that stops for this and for nothing else.
    pub(super) const fn cause(self) -> EndReason {
        match self {
            Self::Mismatch => EndReason::PayloadMismatch,
            Self::Unread => EndReason::PayloadUnread,
        }
    }

    /// Writes this on `hold`, whatever it is held for. Work that is not wanted any
    /// more ends as that already says.
    pub(super) fn stamp(self, hold: &mut Hold) {
        if hold.outcome != HeldOutcome::MissionFailed || hold.withdrawn {
            return;
        }
        match self {
            Self::Mismatch => {
                hold.outcome = HeldOutcome::PayloadMismatch;
                // A word given before this was known is no answer to it.
                hold.place_given = false;
            }
            Self::Unread => hold.unread = true,
        }
    }
}

/// What a person's word of which payload is aboard did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IdEntered {
    /// The robot that has it.
    pub robot: Uuid,
    /// The same was entered before: nothing was done.
    pub repeated: bool,
    /// The work goes on by it.
    pub went_on: bool,
}

/// The latest reading of `mission`'s payload, with the identifier a person gave it
/// where one did, and whether one did.
fn latest_reading(mission: &Mission) -> Option<(&TaskScan, Option<&str>, bool)> {
    let scan = mission.scans().iter().max_by_key(|scan| scan.at_ms)?;
    let said = mission
        .confirmed()
        .filter(|said| said.task_id == scan.report.task_id && said.attempt == scan.report.attempt);
    Some(match said {
        Some(said) => (scan, Some(said.payload_id.as_str()), true),
        None => (scan, scan.report.id.as_deref(), false),
    })
}

impl FleetCore {
    /// What the pick `spec` sends `robot` is to read: nothing unless the payload
    /// type it takes on is read and the robot says it reads. The id the order
    /// names is never among it: the robot says what it reads and the fleet judges.
    pub(super) fn scan_asked(
        &self,
        inputs: &[RobotInput],
        robot: Uuid,
        spec: &TaskSpec,
    ) -> Option<ScanRequest> {
        if Some(spec.task_type.as_str()) != StepKind::Pick.action_task_type() {
            return None;
        }
        let source = self.payload_facts.scan_by(spec.payload.as_deref()?)?;
        let input = inputs.iter().find(|input| input.robot_id == robot)?;
        let reads = input.handover.announce.as_ref()?.carries(PAYLOAD_SCAN);
        reads.then(|| ScanRequest {
            sources: vec![source],
            tries: SCAN_TRIES,
        })
    }

    /// Keeps each reading the robots' reports carry on the mission of its task,
    /// once per task and try, and tells the upstream. A report repeats a reading
    /// until its robot's next dispatch. One of a task the fleet does not hold is
    /// dropped, and looked at again while it comes: missions may still be on their
    /// way back after a restart.
    pub(super) fn take_scans(&mut self, inputs: &[RobotInput]) {
        for input in inputs {
            let Some(report) = &input.last_scan else {
                continue;
            };
            let reading = (report.task_id, report.attempt);
            let heard = self.scans_heard.insert(input.robot_id, reading) == Some(reading);
            let Some(mission) = self.missions.of_task(TaskId::from_uuid(report.task_id)) else {
                if !heard {
                    tracing::warn!(
                        robot = %input.robot_id,
                        task = %report.task_id,
                        attempt = report.attempt,
                        "a robot read a payload for a task the fleet does not hold: dropped"
                    );
                }
                continue;
            };
            if mission.has_scan(report) {
                continue;
            }
            let mission = mission.id();
            let scan = TaskScan {
                report: report.clone(),
                robot_id: input.robot_id,
                at_ms: self.wall_ms(),
            };
            if let Some(mission) = self.missions.of_id_mut(mission) {
                mission.keep_scan(scan);
            }
            self.act_on_reading(mission);
            let order = self.orders.record_of_mission(mission);
            if let Some(order) = order.map(|record| record.order().id()) {
                self.report_scan(order);
            }
        }
    }

    /// Has the work of `mission` stop for what was read of its payload, if it is to
    /// and the payload is still with the robot: a hold takes it up at once, work
    /// under way once it can be stopped ([`Self::hold_those_to_wait`]).
    fn act_on_reading(&mut self, mission: MissionId) {
        let Some(stop) = self.identity_stop(mission) else {
            return;
        };
        let ended = self
            .missions
            .of_id(mission)
            .is_none_or(|m| m.state().is_terminal());
        if ended || self.withdrawn.contains_key(&mission) {
            return;
        }
        if let Some(hold) = self.held.get_mut(&mission) {
            if hold.judgement != PayloadJudgement::Absent {
                stop.stamp(hold);
                self.to_wait.remove(&mission);
            }
        } else if let Some(redirect) = self.redirects.get_mut(&mission) {
            stop.stamp(&mut redirect.hold);
        } else if self.may_carry(mission).is_some() {
            self.to_wait.insert(mission);
        }
    }

    /// Why the work of `mission` is not to take its payload where the order says, by
    /// the latest reading and the site's word on a wrong one.
    pub(super) fn identity_stop(&self, mission: MissionId) -> Option<IdentityStop> {
        let (_, read, _) = latest_reading(self.missions.of_id(mission)?)?;
        let Some(read) = read else {
            return Some(IdentityStop::Unread);
        };
        let record = self.orders.record_of_mission(mission)?;
        let expected = record.order().spec().payload_id.as_deref()?;
        let waits = expected != read && self.site.on_mismatch == OnMismatch::Wait;
        waits.then_some(IdentityStop::Mismatch)
    }

    /// Takes `mission` off those that are to stop and wait, now that it is said where
    /// its payload goes, unless it has yet to stop for what was read of it.
    pub(super) fn no_longer_to_wait(&mut self, mission: MissionId) {
        if self.held.contains_key(&mission) || self.identity_stop(mission).is_none() {
            self.to_wait.remove(&mission);
        }
    }

    /// A person says which payload the robot of held `mission` has, where reading it
    /// failed. The one the order names, or any where it names none, has the work go
    /// on. Another is a mismatch, and is treated as one read.
    ///
    /// # Errors
    /// [`HoldError::NotHeld`] for a mission not held, and [`HoldError::NoIdAwaited`]
    /// for one that awaits no identifier.
    pub fn confirm_payload_id(
        &mut self,
        mission: Uuid,
        payload_id: &str,
        by: Option<&str>,
    ) -> Result<IdEntered, HoldError> {
        let id = MissionId::from_uuid(mission);
        let found = self.missions.of_id(id).ok_or(HoldError::NotHeld)?;
        let reading = latest_reading(found).map(|(scan, read, said)| {
            let same = said && read == Some(payload_id);
            (scan.report.task_id, scan.report.attempt, same)
        });
        if let Some((.., true)) = reading {
            let held = self.held.get(&id).map(|hold| hold.robot);
            let robot = held.or_else(|| self.mission_robot.get(&id).copied());
            return Ok(IdEntered {
                robot: robot.unwrap_or_else(Uuid::nil),
                repeated: true,
                went_on: false,
            });
        }
        let hold = self.held.get(&id).ok_or(HoldError::NotHeld)?;
        let robot = hold.robot;
        let (true, Some((task_id, attempt, _))) = (hold.unread, reading) else {
            return Err(HoldError::NoIdAwaited);
        };
        let confirmation = PayloadConfirmation {
            task_id,
            attempt,
            payload_id: payload_id.to_owned(),
            by: by.map(str::to_owned),
            at_ms: self.wall_ms(),
        };
        if let Some(found) = self.missions.of_id_mut(id) {
            found.keep_confirmation(confirmation);
        }
        let stop = self.identity_stop(id);
        let hold = self.held.get_mut(&id).ok_or(HoldError::NotHeld)?;
        hold.unread = false;
        if let Some(stop) = stop {
            stop.stamp(hold);
        }
        if hold.cause == EndReason::PayloadUnread {
            match hold.outcome {
                HeldOutcome::PayloadMismatch => hold.cause = EndReason::PayloadMismatch,
                HeldOutcome::DeadlineExceeded => hold.cause = EndReason::DeadlineExceeded,
                _ => {}
            }
        }
        let goes = hold.cause == EndReason::PayloadUnread && hold.may_go_on();
        let (cause, at) = (hold.cause, hold.located());
        tracing::info!(%mission, %robot, payload_id, "a person says which payload is aboard");
        if goes {
            self.go_on(mission, true)?;
        } else if let Some(record) = self.orders.record_of_mission(id) {
            let (order, external_id) = (record.order().id(), record.external_id().to_owned());
            self.report_held(&external_id, order, cause, at);
        }
        Ok(IdEntered {
            robot,
            repeated: false,
            went_on: goes,
        })
    }

    /// Stands one alarm per order whose robot has a payload read to be another than
    /// the order's, or one nobody could read, and clears it once that payload is off
    /// the robot or the order has ended.
    pub(super) fn signal_payload_identities(&mut self) {
        let mut wrong: BTreeMap<(&'static str, String), BTreeMap<String, String>> = BTreeMap::new();
        for record in self.orders.records() {
            if record.order().state().is_terminal() {
                continue;
            }
            for mission in record.missions() {
                let read = self
                    .missions
                    .of_id(*mission)
                    .filter(|m| !m.state().is_terminal() && !m.scans().is_empty());
                if read.is_none() {
                    continue;
                }
                let robot = match self.held.get(mission) {
                    Some(hold) => {
                        (hold.judgement != PayloadJudgement::Absent).then_some(hold.robot)
                    }
                    None => self.may_carry(*mission).map(|(robot, _)| robot),
                };
                let Some(robot) = robot else {
                    continue;
                };
                let order = record.order().id().as_uuid();
                let Some(identity) = self.payload_identity(order) else {
                    continue;
                };
                let code = match identity.state {
                    Some(HostIdentityState::Mismatch) => PAYLOAD_ID_MISMATCH_CODE,
                    Some(HostIdentityState::Unreadable) => PAYLOAD_ID_UNREAD_CODE,
                    _ => continue,
                };
                let params = alarm_params([
                    ("order", record.external_id().to_owned()),
                    ("robot", robot.to_string()),
                    ("expected", identity.expected.unwrap_or_default()),
                    ("read", identity.scanned.unwrap_or_default()),
                ]);
                wrong.insert((code, record.order().id().to_string()), params);
            }
        }
        let stale: Vec<(String, String)> = self
            .alarms
            .active_alarms()
            .filter(|a| {
                let code = a.code.as_str();
                code == PAYLOAD_ID_MISMATCH_CODE || code == PAYLOAD_ID_UNREAD_CODE
            })
            .filter(|a| {
                !wrong
                    .keys()
                    .any(|(code, source)| a.code.as_str() == *code && a.source == *source)
            })
            .map(|a| (a.code.to_string(), a.source.clone()))
            .collect();
        for (code, source) in stale {
            self.stand_alarm(&code, &source, None);
        }
        let now = self.clock.sim_time_ms();
        for ((code, source), params) in wrong {
            let order = params.get("order").cloned().unwrap_or_default();
            let message = if code == PAYLOAD_ID_MISMATCH_CODE {
                format!("The robot of order {order} carries another payload than the order names")
            } else {
                format!("The identifier of the payload of order {order} could not be read")
            };
            let alarm = Alarm::new(code, AlarmGrade::Warning, message, &source, now)
                .with_params(params)
                .with_recovery(AlarmRecovery::Auto);
            self.stand_alarm(code, &source, Some(alarm));
        }
    }

    /// Tells the upstream of an order still open how it stands, now that a reading
    /// came: held where it is held and the site has the upstream hear of holds,
    /// under way otherwise.
    fn report_scan(&mut self, order_id: OrderId) {
        let Some(record) = self.orders.record(order_id) else {
            return;
        };
        if record.order().state().is_terminal() {
            return;
        }
        let external_id = record.external_id().to_owned();
        let notify = self.site.exception_report == ExceptionReport::Notify;
        let hold = record.missions().iter().find_map(|m| self.held.get(m));
        match hold.filter(|_| notify).map(|h| (h.cause, h.located())) {
            Some((cause, at)) => self.report_held(&external_id, order_id, cause, at),
            None => {
                self.report_upstream(&external_id, order_id, HostOrderState::Processing, None);
            }
        }
    }

    /// Which payload `order_id` names and which one is aboard by the latest reading,
    /// or by the person who said where that failed; `None` for an order that names
    /// none and of which none was read.
    pub(super) fn payload_identity(&self, order_id: Uuid) -> Option<HostPayloadIdentity> {
        let record = self.orders.record(OrderId::from_uuid(order_id))?;
        let expected = record.order().spec().payload_id.clone();
        let read = record
            .missions()
            .iter()
            .filter_map(|id| self.missions.of_id(*id))
            .filter_map(latest_reading)
            .max_by_key(|(scan, ..)| scan.at_ms);
        let Some((_, scanned, said)) = read else {
            return expected.map(|expected| HostPayloadIdentity {
                expected: Some(expected),
                scanned: None,
                state: Some(HostIdentityState::NotScanned),
            });
        };
        let scanned = scanned.map(str::to_owned);
        let state = match (&expected, &scanned) {
            (_, None) => Some(HostIdentityState::Unreadable),
            (Some(expected), Some(scanned)) if expected != scanned => {
                Some(HostIdentityState::Mismatch)
            }
            _ if said => Some(HostIdentityState::PersonConfirmed),
            (Some(_), Some(_)) => Some(HostIdentityState::Match),
            (None, Some(_)) => None,
        };
        Some(HostPayloadIdentity {
            expected,
            scanned,
            state,
        })
    }
}

#[cfg(test)]
mod stop_tests;
#[cfg(test)]
mod tests;
