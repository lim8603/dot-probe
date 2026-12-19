//! Driven ports for robot-local data recording (ADR-006 §7).
//!
//! The robot **records** two distinct streams and analyses neither; that
//! happens off-robot (Grafana / fleet):
//!
//! - [`recording`]: real-time **time series** (pose, velocity, sensor
//!   values) pushed to a [`RecordingSink`]. No production driver is wired:
//!   robot records go to dot-logger (CON-004); tests use [`MemorySink`].
//! - [`maintenance`]: cumulative **predictive-maintenance** aggregates
//!   (operating hours, actuation cycles, lifetime errors) upserted to a
//!   [`MaintenanceStore`]. The production driver writes the robot-local
//!   `SQLite` database; tests use [`MemoryStore`].
//!
//! Both are *driven ports* (the runtime calls out to them). Concrete
//! drivers live in `plugins/adapters/` so heavy storage dependencies
//! (embedded `SQLite`) never reach `core` / `ports` (ADR-016).
//! The runtime's `RecordingTask` / `MaintenanceTask` own a
//! `Box<dyn RecordingSink>` / `Box<dyn MaintenanceStore>` chosen at
//! assembly time.

pub mod maintenance;
pub mod recording;

pub use maintenance::{
    ChainCommand, ChainHead, ChainLink, ChainRow, ChargeEnd, ChargeRecord, CounterSnapshot,
    CounterValue, MaintenanceError, MaintenanceRecord, MaintenanceStore, MemoryStore, PartCounters,
    PartKey, PcBoot, RestoredFrom, StoredCounters,
};
pub use recording::{FieldValue, MemorySink, RecordPoint, RecordingError, RecordingSink};
