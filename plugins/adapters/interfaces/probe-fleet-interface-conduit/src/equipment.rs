//! The equipment half of the conduit contract, both ways: the fleet writes a
//! port's work and the doors on the route into a dispatch and reads a failed
//! handshake back; the robot reads the dispatch and writes the failure. See
//! ADR-085 and ADR-102.
//!
//! A robot that cannot read an equipment block refuses the task rather than
//! guess at it: a wrong direction or a lost protocol body would send it into the
//! equipment with the wrong expectation. A fleet that cannot read a failure
//! report reads it at its most careful: an unreadable phase as during the
//! transfer, an unreadable payload holder as unknown.

use probe_fleet_interface::equipment::{
    ContactOffset, DockTolerance, DoorFailure, DoorLeftOpen, DoorPass, DoorPlace, EquipmentStep,
    HandshakeCause, HandshakeFailure, PayloadHolder, TransferDirection, TransferPhase,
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
        protocol: step.protocol.as_ref().map(protocol_to_pb),
        comm_id: step.comm_id.clone().unwrap_or_default(),
        retries: u32::from(step.retries),
        contact_offset: step.contact_offset.map(|o| pb::ContactOffset {
            x_mm: o.x_mm,
            y_mm: o.y_mm,
            z_mm: o.z_mm,
        }),
        slot: step.slot.clone().unwrap_or_default(),
        midway: step.midway,
        already_docked: step.already_docked,
    }
}

/// A robot's reading of a dispatch's work at a port.
///
/// # Errors
/// Why the block cannot be run: an unreadable direction, more retries than the
/// contract allows, or a protocol body that does not parse. The dock is the
/// layout's entry link, so the block names none. See ADR-094.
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
        .map(|p| protocol_from_pb(p, "equipment.protocol"))
        .transpose()?;
    Ok(EquipmentStep {
        equipment_id: step.equipment_id.clone(),
        port: step.port.clone(),
        contact_node: step.contact_node.clone(),
        level: step.level,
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
        comm_id: crate::said(&step.comm_id),
        retries,
        slot: crate::said(&step.slot),
        midway: step.midway,
        already_docked: step.already_docked,
    })
}

/// Why a robot refuses `request`, if its equipment block or its doors cannot be
/// run.
pub(crate) fn unreadable_equipment(request: &pb::DispatchRequest) -> Option<String> {
    request
        .equipment
        .as_ref()
        .and_then(|step| equipment_from_pb(step).err())
        .or_else(|| doors_from_pb(&request.doors).err())
}

fn protocol_to_pb(protocol: &PinnedProtocol) -> pb::ResolvedProtocol {
    pb::ResolvedProtocol {
        id: protocol.id.clone(),
        version: protocol.version,
        digest: protocol.digest.clone(),
        medium: protocol.medium.clone(),
        active_low: protocol.active_low,
        // An empty body cannot be read back, so a robot refuses the task rather
        // than run a handshake it was not given.
        body: serde_json::to_string(&protocol.body).unwrap_or_default(),
    }
}

/// `at` names the field in a refusal.
fn protocol_from_pb(protocol: &pb::ResolvedProtocol, at: &str) -> Result<PinnedProtocol, String> {
    let body: ProtocolBody =
        serde_json::from_str(&protocol.body).map_err(|e| format!("{at}.body: {e}"))?;
    Ok(PinnedProtocol {
        id: protocol.id.clone(),
        version: protocol.version,
        medium: protocol.medium.clone(),
        active_low: protocol.active_low,
        body,
        digest: protocol.digest.clone(),
    })
}

/// The wire form of the doors on a task's route. See ADR-102.
#[must_use]
pub fn doors_to_pb(doors: &[DoorPass]) -> Vec<pb::DoorPass> {
    doors
        .iter()
        .map(|door| pb::DoorPass {
            equipment_id: door.equipment_id.clone(),
            port: door.port.clone(),
            before: door.before.clone(),
            after: door.after.clone(),
            protocol: Some(protocol_to_pb(&door.protocol)),
            comm_id: door.comm_id.clone().unwrap_or_default(),
            retries: u32::from(door.retries),
        })
        .collect()
}

/// A robot's reading of the doors on a dispatch's route.
///
/// # Errors
/// Why a door cannot be run: no protocol, a protocol body that does not
/// parse, or more retries than the contract allows. Where the nodes lie on the
/// route is the robot's own judgement against the route it was given.
pub fn doors_from_pb(doors: &[pb::DoorPass]) -> Result<Vec<DoorPass>, String> {
    doors
        .iter()
        .enumerate()
        .map(|(i, door)| {
            let at = format!("doors[{i}]");
            let protocol = door
                .protocol
                .as_ref()
                .ok_or_else(|| format!("{at}.protocol: the door's protocol is not given"))
                .and_then(|p| protocol_from_pb(p, &format!("{at}.protocol")))?;
            let retries = u8::try_from(door.retries)
                .map_err(|_| format!("{at}.retries: {} is more than 255", door.retries))?;
            Ok(DoorPass {
                equipment_id: door.equipment_id.clone(),
                port: door.port.clone(),
                before: door.before.clone(),
                after: door.after.clone(),
                protocol,
                comm_id: (!door.comm_id.is_empty()).then(|| door.comm_id.clone()),
                retries,
            })
        })
        .collect()
}

/// The wire form of a failed run at a door, as a robot reports it.
#[must_use]
pub fn door_failure_to_pb(failure: &DoorFailure) -> pb::DoorFailure {
    pb::DoorFailure {
        equipment_id: failure.equipment_id.clone(),
        stage: failure.stage,
        place: match failure.place {
            DoorPlace::Before => pb::DoorPlace::Before,
            DoorPlace::Inside => pb::DoorPlace::Inside,
            DoorPlace::After => pb::DoorPlace::After,
        }
        .into(),
        cause: cause_to_pb(failure.cause).into(),
        retries_used: u32::from(failure.retries_used),
    }
}

/// The fleet's reading of a robot's failed run at a door. A place this fleet
/// cannot read counts as inside the door, where the robot stands holding it
/// open.
pub(crate) fn door_failure_from_pb(failure: &pb::DoorFailure) -> DoorFailure {
    DoorFailure {
        equipment_id: failure.equipment_id.clone(),
        stage: failure.stage,
        place: match pb::DoorPlace::try_from(failure.place) {
            Ok(pb::DoorPlace::Before) => DoorPlace::Before,
            Ok(pb::DoorPlace::After) => DoorPlace::After,
            Ok(pb::DoorPlace::Inside | pb::DoorPlace::Unspecified) | Err(_) => DoorPlace::Inside,
        },
        cause: cause_from_pb(failure.cause),
        retries_used: u8::try_from(failure.retries_used).unwrap_or(u8::MAX),
    }
}

/// The wire form of the doors a robot left open since its last frame.
#[must_use]
pub fn doors_left_open_to_pb(doors: &[DoorLeftOpen]) -> Vec<pb::DoorLeftOpen> {
    doors
        .iter()
        .map(|door| pb::DoorLeftOpen {
            task_id: door.task_id.to_string(),
            equipment_id: door.equipment_id.clone(),
            stage: door.stage,
        })
        .collect()
}

/// The fleet's reading of the doors a robot left open. One naming no task the
/// fleet could know is still a door left open, and counts against the door.
pub(crate) fn doors_left_open_from_pb(doors: &[pb::DoorLeftOpen]) -> Vec<DoorLeftOpen> {
    doors
        .iter()
        .map(|door| DoorLeftOpen {
            task_id: door.task_id.parse().unwrap_or_default(),
            equipment_id: door.equipment_id.clone(),
            stage: door.stage,
        })
        .collect()
}

fn cause_to_pb(cause: Option<HandshakeCause>) -> pb::HandshakeCause {
    cause.map_or(pb::HandshakeCause::Unspecified, |cause| match cause {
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
}

fn cause_from_pb(cause: i32) -> Option<HandshakeCause> {
    match pb::HandshakeCause::try_from(cause) {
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
    }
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
        cause: cause_to_pb(failure.cause).into(),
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
        cause: cause_from_pb(failure.cause),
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
        let seed = probe_world::seeded::SOLUTION_MIGRATIONS;
        let body =
            probe_world::protocol::seeded_body(seed, "Probe standard bidirectional IR").unwrap();
        assert!(!body.branches.is_empty());
        PinnedProtocol::new("p-1".to_owned(), 2, "RF".to_owned(), false, body)
    }

    /// A port step carrying every optional part, for the transport tests too.
    pub(crate) fn step() -> EquipmentStep {
        EquipmentStep {
            slot: None,
            midway: true,
            already_docked: true,
            equipment_id: "eq-7".to_owned(),
            port: "out-1".to_owned(),
            contact_node: "n-12".to_owned(),
            level: Some(2),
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
        }
    }

    /// What the fleet writes is what the robot reads, through the bytes on the
    /// wire, so the robot can hand the protocol straight to its executor.
    #[test]
    fn an_equipment_step_survives_the_wire() {
        let wire = equipment_to_pb(&step()).encode_to_vec();
        let read = equipment_from_pb(&pb::EquipmentStep::decode(wire.as_slice()).unwrap());
        assert_eq!(read, Ok(step()));

        // No offset, tolerance or protocol: read all the same.
        let bare = EquipmentStep {
            level: None,
            contact_offset: None,
            dock_tolerance: None,
            direction: Some(TransferDirection::Deliver),
            protocol: None,
            comm_id: None,
            retries: 0,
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

    /// A door on a route, over each medium.
    fn door(medium: &str, comm_id: Option<&str>) -> DoorPass {
        let body = probe_world::seeded::standard_body("Probe standard door RF");
        DoorPass {
            equipment_id: "door-3".to_owned(),
            port: "west".to_owned(),
            before: "n-40".to_owned(),
            after: "n-42".to_owned(),
            protocol: PinnedProtocol::new("p-9".to_owned(), 2, medium.to_owned(), false, body),
            comm_id: comm_id.map(str::to_owned),
            retries: 1,
        }
    }

    /// The doors on a route reach the robot as the fleet wrote them, and doors
    /// the robot cannot run are refused with the reason.
    #[test]
    fn the_doors_on_a_route_survive_the_wire() {
        let doors = vec![door("RF", Some("RF-0100")), door("IR", None)];
        let wire: Vec<_> = doors_to_pb(&doors)
            .iter()
            .map(|d| pb::DoorPass::decode(d.encode_to_vec().as_slice()).unwrap())
            .collect();
        assert_eq!(doors_from_pb(&wire), Ok(doors));
        assert_eq!(doors_from_pb(&[]), Ok(Vec::new()));

        let refusal = |edit: fn(&mut pb::DoorPass)| {
            let mut wire = doors_to_pb(&[door("RF", None), door("RF", None)]);
            edit(&mut wire[1]);
            doors_from_pb(&wire).unwrap_err()
        };
        assert!(refusal(|d| d.protocol = None).starts_with("doors[1].protocol"));
        assert!(
            refusal(|d| d.protocol.as_mut().unwrap().body.clear())
                .starts_with("doors[1].protocol.body")
        );
        assert!(refusal(|d| d.retries = 256).starts_with("doors[1].retries"));

        let request = pb::DispatchRequest {
            doors: vec![pb::DoorPass::default()],
            ..pb::DispatchRequest::default()
        };
        assert!(unreadable_equipment(&request).is_some());
    }

    /// Every place and cause a robot reports at a door reaches the fleet as it
    /// was sent, and a place this fleet cannot read counts as inside the door.
    #[test]
    fn a_door_failure_survives_the_wire() {
        for (place, cause) in [
            (DoorPlace::Before, Some(HandshakeCause::EquipmentDelay)),
            (DoorPlace::Inside, Some(HandshakeCause::RobotAction)),
            (DoorPlace::After, Some(HandshakeCause::Interlock)),
            (DoorPlace::Before, None),
        ] {
            let failure = DoorFailure {
                equipment_id: "door-3".to_owned(),
                stage: 3,
                place,
                cause,
                retries_used: 1,
            };
            let wire = door_failure_to_pb(&failure).encode_to_vec();
            let read = door_failure_from_pb(&pb::DoorFailure::decode(wire.as_slice()).unwrap());
            assert_eq!(read, failure);
        }
        for place in [0, 9] {
            let read = door_failure_from_pb(&pb::DoorFailure {
                place,
                ..pb::DoorFailure::default()
            });
            assert_eq!(read.place, DoorPlace::Inside, "{place}");
        }
    }

    /// A door left open reaches the fleet; one naming no task still counts
    /// against the door.
    #[test]
    fn a_door_left_open_survives_the_wire() {
        let left = vec![DoorLeftOpen {
            task_id: uuid::Uuid::from_u128(7),
            equipment_id: "door-3".to_owned(),
            stage: 6,
        }];
        assert_eq!(doors_left_open_from_pb(&doors_left_open_to_pb(&left)), left);
        let unnamed = doors_left_open_from_pb(&[pb::DoorLeftOpen {
            task_id: "not a uuid".to_owned(),
            equipment_id: "door-3".to_owned(),
            stage: 6,
        }]);
        assert_eq!(unnamed[0].task_id, uuid::Uuid::nil());
        assert_eq!(unnamed[0].equipment_id, "door-3");
    }

    #[test]
    fn the_load_sensor_survives_the_wire() {
        for load in [Some(true), Some(false), None] {
            assert_eq!(load_from_pb(load_to_pb(load).into()), load);
        }
        assert_eq!(load_from_pb(5), None);
    }
}
