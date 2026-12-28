//! Snapshot data types returned by [`crate::SystemMonitorPort`].
//!
//! The types expose **platform-normalized indicators** — values whose meaning
//! is the same across Linux / macOS / Windows, so consumers can use a single
//! threshold policy without branching on the host OS. Raw platform counters
//! are preserved as auxiliary fields for debugging or specialized analysis.
//!
//! See the crate-level docs for the normalization algorithm (§ "Consumer
//! indicator catalog") and recommended thresholds.

use serde::{Deserialize, Serialize};

/// One full snapshot of the host's resource state at a point in time.
///
/// All indicator fields are platform-normalized. Where a platform cannot
/// supply a given indicator (e.g. I/O saturation not exposed by `sysinfo`),
/// the field is `None` rather than guessed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SystemSnapshot {
    /// Monotonic timestamp (milliseconds since an arbitrary epoch determined
    /// by the producer — typically `std::time::Instant` at backend creation).
    pub timestamp_ms: u64,

    /// Number of logical CPU cores, lifted to the snapshot root because
    /// consumers need it to interpret other fields (e.g. for custom
    /// re-normalization or per-core reporting).
    pub core_count: usize,

    /// Host uptime in seconds.
    pub uptime_seconds: u64,

    /// CPU indicators. `None` if the backend produced no CPU data at all.
    pub cpu: Option<CpuIndicators>,

    /// Memory indicators. `None` if the backend produced no memory data.
    pub memory: Option<MemoryIndicators>,

    /// Per-mount disk indicators. `None` if enumeration itself failed; an
    /// empty `Vec` is a valid result meaning "enumeration succeeded, no
    /// mounts present".
    pub disks: Option<Vec<DiskIndicators>>,

    /// Storage I/O indicators, read outside `sysinfo`: `/proc/pressure/io`
    /// (PSI) on Linux and a PDH `PhysicalDisk` query on Windows. `None` on
    /// other platforms, when the source is missing, while the Windows counter
    /// warms up, or when a read fails.
    pub io: Option<IoIndicators>,
}

/// Normalized CPU indicators.
///
/// Both [`Self::utilization`] and [`Self::pressure`] are defined to carry the
/// same meaning on every supported platform — threshold policies should not
/// branch on OS.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CpuIndicators {
    /// Fraction of time the CPU was **not idle**, averaged across all logical
    /// cores. Range `[0.0, 1.0]`. `1.0` means every core was busy for the
    /// whole sample window.
    pub utilization: f64,

    /// Excess demand as a fraction of available capacity. Range `[0.0, ∞)`.
    ///
    /// - `0.0` — no waiting work beyond what cores can handle.
    /// - `1.0` — queued work equals the full capacity: `core_count` threads
    ///   waiting beyond what the cores are running.
    /// - `> 1.0` — over-subscribed, latency-sensitive tasks are likely to
    ///   miss deadlines.
    ///
    /// Platform derivation:
    /// - Unix: `max(0, load_avg.one / core_count - 1.0)` — subtracts the
    ///   "steady state" of one core-worth of runnable work that does not
    ///   indicate backlog.
    /// - Windows: `cpu_queue_length / core_count` — the `\System\Cpu Queue
    ///   Length` PDH counter already excludes currently-running threads,
    ///   so no `-1.0` adjustment is needed.
    ///
    /// The two derivations are designed to land on similar numbers for
    /// similar real-world loads, though cross-platform exact equivalence
    /// under arbitrary workloads is not guaranteed — treat the indicator as
    /// an ordinal pressure signal rather than a physical quantity.
    pub pressure: f64,

    /// Raw platform-reported global CPU usage percentage (0–100). Exposed
    /// for telemetry / debugging; most consumers should prefer
    /// [`Self::utilization`] which is already normalized to `[0.0, 1.0]`.
    pub global_usage_raw_percent: f32,
}

/// Normalized memory indicators.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MemoryIndicators {
    /// Total installed memory in bytes.
    pub total_bytes: u64,

    /// Memory currently used (platform reports `total - available` on Linux,
    /// similar on macOS / Windows).
    pub used_bytes: u64,

    /// Memory available for allocation without forcing the system to swap.
    pub available_bytes: u64,

    /// Fraction of memory currently available. Range `[0.0, 1.0]`. Equal to
    /// `available_bytes as f64 / total_bytes as f64`, or `0.0` if `total` is
    /// zero (unreachable in practice but defined for safety).
    pub available_ratio: f64,

    /// Total swap (page file) size in bytes. `0` when swap is absent.
    pub swap_total_bytes: u64,

    /// Swap currently in use.
    pub swap_used_bytes: u64,

    /// Fraction of swap in use. `None` when `swap_total_bytes == 0` (no
    /// swap configured). On Windows the page file grows dynamically, so the
    /// denominator is the current maximum — treat the ratio as a live
    /// pressure signal rather than a fixed-capacity gauge.
    pub swap_in_use_ratio: Option<f64>,

    /// Share of the last 10 s in which some task waited for memory. Range `[0.0, 1.0]`. It rises
    /// before anything is killed, so it is the early sign of a host running short. Linux:
    /// `/proc/pressure/memory` (`some avg10`). `None` elsewhere or without PSI.
    #[serde(default)]
    pub pressure: Option<f64>,
}

/// Per-mount disk indicators.
///
/// Both the mount point and filesystem label are best-effort. Windows volume
/// labels and Linux bind-mounts may produce duplicated or empty values;
/// consumers are responsible for mount selection and deduplication.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiskIndicators {
    /// Mount point as reported by the OS (e.g. `/`, `C:\`).
    pub mount_point: String,

    /// Filesystem label or device name. May be empty.
    pub name: String,

    /// Total capacity in bytes.
    pub total_bytes: u64,

    /// Available capacity in bytes.
    pub available_bytes: u64,

    /// Fraction of capacity available. Range `[0.0, 1.0]`. Equal to
    /// `available_bytes as f64 / total_bytes as f64`, or `0.0` if `total` is
    /// zero (e.g. a virtual pseudo-filesystem).
    pub available_ratio: f64,
}

/// Storage I/O indicators.
///
/// See [`SystemSnapshot::io`] for where the value comes from and when it is
/// absent.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct IoIndicators {
    /// Fraction of time storage requests were queued and waiting, averaged
    /// over the sample window. Range `[0.0, 1.0]`. `1.0` means the storage
    /// stack was fully saturated.
    pub saturation: f64,
}

/// What this host **is**, as opposed to what it is currently doing.
///
/// Everything in [`SystemSnapshot`] changes second to second; everything here
/// changes when someone opens the machine. That difference is the whole
/// reason this is a separate call: the moving numbers belong on a stream, and
/// these belong to a pull that happens once and is repeated only when a
/// revision marker says the hardware moved.
///
/// # Why `arch` earns its place
///
/// Installing an `x86_64` build on an `aarch64` host **succeeds and then
/// fails to start** — the failure lands after the unpack, on a machine that
/// may be mid-shift. Reading the architecture before choosing a build moves
/// that failure to before anything was spent.
///
/// # Why the MAC list and not the IP list
///
/// Addresses are what DHCP hands out; MACs are what the machine was built
/// with. When a host loses the file that held its identity, the question is
/// *"have we seen this machine before"*, and an address cannot answer it.
///
/// Fields are `Option` where a platform may refuse to answer. A missing value
/// is reported, never guessed — the same rule the snapshot indicators follow.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlatformInfo {
    /// `linux` / `windows` / `macos` — the value the release catalog keys on.
    pub os: String,
    /// `x86_64` / `aarch64`. See the type docs for why this is not cosmetic.
    pub arch: String,
    /// Kernel or OS release string, as the platform words it.
    pub os_version: Option<String>,
    /// Distribution or product name (`Ubuntu 24.04`, `Windows 11 Pro`).
    pub os_name: Option<String>,
    /// The host's own name for itself. **Not unique** — machines cloned from
    /// one disk image all report the same one.
    pub host_name: Option<String>,
    /// CPU model string, as the vendor writes it.
    pub cpu_model: Option<String>,
    /// Logical cores.
    pub core_count: usize,
    /// Installed memory. Total, not available — this is a property of the
    /// machine, not of the moment.
    pub memory_total_bytes: u64,
    /// Sum of every mount's capacity, for the same reason.
    pub disk_total_bytes: u64,
    /// Hardware addresses of the host's interfaces, lowercase and sorted.
    /// Sorted because an unordered list would make two readings of the same
    /// machine look different.
    pub mac_addresses: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_snapshot() -> SystemSnapshot {
        SystemSnapshot {
            timestamp_ms: 1_234_567,
            core_count: 8,
            uptime_seconds: 3600,
            cpu: Some(CpuIndicators {
                utilization: 0.42,
                pressure: 0.15,
                global_usage_raw_percent: 42.0,
            }),
            memory: Some(MemoryIndicators {
                total_bytes: 16 * 1024 * 1024 * 1024,
                used_bytes: 4 * 1024 * 1024 * 1024,
                available_bytes: 12 * 1024 * 1024 * 1024,
                available_ratio: 0.75,
                swap_total_bytes: 8 * 1024 * 1024 * 1024,
                swap_used_bytes: 0,
                swap_in_use_ratio: Some(0.0),
                pressure: Some(0.0),
            }),
            disks: Some(vec![DiskIndicators {
                mount_point: "/".to_string(),
                name: "ext4".to_string(),
                total_bytes: 500 * 1024 * 1024 * 1024,
                available_bytes: 300 * 1024 * 1024 * 1024,
                available_ratio: 0.6,
            }]),
            io: None,
        }
    }

    #[test]
    fn snapshot_json_roundtrip_full() {
        let snap = sample_snapshot();
        let json = serde_json::to_string(&snap).unwrap();
        let back: SystemSnapshot = serde_json::from_str(&json).unwrap();
        assert_eq!(back, snap);
    }

    #[test]
    fn snapshot_json_roundtrip_partial_failure() {
        let snap = SystemSnapshot {
            timestamp_ms: 0,
            core_count: 1,
            uptime_seconds: 0,
            cpu: Some(CpuIndicators {
                utilization: 0.0,
                pressure: 0.0,
                global_usage_raw_percent: 0.0,
            }),
            memory: None,
            disks: None,
            io: None,
        };
        let json = serde_json::to_string(&snap).unwrap();
        let back: SystemSnapshot = serde_json::from_str(&json).unwrap();
        assert_eq!(back, snap);
    }

    #[test]
    fn disk_indicator_accepts_empty_name() {
        let d = DiskIndicators {
            mount_point: "/mnt".to_string(),
            name: String::new(),
            total_bytes: 0,
            available_bytes: 0,
            available_ratio: 0.0,
        };
        let json = serde_json::to_string(&d).unwrap();
        assert!(json.contains("\"name\":\"\""));
    }

    #[test]
    fn memory_indicators_allow_swap_absent() {
        let m = MemoryIndicators {
            total_bytes: 1024,
            used_bytes: 512,
            available_bytes: 512,
            available_ratio: 0.5,
            swap_total_bytes: 0,
            swap_used_bytes: 0,
            swap_in_use_ratio: None,
            pressure: None,
        };
        assert!(m.swap_in_use_ratio.is_none());
    }

    #[test]
    fn io_indicators_have_saturation_field() {
        let io = IoIndicators { saturation: 0.42 };
        let json = serde_json::to_string(&io).unwrap();
        assert!(json.contains("\"saturation\":0.42"));
    }

    #[test]
    fn cpu_pressure_is_zero_for_idle_system() {
        let c = CpuIndicators {
            utilization: 0.05,
            pressure: 0.0,
            global_usage_raw_percent: 5.0,
        };
        assert!(c.pressure < f64::EPSILON);
    }

    #[test]
    fn cpu_pressure_above_one_means_oversubscribed() {
        let c = CpuIndicators {
            utilization: 1.0,
            pressure: 1.5,
            global_usage_raw_percent: 100.0,
        };
        // Pins the documented range contract: above 1.0 means beyond saturation.
        assert!(c.pressure > 1.0);
    }

    #[test]
    fn memory_available_ratio_is_in_unit_interval() {
        let m = MemoryIndicators {
            total_bytes: 100,
            used_bytes: 25,
            available_bytes: 75,
            available_ratio: 0.75,
            swap_total_bytes: 0,
            swap_used_bytes: 0,
            swap_in_use_ratio: None,
            pressure: None,
        };
        assert!(m.available_ratio >= 0.0 && m.available_ratio <= 1.0);
    }
}
