//! The equipment half of the conduit contract, both ways: the fleet writes a
//! port's work into a dispatch and reads a failed handshake back; the robot reads
//! the dispatch and writes the failure. See ADR-085.
//!
//! A robot that cannot read an equipment block refuses the task rather than
//! guess at it: a wrong direction or a lost protocol body would send it into the
//! equipment with the wrong expectation. A fleet that cannot read a failure
//! report reads it at its most careful: an unreadable phase as during the
//! transfer, an unreadable payload holder as unknown.

use probe_fleet_interface::equipment::{
    ContactOffset, DockPose, DockTolerance, EquipmentStep, HandshakeCause, HandshakeFailure,
    PayloadHolder, TransferDirection, TransferPhase,
};
use probe_world::protocol::{PinnedProtocol, ProtocolBody};

use crate::pb;

/// The wire form of a task's work at a port.
#[must_use]
pub fn equipment_to_pb(step: &EquipmentStep) -> pb::EquipmentStep {
    pb::EquipmentStep {
        equipment_id: step.equipment_id.clone(),
        port: step.port.clone(),
        contact_node: step.contact_node.clone(),
        level: step.level,
        dock_pose: step.dock_pose.map(|p| pb::DockPose {
            x: p.x,
            y: p.y,
            theta: p.theta,
        }),
        dock_tolerance: step.dock_tolerance.map(|t| pb::DockTolerance {
            position_m: t.position_m,
            heading_rad: t.heading_rad,
        }),
        direction: match step.direction {
            Some(TransferDirection::Receive) => pb::TransferDirection::Receive,
            Some(TransferDirection::Deliver) => pb::TransferDirection::Deliver,
            None => pb::TransferDirection::None,
        }
        .into(),
        protocol: step.protocol.as_ref().map(|p| pb::ResolvedProtocol {
            id: p.id.clone(),
            version: p.version,
            digest: p.digest.clone(),
            medium: p.medium.clone(),
            active_low: p.active_low,
            // An empty body cannot be read back, so a robot refuses the task
            // rather than run a handshake it was not given.
            body: serde_json::to_string(&p.body).unwrap_or_default(),
        }),
        comm_id: step.comm_id.clone().unwrap_or_default(),
        retries: u32::from(step.retries),
        height_mm: step.height_mm,
        contact_offset: step.contact_offset.map(|o| pb::ContactOffset {
            x_mm: o.x_mm,
            y_mm: o.y_mm,
            z_mm: o.z_mm,
        }),
    }
}

/// A robot's reading of a dispatch's work at a port.
///
/// # Errors
/// Why the block cannot be run: an unreadable direction, more retries than the
/// contract allows, or a protocol body that does not parse. A block without a
/// docking goal is read: the dock is the layout's entry link. See ADR-094.
pub fn equipment_from_pb(step: &pb::EquipmentStep) -> Result<EquipmentStep, String> {
    let direction = match pb::TransferDirection::try_from(step.direction) {
        Ok(pb::TransferDirection::Receive) => Some(TransferDirection::Receive),
        Ok(pb::TransferDirection::Deliver) => Some(TransferDirection::Deliver),
        Ok(pb::TransferDirection::None) => None,
        Ok(pb::TransferDirection::Unspecified) | Err(_) => {
            return Err("equipment.direction: which way the payload moves is not given".to_owned());
        }
    };
    let retries = u8::try_from(step.retries)
        .map_err(|_| format!("equipment.retries: {} is more than 255", step.retries))?;
    let protocol = step
        .protocol
        .as_ref()
        .map(|p| {
            let body: ProtocolBody = serde_json::from_str(&p.body)
                .map_err(|e| format!("equipment.protocol.body: {e}"))?;
            Ok::<_, String>(PinnedProtocol {
                id: p.id.clone(),
                version: p.version,
                medium: p.medium.clone(),
                active_low: p.active_low,
                body,
                digest: p.digest.clone(),
            })
        })
        .transpose()?;
    Ok(EquipmentStep {
        equipment_id: step.equipment_id.clone(),
        port: step.port.clone(),
        contact_node: step.contact_node.clone(),
        level: step.level,
        dock_pose: step.dock_pose.as_ref().map(|p| DockPose {
            x: p.x,
            y: p.y,
            theta: p.theta,
        }),
        contact_offset: step.contact_offset.as_ref().map(|o| ContactOffset {
            x_mm: o.x_mm,
            y_mm: o.y_mm,
            z_mm: o.z_mm,
        }),
        dock_tolerance: step.dock_tolerance.map(|t| DockTolerance {
            position_m: t.position_m,
            heading_rad: t.heading_rad,
        }),
        direction,
        protocol,
        comm_id: (!step.comm_id.is_empty()).then(|| step.comm_id.clone()),
        retries,
        height_mm: step.height_mm,
    })
}

/// Why a robot refuses `request`, if its equipment block cannot be run.
pub(crate) fn unreadable_equipment(request: &pb::DispatchRequest) -> Option<String> {
    request
        .equipment
        .as_ref()
        .and_then(|step| equipment_from_pb(step).err())
}

/// The wire form of a failed handshake, as a robot reports it.
#[must_use]
pub fn handshake_to_pb(failure: &HandshakeFailure) -> pb::HandshakeFailure {
    pb::HandshakeFailure {
        phase: match failure.phase {
            TransferPhase::Before => pb::TransferPhase::Before,
            TransferPhase::During => pb::TransferPhase::During,
            TransferPhase::After => pb::TransferPhase::After,
        }
        .into(),
        stage: failure.stage,
        branch: failure.branch.clone().unwrap_or_default(),
        cause: failure
            .cause
            .map_or(pb::HandshakeCause::Unspecified, |cause| match cause {
                HandshakeCause::NoSignal => pb::HandshakeCause::NoSignal,
                HandshakeCause::EquipmentDelay => pb::HandshakeCause::EquipmentDelay,
                HandshakeCause::PoseTolerance => pb::HandshakeCause::PoseTolerance,
                HandshakeCause::Interlock => pb::HandshakeCause::Interlock,
                HandshakeCause::RobotAction => pb::HandshakeCause::RobotAction,
                HandshakeCause::LiftHeight => pb::HandshakeCause::LiftHeight,
                HandshakeCause::PayloadAbsent => pb::HandshakeCause::PayloadAbsent,
                HandshakeCause::PlaceOccupied => pb::HandshakeCause::PlaceOccupied,
                HandshakeCause::LoadMismatch => pb::HandshakeCause::LoadMismatch,
                HandshakeCause::DirectionMismatch => pb::HandshakeCause::DirectionMismatch,
                HandshakeCause::MovedOff => pb::HandshakeCause::MovedOff,
            })
            .into(),
        retries_used: u32::from(failure.retries_used),
        payload: match failure.payload {
            PayloadHolder::Robot => pb::PayloadHolder::Robot,
            PayloadHolder::Equipment => pb::PayloadHolder::Equipment,
            PayloadHolder::Unknown => pb::PayloadHolder::Unknown,
        }
        .into(),
    }
}

/// The fleet's reading of a robot's failed handshake.
pub(crate) fn handshake_from_pb(failure: &pb::HandshakeFailure) -> HandshakeFailure {
    HandshakeFailure {
        phase: match pb::TransferPhase::try_from(failure.phase) {
            Ok(pb::TransferPhase::Before) => TransferPhase::Before,
            Ok(pb::TransferPhase::After) => TransferPhase::After,
            Ok(pb::TransferPhase::During | pb::TransferPhase::Unspecified) | Err(_) => {
                TransferPhase::During
            }
        },
        stage: failure.stage,
        branch: (!failure.branch.is_empty()).then(|| failure.branch.clone()),
        cause: match pb::HandshakeCause::try_from(failure.cause) {
            Ok(pb::HandshakeCause::NoSignal) => Some(HandshakeCause::NoSignal),
            Ok(pb::HandshakeCause::EquipmentDelay) => Some(HandshakeCause::EquipmentDelay),
            Ok(pb::HandshakeCause::PoseTolerance) => Some(HandshakeCause::PoseTolerance),
            Ok(pb::HandshakeCause::Interlock) => Some(HandshakeCause::Interlock),
            Ok(pb::HandshakeCause::RobotAction) => Some(HandshakeCause::RobotAction),
            Ok(pb::HandshakeCause::LiftHeight) => Some(HandshakeCause::LiftHeight),
            Ok(pb::HandshakeCause::PayloadAbsent) => Some(HandshakeCause::PayloadAbsent),
            Ok(pb::HandshakeCause::PlaceOccupied) => Some(HandshakeCause::PlaceOccupied),
            Ok(pb::HandshakeCause::LoadMismatch) => Some(HandshakeCause::LoadMismatch),
            Ok(pb::HandshakeCause::DirectionMismatch) => Some(HandshakeCause::DirectionMismatch),
            Ok(pb::HandshakeCause::MovedOff) => Some(HandshakeCause::MovedOff),
            Ok(pb::HandshakeCause::Unspecified) | Err(_) => None,
        },
        retries_used: u8::try_from(failure.retries_used).unwrap_or(u8::MAX),
        payload: match pb::PayloadHolder::try_from(failure.payload) {
            Ok(pb::PayloadHolder::Robot) => PayloadHolder::Robot,
            Ok(pb::PayloadHolder::Equipment) => PayloadHolder::Equipment,
            Ok(pb::PayloadHolder::Unknown) | Err(_) => PayloadHolder::Unknown,
        },
    }
}

/// The wire form of the robot's own load sensor.
#[must_use]
pub fn load_to_pb(load: Option<bool>) -> pb::LoadSense {
    match load {
        Some(true) => pb::LoadSense::Present,
        Some(false) => pb::LoadSense::Absent,
        None => pb::LoadSense::Unknown,
    }
}

/// The fleet's reading of the robot's own load sensor.
pub(crate) fn load_from_pb(load: i32) -> Option<bool> {
    match pb::LoadSense::try_from(load) {
        Ok(pb::LoadSense::Present) => Some(true),
        Ok(pb::LoadSense::Absent) => Some(false),
        Ok(pb::LoadSense::Unknown) | Err(_) => None,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use prost::Message;

    /// The seeded standard bidirectional body: it names roles, `expect_off`,
    /// actions and branches, so a round trip of it covers every part of a body.
    fn bidirectional() -> PinnedProtocol {
        let seed = include_str!(
            "../../../../../servers/solution/migrations/0099_standard_protocols_v2.sql"
        );
        let body = seed.split("$j$").skip(1).step_by(2).nth(2).unwrap();
        let body: ProtocolBody = serde_json::from_str(body).unwrap();
        assert!(!body.branches.is_empty());
        PinnedProtocol::new("p-1".to_owned(), 2, "RF".to_owned(), false, body)
    }

    /// A port step carrying every optional part, for the transport tests too.
    pub(crate) fn step() -> EquipmentStep {
        EquipmentStep {
            equipment_id: "eq-7".to_owned(),
            port: "out-1".to_owned(),
            contact_node: "n-12".to_owned(),
            level: Some(2),
            dock_pose: Some(DockPose {
                x: 12.5,
                y: -3.25,
                theta: 1.5,
            }),
            contact_offset: Some(ContactOffset {
                x_mm: 0,
                y_mm: -40,
                z_mm: 1_250,
            }),
            dock_tolerance: Some(DockTolerance {
                position_m: 0.02,
                heading_rad: 0.01,
            }),
            direction: Some(TransferDirection::Receive),
            protocol: Some(bidirectional()),
            comm_id: Some("RF-0042".to_owned()),
            retries: 1,
            height_mm: Some(850),
        }
    }

    /// What the fleet writes is what the robot reads, through the bytes on the
    /// wire, so the robot can hand the protocol straight to its executor.
    #[test]
    fn an_equipment_step_survives_the_wire() {
        let wire = equipment_to_pb(&step()).encode_to_vec();
        let read = equipment_from_pb(&pb::EquipmentStep::decode(wire.as_slice()).unwrap());
        assert_eq!(read, Ok(step()));

        // Neither the retired docking goal nor an offset: read, since the dock is
        // the layout's entry link.
        let bare = EquipmentStep {
            level: None,
            dock_pose: None,
            contact_offset: None,
            dock_tolerance: None,
            direction: Some(TransferDirection::Deliver),
            protocol: None,
            comm_id: None,
            retries: 0,
            height_mm: None,
            ..step()
        };
        assert_eq!(equipment_from_pb(&equipment_to_pb(&bare)), Ok(bare));

        let charger = EquipmentStep {
            direction: None,
            ..step()
        };
        let wire = equipment_to_pb(&charger);
        assert_eq!(wire.direction, pb::TransferDirection::None as i32);
        assert_eq!(equipment_from_pb(&wire), Ok(charger));
    }

    /// A block the robot cannot run is refused with the reason, not guessed at.
    #[test]
    fn a_robot_refuses_an_equipment_step_it_cannot_run() {
        let refusal = |edit: fn(&mut pb::EquipmentStep)| {
            let mut wire = equipment_to_pb(&step());
            edit(&mut wire);
            equipment_from_pb(&wire).unwrap_err()
        };
        assert!(refusal(|s| s.direction = 0).starts_with("equipment.direction"));
        assert!(refusal(|s| s.direction = 9).starts_with("equipment.direction"));
        assert!(refusal(|s| s.retries = 256).starts_with("equipment.retries"));
        assert!(
            refusal(|s| s.protocol.as_mut().unwrap().body.clear())
                .starts_with("equipment.protocol.body")
        );

        let request = pb::DispatchRequest {
            equipment: Some(pb::EquipmentStep {
                direction: 0,
                ..equipment_to_pb(&step())
            }),
            ..pb::DispatchRequest::default()
        };
        assert!(unreadable_equipment(&request).is_some());
        assert!(unreadable_equipment(&pb::DispatchRequest::default()).is_none());
    }

    /// Every cause and phase a robot reports reaches the fleet as it was sent.
    #[test]
    fn a_handshake_failure_survives_the_wire() {
        use HandshakeCause::{
            DirectionMismatch, EquipmentDelay, Interlock, LiftHeight, LoadMismatch, MovedOff,
            NoSignal, PayloadAbsent, PlaceOccupied, PoseTolerance, RobotAction,
        };
        let causes = [
            NoSignal,
            EquipmentDelay,
            PoseTolerance,
            Interlock,
            RobotAction,
            DirectionMismatch,
            MovedOff,
            LiftHeight,
            PayloadAbsent,
            PlaceOccupied,
            LoadMismatch,
        ];
        let phases = [
            TransferPhase::Before,
            TransferPhase::During,
            TransferPhase::After,
        ];
        let holders = [
            PayloadHolder::Robot,
            PayloadHolder::Equipment,
            PayloadHolder::Unknown,
        ];
        for (i, cause) in causes.into_iter().enumerate() {
            let failure = HandshakeFailure {
                phase: phases[i % 3],
                stage: u32::try_from(i).unwrap() + 3,
                branch: (i % 2 == 0).then(|| "transfer".to_owned()),
                cause: Some(cause),
                retries_used: 1,
                payload: holders[i % 3],
            };
            let wire = handshake_to_pb(&failure).encode_to_vec();
            let read = handshake_from_pb(&pb::HandshakeFailure::decode(wire.as_slice()).unwrap());
            assert_eq!(read, failure);
        }
    }

    /// A report from a newer robot is read at its most careful: a phase this
    /// fleet does not know counts as during the transfer.
    #[test]
    fn an_unreadable_failure_report_is_read_carefully() {
        let read = handshake_from_pb(&pb::HandshakeFailure {
            phase: 9,
            cause: 99,
            payload: 7,
            retries_used: 300,
            ..pb::HandshakeFailure::default()
        });
        assert_eq!(read.phase, TransferPhase::During);
        assert_eq!(read.cause, None);
        assert_eq!(read.payload, PayloadHolder::Unknown);
        assert_eq!(read.retries_used, u8::MAX);
        assert_eq!(read.branch, None);

        let unspecified = handshake_from_pb(&pb::HandshakeFailure::default());
        assert_eq!(unspecified.phase, TransferPhase::During);
    }

    #[test]
    fn the_load_sensor_survives_the_wire() {
        for load in [Some(true), Some(false), None] {
            assert_eq!(load_from_pb(load_to_pb(load).into()), load);
        }
        assert_eq!(load_from_pb(5), None);
    }
}
