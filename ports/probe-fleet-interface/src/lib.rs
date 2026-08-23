//! `FleetInterfacePort` Port Trait, `Capabilities`, and `TaskSpec`.
//!
//! This crate defines the **Port** (Hexagonal Architecture) through which
//! the core domain interacts with robot adapters. Adapter implementations
//! live in `adapters/` crates (e.g. `probe-fleet-interface-stub`, `probe-fleet-interface-vda5050`).

pub mod adapter;
pub mod error;
pub mod state;
pub mod types;

pub use adapter::FleetInterfacePort;
pub use error::AdapterError;
pub use state::{
    AlarmGrade, AlarmRecovery, EmergencyStopRelease, ReportedAlarm, RobotFaultState,
    RobotModeState, RobotRunState, RobotStateUpdated, RobotTaskEvent,
};
pub use types::{
    AdapterAck, Capabilities, CapabilityId, HOST_EXTRA_KEY, Interrupt, TaskSpec, capability,
};
