//! OS resource monitoring utility for Probe.
//!
//! `probe-system` provides a pull-only snapshot API over OS resources (CPU,
//! memory, disk, I/O). It is a **pure data producer** in the sense of having
//! no side effects (no event emission, no threshold evaluation, no alarm
//! routing), but it is **not** raw: the crate's core responsibility is to
//! normalize platform-specific semantics at the source so that consumers can
//! apply a single threshold policy without branching on the host OS.
//!
//! # Consumer indicator catalog
//!
//! Every [`SystemSnapshot`] field is defined in terms of a consumer-facing
//! question. Platform implementations map the native counter to the common
//! meaning; ambiguous cases become `Option::None` rather than fabricated
//! numbers.
//!
//! | Indicator | Consumer question | Range | Platform derivation |
//! |-----------|-------------------|-------|---------------------|
//! | [`CpuIndicators::utilization`] | "Is the CPU busy?" | `[0.0, 1.0]` | Global non-idle fraction (sysinfo). |
//! | [`CpuIndicators::pressure`] | "Is demand exceeding capacity?" | `[0.0, ∞)` | Unix: `max(0, load_avg.one / core - 1.0)`; Windows: `cpu_queue / core`. |
//! | [`MemoryIndicators::available_ratio`] | "How much headroom is left?" | `[0.0, 1.0]` | `available / total` from sysinfo. |
//! | [`MemoryIndicators::swap_in_use_ratio`] | "Are we thrashing?" | `Option<[0.0, 1.0]>` | `swap_used / swap_total` (`None` if no swap). |
//! | [`MemoryIndicators::pressure`] | "Are tasks waiting for memory?" | `Option<[0.0, 1.0]>` | Linux: `/proc/pressure/memory` (`some avg10`). Others: `None`. |
//! | [`DiskIndicators::available_ratio`] | "Is this mount filling up?" | `[0.0, 1.0]` | `available / total` per mount. |
//! | [`IoIndicators::saturation`] | "Is storage keeping up?" | `[0.0, 1.0]` | Linux: `/proc/pressure/io` (`some avg10`). Windows: PDH `\PhysicalDisk(_Total)\% Disk Time`. macOS / other: `None`. |
//!
//! # Recommended thresholds (platform-independent)
//!
//! Consumers should treat these as starting points; individual deployments
//! may need tighter or looser limits based on workload.
//!
//! | Indicator | Caution | Warning | Danger |
//! |-----------|---------|---------|--------|
//! | `cpu.utilization` | `> 0.70` | `> 0.85` | `> 0.95` sustained 30 s+ |
//! | `cpu.pressure` | `> 0.3` | `> 0.7` | `> 1.0` |
//! | `memory.available_ratio` | `< 0.20` | `< 0.10` | `< 0.05` |
//! | `memory.swap_in_use_ratio` | `> 0.10` | `> 0.30` | `> 0.50` |
//! | `disk.available_ratio` | `< 0.20` | `< 0.10` | `< 0.05` |
//!
//! # Design
//!
//! - [`SystemMonitorPort`] is the trait consumers depend on.
//! - [`SysinfoBackend`] is the real implementation, wrapping the `sysinfo`
//!   crate and applying platform-specific normalization. Not compiled on
//!   wasm targets.
//! - [`StubSystemMonitor`] is a deterministic fixture for tests.
//!
//! # Performance
//!
//! `sysinfo::System::refresh_*` acquires an internal lock and issues OS
//! syscalls (milliseconds on typical hardware). Callers **must not** invoke
//! `snapshot()` from hard-real-time threads (e.g. the 100 Hz safety loop);
//! schedule it on a slow cadence thread or the Agent scheduler instead.

#![deny(missing_docs)]

#[cfg(not(target_arch = "wasm32"))]
pub mod boot;
pub mod error;
#[cfg(not(target_arch = "wasm32"))]
pub mod host;
pub mod stub;
pub mod types;

#[cfg(not(target_arch = "wasm32"))]
mod io_backend;

#[cfg(not(target_arch = "wasm32"))]
pub mod sysinfo_backend;

pub use error::SystemError;
pub use stub::StubSystemMonitor;
pub use types::{
    CpuIndicators, DiskIndicators, IoIndicators, MemoryIndicators, PlatformInfo, SystemSnapshot,
};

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

    /// Describe what this host **is** — see [`PlatformInfo`].
    ///
    /// Separate from [`snapshot`](Self::snapshot) because the two have
    /// different lifetimes, not because they come from different places. The
    /// snapshot answers "how busy is it right now" and belongs on a stream;
    /// this answers "what machine is this" and is worth pulling once. Folding
    /// the static fields into every frame would pay for them in standing
    /// bandwidth forever.
    ///
    /// Static is not immutable. RAM gets added, disks get swapped, the OS
    /// gets upgraded. Callers that cache this should carry a revision marker
    /// and re-pull when it moves, rather than assuming one read lasts.
    ///
    /// # Errors
    /// Returns [`SystemError`] when the platform cannot be described at all.
    /// Individual unavailable fields are `None` inside [`PlatformInfo`].
    fn platform(&mut self) -> Result<PlatformInfo, SystemError>;

    /// Whether an OS process with `pid` is alive **and** its executable's file
    /// name matches `exe_name`.
    ///
    /// The name check guards against pid reuse: after a crash the OS may hand a
    /// dead process's pid to something unrelated, and a caller that force-kills on
    /// pid alone would then kill the wrong process. Matching the executable name
    /// as well makes a stale pid read as "not our process" rather than a false
    /// positive.
    ///
    /// This is how the agent tells *"the process it launched is still running but
    /// has stopped answering"* (`Unresponsive`) apart from *"the process is gone"*
    /// (`Stopped`) after it has lost the child handle across its own restart — the
    /// OS process list is the only source that survives that.
    ///
    /// # Errors
    /// Returns [`SystemError`] when the process table cannot be read at all.
    fn process_matches(&mut self, pid: u32, exe_name: &str) -> Result<bool, SystemError>;

    /// Force-kill the OS process `pid`, but **only if** its executable file name
    /// still matches `exe_name` — the same pid-reuse guard as
    /// [`process_matches`](Self::process_matches).
    ///
    /// This is the force-stop path for an `Unresponsive` managed process (alive in
    /// the OS but not answering `Alive`): its
    /// handle was lost to an agent restart, so the only way to take it down is by
    /// the persisted pid, and the name check is what keeps a stale (reused) pid
    /// from making force-stop kill an unrelated process.
    ///
    /// Returns `Ok(true)` when a matching process was found and the kill signal
    /// was sent; `Ok(false)` when no live process holds `pid`, or it is held by
    /// something with a different name (a reused pid). In both `false` cases the
    /// managed process is not running, so the caller treats it as "already down"
    /// — never as licence to kill the wrong process.
    ///
    /// # Errors
    /// Returns [`SystemError`] when the process table cannot be read at all.
    fn kill_matching(&mut self, pid: u32, exe_name: &str) -> Result<bool, SystemError>;
}
