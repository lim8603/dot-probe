//! A dispatch's work at an equipment port or a door, in the executor's terms and
//! back.
//!
//! The Fleet hands the robot an [`EquipmentStep`] and reads a failed handshake as a
//! [`HandshakeFailure`]; it hands it a [`DoorPass`] and reads a failed door as a
//! [`DoorFailure`]. Whatever runs the executor, the robot server or a simulated
//! robot, goes through these functions, so both read the dispatch and word the
//! failure the same way. See ADR-085 and ADR-102.

use probe_fleet_interface::equipment::{
    DoorFailure, DoorPass, DoorPlace, EquipmentStep, HandshakeCause, HandshakeFailure,
    PayloadHolder, TransferDirection, TransferPhase,
};
use probe_world::protocol::PinnedProtocol;

use crate::convert::ConvertError;
use crate::executor::{Cause, Failure, Payload, Phase};
use crate::plan::{Direction, Plan};

impl From<TransferDirection> for Direction {
    fn from(direction: TransferDirection) -> Self {
        match direction {
            TransferDirection::Receive => Self::Receive,
            TransferDirection::Deliver => Self::Deliver,
        }
    }
}

/// The plan for `step`, or `None` when the robot runs no handshake at the port:
/// the port has no protocol, or the Fleet runs it.
///
/// # Errors
/// [`ConvertError`] when the protocol cannot run, the step moves no payload at
/// a port whose protocol does not charge, or the protocol passes a door; the
/// robot refuses the task at the entry node, before anything has moved.
pub fn plan_for(step: &EquipmentStep) -> Result<Option<Plan>, ConvertError> {
    let Some(protocol) = step.protocol.as_ref() else {
        return Ok(None);
    };
    let plan = Plan::from_protocol(
        protocol,
        step.comm_id.as_deref(),
        step.direction.map(Into::into),
        step.retries,
    )?;
    if plan.pass_index().is_some() {
        return Err(ConvertError::DoorAtPort);
    }
    Ok(Some(plan))
}

/// `failure` as the Fleet reads it.
///
/// The executor numbers branches in the order of `protocol`'s body, which is the
/// order [`Plan::from_protocol`] builds them in; the report names the branch by
/// its key instead, which stays put when an author reorders branches.
#[must_use]
pub fn report(failure: &Failure, protocol: &PinnedProtocol) -> HandshakeFailure {
    HandshakeFailure {
        phase: match failure.phase {
            Phase::Before => TransferPhase::Before,
            Phase::During => TransferPhase::During,
            Phase::After => TransferPhase::After,
        },
        stage: u32::from(failure.step),
        branch: failure
            .branch
            .and_then(|i| protocol.body.branches.get(usize::from(i)))
            .map(|branch| branch.key.clone()),
        cause: Some(cause_of(failure.cause)),
        retries_used: failure.retries_used,
        payload: match failure.payload {
            Payload::Robot => PayloadHolder::Robot,
            Payload::Equipment => PayloadHolder::Equipment,
            Payload::Unknown => PayloadHolder::Unknown,
        },
    }
}

/// The plan for passing `door`.
///
/// # Errors
/// [`ConvertError`] when the protocol cannot run, or runs no door pass
/// ([`ConvertError::NotADoor`]); the robot refuses the task before anything has
/// moved.
pub fn door_plan(door: &DoorPass) -> Result<Plan, ConvertError> {
    let plan = Plan::from_protocol(&door.protocol, door.comm_id.as_deref(), None, door.retries)
        .map_err(|e| match e {
            ConvertError::NoTransfer => ConvertError::NotADoor,
            e => e,
        })?;
    if plan.pass_index().is_none() {
        return Err(ConvertError::NotADoor);
    }
    Ok(plan)
}

/// `failure` at the door `equipment_id` as the Fleet reads it: where the robot stood
/// is the run's phase, before its pass, in it or past it.
#[must_use]
pub fn door_report(failure: &Failure, equipment_id: &str) -> DoorFailure {
    DoorFailure {
        equipment_id: equipment_id.to_owned(),
        stage: u32::from(failure.step),
        place: match failure.phase {
            Phase::Before => DoorPlace::Before,
            Phase::During => DoorPlace::Inside,
            Phase::After => DoorPlace::After,
        },
        cause: Some(cause_of(failure.cause)),
        retries_used: failure.retries_used,
    }
}

fn cause_of(cause: Cause) -> HandshakeCause {
    match cause {
        Cause::NoSignal => HandshakeCause::NoSignal,
        Cause::EquipmentDelay => HandshakeCause::EquipmentDelay,
        Cause::PoseTolerance => HandshakeCause::PoseTolerance,
        Cause::Interlock => HandshakeCause::Interlock,
        Cause::RobotAction => HandshakeCause::RobotAction,
        Cause::DirectionMismatch => HandshakeCause::DirectionMismatch,
        Cause::MovedOff => HandshakeCause::MovedOff,
        Cause::LiftHeight => HandshakeCause::LiftHeight,
        Cause::PayloadAbsent => HandshakeCause::PayloadAbsent,
        Cause::PlaceOccupied => HandshakeCause::PlaceOccupied,
        Cause::LoadMismatch => HandshakeCause::LoadMismatch,
    }
}
