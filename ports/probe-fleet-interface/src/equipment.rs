//! Working an equipment port: what a dispatch hands the robot, and how a
//! handshake that failed is reported back.
//!
//! The robot never reaches the Solution's data, so a task at a port carries all
//! of it, resolved by the Fleet: where to dock, which protocol to run with the
//! port's timeouts applied, the port's radio address and how often to start
//! over. See ADR-085.

use probe_world::protocol::PinnedProtocol;
use serde::{Deserialize, Serialize};

/// Which way the payload moves, from the robot's side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransferDirection {
    /// The robot takes the payload from the equipment (a pick).
    Receive,
    /// The robot hands the payload to the equipment (a drop).
    Deliver,
}

/// A port's position and the way it faces, in the map frame: metres and
/// radians. `theta` points from the port toward the side robots come in from;
/// the robot works out its own docking pose from it and the side its transfer
/// device is on. See ADR-089.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DockPose {
    pub x: f64,
    pub y: f64,
    pub theta: f64,
}

/// How far the docked robot may stand from [`DockPose`] and still transfer.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DockTolerance {
    /// Distance from the goal position, in metres.
    pub position_m: f64,
    /// Heading difference from the goal, in radians.
    pub heading_rad: f64,
}

/// A task's work at an equipment port, resolved for the robot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EquipmentStep {
    /// The equipment instance's placement id in the world.
    pub equipment_id: String,
    /// The port's id within the equipment.
    pub port: String,
    /// The route node the robot stands on to work the port. Docking starts and
    /// undocking ends here, and a retry starts over from here.
    pub contact_node: String,
    /// Where the port sits in its node's stack, low to high. `None` when the
    /// node carries a single port.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<i32>,
    /// Where the port is and which way it faces.
    pub dock_pose: DockPose,
    /// The port's own docking tolerance. `None` = the robot model's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dock_tolerance: Option<DockTolerance>,
    /// Which way the payload moves. `None` when the work moves no payload: a
    /// charger. What the robot does there is the task's kind and the protocol's
    /// stage actions; this block holds nothing particular to charging.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<TransferDirection>,
    /// The handshake the robot runs, with the port's stage timeout overrides
    /// already written into the body. `digest` stays the pinned body's, so it
    /// names the version rather than this copy.
    ///
    /// `None` when the robot runs no handshake here: the port has no protocol,
    /// or the Fleet runs it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protocol: Option<PinnedProtocol>,
    /// The port's PIO radio address. `None` for an infrared port.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comm_id: Option<String>,
    /// How many times a failure before the transfer may start over. 0 = never.
    #[serde(default)]
    pub retries: u8,
    /// The port's height above its equipment's base, in mm: where the transfer
    /// device meets the equipment. `None` = never measured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height_mm: Option<i32>,
}

/// Where a handshake stood when it failed, measured by the payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransferPhase {
    /// Both material sensors still read as they did at the start.
    Before,
    /// The payload had started to move.
    During,
    /// The payload had arrived.
    After,
}

/// Why a handshake failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HandshakeCause {
    /// A stage timed out with every equipment line off.
    NoSignal,
    /// A stage timed out while the equipment was signalling, but not the answer.
    EquipmentDelay,
    /// The robot docked outside its tolerance.
    PoseTolerance,
    /// The equipment raised its error line.
    Interlock,
    /// The robot could not carry out a drive or its transfer device.
    RobotAction,
    /// The equipment asked to move the payload the other way than the task.
    DirectionMismatch,
    /// People moved the robot off the charger while its contacts touched.
    MovedOff,
}

/// Who holds the payload after the failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PayloadHolder {
    Robot,
    Equipment,
    /// The sensors do not say, or disagree.
    Unknown,
}

/// A failed handshake, reported with the task's failure so the Fleet can decide
/// what happens to the payload. See ADR-085.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandshakeFailure {
    pub phase: TransferPhase,
    /// The stage that failed, from 0. A branch's stages are numbered on after
    /// the shared ones.
    pub stage: u32,
    /// The key of the branch the equipment picked. `None` on a one-way protocol
    /// or before a branch was picked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// `None` when the robot named a cause this side does not know: a newer
    /// contract. What happens to the payload does not depend on it.
    pub cause: Option<HandshakeCause>,
    pub retries_used: u8,
    pub payload: PayloadHolder,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{RobotRunState, RobotStateUpdated, RobotTaskEvent};
    use crate::types::TaskSpec;
    use uuid::Uuid;

    /// Reports and dispatches written before these fields existed still read,
    /// and the new fields survive a round trip.
    #[test]
    fn the_equipment_fields_are_optional_on_the_wire() {
        let id = Uuid::nil();
        let old: RobotTaskEvent = serde_json::from_value(serde_json::json!({
            "TaskFailed": {"robot_id": id, "task_id": id, "error": "cancelled"}
        }))
        .unwrap();
        assert!(matches!(
            old,
            RobotTaskEvent::TaskFailed {
                handshake: None,
                ..
            }
        ));

        let failed = RobotTaskEvent::TaskFailed {
            robot_id: id,
            task_id: id,
            error: "handshake".to_owned(),
            handshake: Some(HandshakeFailure {
                phase: TransferPhase::Before,
                stage: 4,
                branch: Some("transfer".to_owned()),
                cause: Some(HandshakeCause::DirectionMismatch),
                retries_used: 0,
                payload: PayloadHolder::Equipment,
            }),
            attempt: 0,
        };
        let json = serde_json::to_value(&failed).unwrap();
        assert_eq!(
            json["TaskFailed"]["handshake"]["cause"],
            "direction_mismatch"
        );
        assert_eq!(
            serde_json::from_value::<RobotTaskEvent>(json).unwrap(),
            failed
        );

        let task = TaskSpec::new(id, "pick").with_equipment(EquipmentStep {
            equipment_id: "eq-7".to_owned(),
            port: "out-1".to_owned(),
            contact_node: "n-12".to_owned(),
            level: None,
            dock_pose: DockPose {
                x: 1.0,
                y: 2.0,
                theta: 0.0,
            },
            dock_tolerance: None,
            direction: Some(TransferDirection::Receive),
            protocol: None,
            comm_id: None,
            retries: 0,
            height_mm: None,
        });
        let json = serde_json::to_value(&task).unwrap();
        assert_eq!(json["equipment"]["direction"], "receive");
        assert_eq!(serde_json::from_value::<TaskSpec>(json).unwrap(), task);
        assert!(
            serde_json::to_value(TaskSpec::new(id, "move"))
                .unwrap()
                .get("equipment")
                .is_none()
        );

        let mut state = RobotStateUpdated::new(id, 0.0, 0.0, 0.0, RobotRunState::Idle);
        assert!(serde_json::to_value(&state).unwrap().get("load").is_none());
        state.load = Some(true);
        let json = serde_json::to_value(&state).unwrap();
        assert_eq!(
            serde_json::from_value::<RobotStateUpdated>(json).unwrap(),
            state
        );
    }
}
