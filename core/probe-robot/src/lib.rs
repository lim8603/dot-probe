//! `RobotRuntime` domain logic — state machine, kinematics, safety, path planning.
//!
//! This crate is shared by both simulation and real robots (BR-003).
//! No external I/O — pure domain logic only.

pub mod types;
pub mod state;
pub mod localization;
pub mod planner;
pub mod motor;
pub mod safety;
pub mod runtime;
pub mod error;

pub use types::{
    KinematicsModel, LocalizationStrategy, AlarmGrade, VelocityCommand, WheelVelocities, Waypoint,
};
pub use state::RobotInternalState;
pub use localization::LocalizationEngine;
pub use planner::PathPlanner;
pub use motor::MotorController;
pub use safety::SafetyMonitor;
pub use runtime::{RobotRuntime, RobotRuntimeConfig, RuntimeEvent};
pub use error::RobotError;
