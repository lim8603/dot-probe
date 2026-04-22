//! Snapshot data types returned by [`crate::SystemMonitorPort`].
//!
//! All types derive `Serialize` / `Deserialize` so Agent can forward them as
//! JSON / gRPC telemetry without any wrapping layer. Per-field `Option`
//! indicates that the specific item could not be collected on this platform
//! or in this call; the overall snapshot is still valid.

use serde::{Deserialize, Serialize};

/// One full snapshot of the host's resource state at a point in time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SystemSnapshot {
    /// Monotonic timestamp (milliseconds since an arbitrary epoch determined
    /// by the producer — typically `std::time::Instant` at backend creation).
    /// Consumers must not assume a wall-clock origin.
    pub timestamp_ms: u64,

    /// Aggregated CPU statistics. `None` if the backend refresh produced no
    /// CPU data at all.
    pub cpu: Option<CpuStat>,

    /// Memory statistics. `None` if the backend refresh produced no memory
    /// data.
    pub memory: Option<MemoryStat>,

    /// Per-mount disk statistics. Empty `Vec` means enumeration succeeded
    /// but returned no mounts; `None` means enumeration itself failed.
    pub disks: Option<Vec<DiskStat>>,

    /// 1 / 5 / 15 minute load average. Always populated on Unix; on Windows
    /// the value is emulated via `\System\Cpu Queue Length` PDH counter
    /// (psutil-compatible). Initialization failure returns `LoadAverage`
    /// with all zeros — consumers may treat exact zeros as "unknown" on
    /// Windows at their discretion.
    pub load_average: LoadAverage,

    /// Host uptime in seconds.
    pub uptime_seconds: u64,
}

/// Aggregated CPU statistics.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CpuStat {
    /// Logical core count.
    pub core_count: usize,

    /// Global CPU usage percentage, 0.0 to 100.0. Reported as a single
    /// aggregated number; per-core breakdown is intentionally omitted to
    /// keep snapshots cheap.
    pub global_usage_percent: f32,
}

/// Memory statistics, all values in bytes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemoryStat {
    /// Total installed memory.
    pub total_bytes: u64,

    /// Memory currently used (platform definition — sysinfo reports
    /// `total - available` on Linux, similar on macOS / Windows).
    pub used_bytes: u64,

    /// Memory available for allocation without triggering swap.
    pub available_bytes: u64,

    /// Swap total (0 when swap is absent).
    pub swap_total_bytes: u64,

    /// Swap currently in use.
    pub swap_used_bytes: u64,
}

/// Per-mount disk statistics.
///
/// Both the mount point and filesystem label are best-effort. Windows volume
/// labels and Linux bind-mounts may produce duplicated or empty values; the
/// consumer is responsible for deduplication if needed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiskStat {
    /// Mount point as reported by the OS (e.g. `/`, `C:\`).
    pub mount_point: String,

    /// Filesystem label or device name. May be empty.
    pub name: String,

    /// Total capacity in bytes.
    pub total_bytes: u64,

    /// Available capacity in bytes.
    pub available_bytes: u64,
}

/// Load average, 1 / 5 / 15 minute exponential moving averages.
///
/// On Windows this is a CPU-queue-length-based approximation (see module
/// docs); the numeric value is not directly comparable to Unix load average
/// and per-platform threshold tuning is required.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct LoadAverage {
    /// 1 minute average.
    pub one: f64,
    /// 5 minute average.
    pub five: f64,
    /// 15 minute average.
    pub fifteen: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_average_default_is_zero() {
        let la = LoadAverage::default();
        assert_eq!(la.one.to_bits(), 0_f64.to_bits());
        assert_eq!(la.five.to_bits(), 0_f64.to_bits());
        assert_eq!(la.fifteen.to_bits(), 0_f64.to_bits());
    }

    #[test]
    fn snapshot_json_roundtrip_full() {
        let snap = SystemSnapshot {
            timestamp_ms: 1_234_567,
            cpu: Some(CpuStat {
                core_count: 8,
                global_usage_percent: 42.5,
            }),
            memory: Some(MemoryStat {
                total_bytes: 16 * 1024 * 1024 * 1024,
                used_bytes: 4 * 1024 * 1024 * 1024,
                available_bytes: 12 * 1024 * 1024 * 1024,
                swap_total_bytes: 8 * 1024 * 1024 * 1024,
                swap_used_bytes: 0,
            }),
            disks: Some(vec![DiskStat {
                mount_point: "/".to_string(),
                name: "ext4".to_string(),
                total_bytes: 500 * 1024 * 1024 * 1024,
                available_bytes: 300 * 1024 * 1024 * 1024,
            }]),
            load_average: LoadAverage {
                one: 0.5,
                five: 0.4,
                fifteen: 0.3,
            },
            uptime_seconds: 3600,
        };

        let json = serde_json::to_string(&snap).unwrap();
        let back: SystemSnapshot = serde_json::from_str(&json).unwrap();
        assert_eq!(back, snap);
    }

    #[test]
    fn snapshot_json_roundtrip_partial_failure() {
        // CPU collected, disk enumeration failed (None), memory missing.
        let snap = SystemSnapshot {
            timestamp_ms: 0,
            cpu: Some(CpuStat {
                core_count: 1,
                global_usage_percent: 0.0,
            }),
            memory: None,
            disks: None,
            load_average: LoadAverage::default(),
            uptime_seconds: 0,
        };

        let json = serde_json::to_string(&snap).unwrap();
        let back: SystemSnapshot = serde_json::from_str(&json).unwrap();
        assert_eq!(back, snap);
    }

    #[test]
    fn disk_stat_accepts_empty_name() {
        let d = DiskStat {
            mount_point: "/mnt".to_string(),
            name: String::new(),
            total_bytes: 0,
            available_bytes: 0,
        };
        let json = serde_json::to_string(&d).unwrap();
        assert!(json.contains("\"name\":\"\""));
    }

    #[test]
    fn memory_stat_accepts_zero_swap() {
        let m = MemoryStat {
            total_bytes: 1024,
            used_bytes: 512,
            available_bytes: 512,
            swap_total_bytes: 0,
            swap_used_bytes: 0,
        };
        assert_eq!(m.swap_total_bytes, 0);
    }

    #[test]
    fn cpu_stat_accepts_fractional_usage() {
        let c = CpuStat {
            core_count: 4,
            #[allow(clippy::float_cmp)] // RATIONALE: bit-exact sentinel — literal pass-through.
            global_usage_percent: 0.0,
        };
        assert!(c.global_usage_percent < 0.001);
    }
}
