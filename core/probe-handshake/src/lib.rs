//! The robot's side of an equipment port's protocol (a PIO handshake).
//!
//! A [`Plan`] is a resolved protocol as bit masks; an [`Executor`] runs one plan
//! against one equipment port, a cycle at a time, outside the real-time path. The
//! crate holds no device and reads no clock, so the robot server and a simulated
//! robot run the same handshake. See ADR-085.
//!
//! # Matching a step
//!
//! A step waits until the equipment's bits in its `must_on` mask are on and those
//! in its `must_off` mask are off; any other bit is not looked at. Building the
//! masks from a protocol is [`Plan::from_protocol`]'s work: the signals a step lists are
//! on, the request and level-held signals it does not list are off, a state-mirror
//! signal (the material) counts only where the step names it, on or off, and the
//! pause and error signals are left to their roles.

pub mod convert;
pub mod dispatch;
pub mod executor;
pub mod plan;
pub mod sim;

pub use convert::ConvertError;
pub use executor::{
    ActionFailure, Cause, DriveTo, Event, Executor, Failure, Inputs, Mode, Order, Outputs, Payload,
    Phase, Progress, Report, TransferCommand,
};
pub use plan::{Branch, Direction, Plan, PlanError, Roles, Step, StepAction};
pub use sim::{DoorCause, Scenario, SimCharger, SimDoor, SimEquipment};

#[cfg(test)]
mod tests;
