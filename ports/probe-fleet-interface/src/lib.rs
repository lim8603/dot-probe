//! `FleetInterfacePort` Port Trait, `Capabilities`, and `TaskSpec`.
//!
//! This crate defines the **Port** (Hexagonal Architecture) through which
//! the core domain interacts with robot adapters. Adapter implementations
//! live in `adapters/` crates (e.g. `probe-adapter-sim`, `probe-adapter-vda5050`).

pub mod adapter;
pub mod error;
pub mod state;
pub mod types;

pub use adapter::FleetInterfacePort;
pub use error::AdapterError;
pub use state::{RobotOperatingMode, RobotStateUpdated, RobotTaskEvent};
pub use types::{AdapterAck, Capabilities, CapabilityId, Interrupt, TaskSpec, capability};
