//! What a pick is asked to read of the payload it takes on, and what becomes of the
//! reading: kept once on its mission, compared with the id the order names and told
//! to the upstream. It changes nothing of how the order goes on. See ADR-115.

use probe_fleet_interface::handover::features::PAYLOAD_SCAN;
use probe_fleet_interface::{ScanRequest, TaskSpec};
use probe_host_interface::{HostIdentityState, HostPayloadIdentity};

use super::{ExceptionReport, FleetCore, HostOrderState, OrderId, RobotInput, Uuid};
use crate::ids::TaskId;
use crate::mission::{Mission, TaskScan};
use crate::order::StepKind;

/// How many readings a robot makes of an identifier before it gives up.
const SCAN_TRIES: u8 = 3;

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
            let order = self.orders.record_of_mission(mission);
            if let Some(order) = order.map(|record| record.order().id()) {
                self.report_scan(order);
            }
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

    /// Which payload `order_id` names and which one was read, the latest reading;
    /// `None` for an order that names none and of which none was read.
    pub(super) fn payload_identity(&self, order_id: Uuid) -> Option<HostPayloadIdentity> {
        let record = self.orders.record(OrderId::from_uuid(order_id))?;
        let expected = record.order().spec().payload_id.clone();
        let read = record
            .missions()
            .iter()
            .filter_map(|id| self.missions.of_id(*id))
            .flat_map(Mission::scans)
            .max_by_key(|scan| scan.at_ms);
        let Some(read) = read else {
            return expected.map(|expected| HostPayloadIdentity {
                expected: Some(expected),
                scanned: None,
                state: Some(HostIdentityState::NotScanned),
            });
        };
        let scanned = read.report.id.clone();
        let state = match (&expected, &scanned) {
            (_, None) => Some(HostIdentityState::Unreadable),
            (Some(expected), Some(scanned)) if expected == scanned => {
                Some(HostIdentityState::Match)
            }
            (Some(_), Some(_)) => Some(HostIdentityState::Mismatch),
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
mod tests;
