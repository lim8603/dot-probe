//! `ProbeEvent` enum, `EventLog`, and `RunBundle`.
//!
//! This crate is a WASM build target — keep dependencies `no_std`-compatible
//! where possible.

pub mod types;
pub mod event;
pub mod event_log;
pub mod run_bundle;
pub mod error;

#[cfg(feature = "wasm")]
pub mod wasm;

pub use error::EventError;
pub use types::{EventId, SimTime, EventEnvelope};
pub use event::ProbeEvent;
pub use event_log::EventLog;
pub use run_bundle::{RunBundle, DeterminismInputSet, ExternalInput, KpiReport};
