//! OS resource monitoring utility for Probe.
//!
//! `probe-system` provides a pull-only snapshot API over OS resources (CPU,
//! memory, disk, load average, uptime). It is a **pure data producer**:
//! consumers (Agent telemetry, Robot Server self-protection) translate the
//! snapshot into their own event domains (`ProbeEvent`, `AlarmGrade`, gRPC
//! telemetry). `probe-system` itself does not emit events or apply thresholds.
//!
//! # Design
//! - [`SystemMonitorPort`] is the trait consumers depend on.
//! - [`SysinfoBackend`] is the real implementation, wrapping the `sysinfo`
//!   crate. Not compiled on wasm targets.
//! - [`StubSystemMonitor`] is a deterministic fixture for tests.
//!
//! # Performance
//! `sysinfo::System::refresh_*` acquires an internal lock and issues OS
//! syscalls (milliseconds on typical hardware). Callers **must not** invoke
//! `snapshot()` from hard-real-time threads (e.g. the 100 Hz safety loop);
//! schedule it on a slow cadence thread or the Agent scheduler instead.
//!
//! # Platform notes
//! - Load average on Windows is emulated via the `\System\Cpu Queue Length`
//!   PDH counter (psutil-compatible). The numeric value differs in meaning
//!   from Unix load average; tune consumer thresholds per platform.
//! - Some disk properties (mount points, filesystem names) vary across
//!   platforms; [`DiskStat`] captures the common subset.

#![deny(missing_docs)]

pub mod error;
pub mod stub;
pub mod types;

#[cfg(not(target_arch = "wasm32"))]
pub mod sysinfo_backend;

pub use error::SystemError;
pub use stub::StubSystemMonitor;
pub use types::{CpuStat, DiskStat, LoadAverage, MemoryStat, SystemSnapshot};

#[cfg(not(target_arch = "wasm32"))]
pub use sysinfo_backend::SysinfoBackend;

/// Pull-only port for OS resource snapshots.
///
/// Implementations return a [`SystemSnapshot`] reflecting the moment of the
/// call. Individual fields may be `None` when the underlying source fails for
/// that specific item (e.g. disk enumeration errors on Windows); overall-call
/// failures surface as [`SystemError`].
pub trait SystemMonitorPort {
    /// Take a single snapshot of the host's resource state.
    ///
    /// # Errors
    /// Returns [`SystemError`] when the whole snapshot cannot be produced
    /// (backend not initialized, refresh call failed globally). Per-item
    /// failures are reported as `None` fields inside [`SystemSnapshot`].
    fn snapshot(&mut self) -> Result<SystemSnapshot, SystemError>;
}
