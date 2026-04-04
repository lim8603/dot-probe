//! `RobotAdapter` Port Trait, `Capabilities`, and `TaskSpec`.
//!
//! This crate defines the **Port** (Hexagonal Architecture) through which
//! the core domain interacts with robot adapters. Adapter implementations
//! live in `adapters/` crates (e.g. `probe-adapter-sim`, `probe-adapter-vda5050`).

pub mod types;
pub mod state;
pub mod adapter;
pub mod error;

pub use types::{CapabilityId, Capabilities, TaskSpec, AdapterAck, Interrupt, capability};
pub use state::{RobotOperatingMode, RobotStateUpdated, RobotTaskEvent};
pub use adapter::RobotAdapter;
pub use error::AdapterError;
