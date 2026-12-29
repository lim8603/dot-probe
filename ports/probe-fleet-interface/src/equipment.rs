//! Working an equipment port: what a dispatch hands the robot, and how a
//! handshake that failed is reported back.
//!
//! The robot never reaches the Solution's data, so a task at a port carries all
//! of it, resolved by the Fleet: which contact node to dock at, where the port
//! sits from there, which protocol to run with the port's timeouts applied, the
//! port's radio address and how often to start over. The way into the dock is
//! not here: it is the entry link of the layout the robot already holds. See
//! ADR-085 and ADR-094.

use probe_world::protocol::PinnedProtocol;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Which way the payload moves, from the robot's side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransferDirection {
    /// The robot takes the payload from the equipment (a pick).
    Receive,
    /// The robot hands the payload to the equipment (a drop).
    Deliver,
}

/// How far a robot stopped on the contact node may stand from it and still
/// transfer. See ADR-094.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DockTolerance {
    /// Distance from the goal position, in metres.
    pub position_m: f64,
    /// Heading difference from the goal, in radians.
    pub heading_rad: f64,
}

/// Where a port sits from its contact node, in millimetres: `x` into the dock
/// along the entry link's arrival direction, `y` to its left, `z` up from the
/// floor at the contact node to the port's load surface. The levels of a rack
/// share a contact node and differ in `z`. See ADR-094.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContactOffset {
    pub x_mm: i32,
    pub y_mm: i32,
    pub z_mm: i32,
}

/// Why a robot refuses a task at a port, or the drive away from one, before it moves.
///
/// The first three name a dock the robot cannot work in. The Fleet keeps a robot from
/// such a port before it assigns one, so it names its holds the same way. The others say
/// how the robot stands with its payload, and the Fleet tells by them what a person has to
/// see to. Robots in the field send these very words, so none of them changes. See ADR-094.
pub mod dock_refusal {
    /// The layout has no entry link into the contact node, or no link back out
    /// of it to the entry node.
    pub const NO_DOCK_LINKS: &str =
        "equipment: the layout has no entry link into the contact node or no link back out";
    /// The robot's kinematics cannot hold the heading the entry link or the
    /// link back out asks for. Another robot model may.
    pub const CANNOT_DRIVE_ENTRY: &str =
        "equipment: this robot cannot drive the entry link or the link back out as drawn";
    /// The robot could drive the entry link, but then no transfer side of it
    /// faces into the dock. The link's heading is what to redraw.
    pub const TRANSFER_SIDE_AWAY: &str = "equipment: driving the entry link as drawn turns no transfer side of this robot into the dock";
    /// The robot stays in the dock it stands in: its transfer device moves, or cannot be
    /// told to stand still.
    pub const DEVICE_MOVES: &str =
        "equipment: the transfer device is not at rest, so the robot stays in the dock";
    /// The robot stays in the dock it stands in: its fork may touch the payload or the port.
    pub const LIFT_BETWEEN: &str = "equipment: the fork is not known to stand at one of its heights at the port, so the robot stays in the dock until a person drives it out";
    /// The robot stays in the dock it stands in: its payload may hang between it and the
    /// port.
    pub const PAYLOAD_BETWEEN: &str = "equipment: the payload may hang between the robot and the port, as their sensors do not both say where it is, so the robot stays in the dock until a person drives it out";
    /// The robot is told to take a payload on, and its load sensor reads one aboard.
    pub const ALREADY_CARRYING: &str = "load: the robot already carries a payload";
    /// The robot is told to put a payload down, and its load sensor reads none aboard.
    pub const NOTHING_TO_HAND_OVER: &str = "load: the robot carries no payload to hand over";
}

/// A task's work at an equipment port, resolved for the robot.
///
/// A drive whose last node is a contact node carries the work waiting there
/// too, so a robot knows before it arrives whether to stop at the entry node
/// for the handshake. See ADR-094.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EquipmentStep {
    /// The equipment instance's placement id in the world.
    pub equipment_id: String,
    /// The port's id within the equipment.
    pub port: String,
    /// The route node inside the dock the robot stands on to work the port. The
    /// node before it on the route is the entry node: the handshake starts
    /// there, undocking ends there and a retry starts over from there.
    pub contact_node: String,
    /// Where the port sits in its node's stack, low to high. `None` when the
    /// node carries a single port.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<i32>,
    /// Where the port sits from the contact node. `None` = never measured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact_offset: Option<ContactOffset>,
    /// The port's own tolerance for stopping on the contact node. `None` = the
    /// robot model's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dock_tolerance: Option<DockTolerance>,
    /// Which way the payload moves. `None` when the work moves no payload: a
    /// charger. What the robot does there is the task's kind and the protocol's
    /// stage actions; this block holds nothing particular to charging.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<TransferDirection>,
    /// The handshake the robot runs, with the port's stage timeout overrides
    /// and pause limit already written into the body. `digest` stays the pinned body's, so it
    /// names the version rather than this copy.
    ///
    /// `None` when the robot runs no handshake here: the port has no protocol,
    /// or the Fleet runs it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protocol: Option<PinnedProtocol>,
    /// The port's PIO radio address. `None` for an infrared port and for one
    /// that trades no signals.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comm_id: Option<String>,
    /// How many times a failure before the transfer may start over. 0 = never.
    #[serde(default)]
    pub retries: u8,
    /// The slot of the robot's payload deck the payload goes into or comes out
    /// of, as the robot model names it. `None` = the fleet names none, and the
    /// robot uses its one slot. See ADR-114.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<String>,
    /// A person found the payload stuck between the robot and the equipment, and has the
    /// robot, docked there since, finish moving it from where it is. Set only at a port
    /// whose protocol takes that up
    /// ([`finish_midway`](probe_world::ProtocolBody::finish_midway)), for a robot that
    /// says it can ([`TRANSFER_MIDWAY`](crate::handover::features::TRANSFER_MIDWAY)).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub midway: bool,
    /// The task before left the robot docked at this port, and the robot starts from there:
    /// it does not drive out and in again, and runs the protocol from its first stage. Set
    /// only on a route that is the contact node alone, at a port whose protocol takes the
    /// next transfer up so ([`follow_on`](probe_world::ProtocolBody::follow_on)), for a
    /// robot that says it can
    /// ([`TRANSFER_STAY_DOCKED`](crate::handover::features::TRANSFER_STAY_DOCKED)). The robot
    /// refuses the task with another node on its route, or standing off the contact node by
    /// more than its docking tolerance: the node's arrival radius is far wider than a
    /// transfer allows. `false` = a robot found in the dock comes out first.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub already_docked: bool,
}

impl EquipmentStep {
    /// Whether the robot and the equipment trade signals here, so a transfer that ended well
    /// is one both agreed on. A port without them has a protocol for its stages all the same.
    #[must_use]
    pub fn trades_signals(&self) -> bool {
        let protocol = self.protocol.as_ref();
        protocol.is_some_and(|protocol| protocol.medium != "NONE")
    }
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
    /// The lift stood short of the height to work the port at.
    LiftHeight,
    /// The robot's sensors found no payload to pick, before it was lifted.
    PayloadAbsent,
    /// The robot's sensors found the place to drop on taken, before the drop.
    PlaceOccupied,
    /// After the transfer, the robot's payload sensor says otherwise than the
    /// order: a pick left it empty, or a drop left the payload on it.
    LoadMismatch,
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

/// A door on a task's route, resolved for the robot. See ADR-102.
///
/// The robot runs the protocol's stages before its pass standing on `before`,
/// drives the route from `before` to `after` with its lines held up through
/// the door, and runs the stages after the pass standing on `after`. The pass
/// is where the task's route runs straight from `before` to `after`; a route's
/// passes come in route order, each past the one before it. A door node the
/// route meets elsewhere is no pass: a route that starts on the link beside a
/// door may come back over its node first. A robot drops its lines only on
/// these two nodes: dropped inside, the door would close on it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DoorPass {
    /// The door's placement id in the world.
    pub equipment_id: String,
    /// The door's port on the side the robot comes from.
    pub port: String,
    /// The route node in front of the door, where the robot asks it open.
    pub before: String,
    /// The route node past the door and clear of its sweep, where the robot
    /// asks it closed.
    pub after: String,
    /// The door's protocol, with the port's stage timeout overrides and pause
    /// limit written in,
    /// as [`EquipmentStep::protocol`].
    pub protocol: PinnedProtocol,
    /// The port's PIO radio address. `None` for an infrared door.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comm_id: Option<String>,
    /// How many times a failure in front of the door may start over. 0 = never.
    #[serde(default)]
    pub retries: u8,
}

/// Where the robot stood at a door when its run there failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DoorPlace {
    /// In front of the door: the robot has not entered it.
    Before,
    /// In the door: the robot stands still with its lines held up, so the door
    /// stays open over it.
    Inside,
    /// Past the door. A door that will not close is no failure of the task
    /// ([`DoorLeftOpen`]); a task that ends here for another reason names the
    /// door it was closing.
    After,
}

/// A failed run at a door, reported with the task's failure. See ADR-102.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoorFailure {
    pub equipment_id: String,
    /// The stage that failed, from 0.
    pub stage: u32,
    pub place: DoorPlace,
    /// `None` when the robot named a cause this side does not know: a newer
    /// contract.
    pub cause: Option<HandshakeCause>,
    pub retries_used: u8,
}

/// A door the robot drove through and could not get closed behind it.
///
/// Not a failure of the task: the robot is past the door and drives on, and a
/// door that stays open is the door's fault, which the fleet raises against
/// the door. A robot carries one on its next state frame only. See ADR-102.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoorLeftOpen {
    pub task_id: Uuid,
    pub equipment_id: String,
    /// The closing stage that failed, from 0.
    pub stage: u32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{RobotRunState, RobotStateUpdated, RobotTaskEvent};
    use crate::types::TaskSpec;
    use uuid::Uuid;

    /// The Fleet knows these refusals by their words, which robots in the field send.
    #[test]
    fn the_refusals_the_fleet_reads_keep_their_words() {
        assert_eq!(
            [
                dock_refusal::DEVICE_MOVES,
                dock_refusal::LIFT_BETWEEN,
                dock_refusal::PAYLOAD_BETWEEN,
                dock_refusal::ALREADY_CARRYING,
                dock_refusal::NOTHING_TO_HAND_OVER,
            ],
            [
                "equipment: the transfer device is not at rest, so the robot stays in the dock",
                "equipment: the fork is not known to stand at one of its heights at the port, \
                 so the robot stays in the dock until a person drives it out",
                "equipment: the payload may hang between the robot and the port, as their \
                 sensors do not both say where it is, so the robot stays in the dock until a \
                 person drives it out",
                "load: the robot already carries a payload",
                "load: the robot carries no payload to hand over",
            ]
        );
    }

    /// The equipment fields survive a round trip.
    #[test]
    fn the_equipment_fields_survive_a_round_trip() {
        let id = Uuid::nil();
        let failed = RobotTaskEvent::TaskFailed {
            door: None,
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
            slot: None,
            midway: false,
            already_docked: false,
            equipment_id: "eq-7".to_owned(),
            port: "out-1".to_owned(),
            contact_node: "n-12".to_owned(),
            level: None,
            contact_offset: None,
            dock_tolerance: None,
            direction: Some(TransferDirection::Receive),
            protocol: None,
            comm_id: None,
            retries: 0,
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
