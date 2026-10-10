//! Health aggregation: two sources read into one frame. See ADR-048.
//!
//! The agent reports one frame per host, not one per managed program. With one frame per
//! program, Solution would have to regroup them by host, and whenever the grouping slipped
//! (one frame arriving late) a host would exist in a partly updated state.
//!
//! # Unreadable is not zero
//!
//! [`HostIndicators::degraded_reason`] carries that distinction. A host with a full disk and
//! a host whose disk could not be read must not look the same on screen: one needs action,
//! the other means the observation itself is broken.

use probe_system::{SystemMonitorPort, SystemSnapshot};

use crate::supervise::SoftwareState;

/// Host indicators that matter remotely.
///
/// Not one-to-one with the proto: the totals stay here and do not travel on the upper axis.
/// The lower axis (`HostHealth` to managed software) carries memory and disk totals because
/// managed programs shed their own load by these numbers: a ratio needs the total, and
/// managed software has no way to call `GetHostInfo`. The upper axis (Solution) already
/// holds the spec in its ledger, so [`Self::host_info_revision`] is all it needs.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HostIndicators {
    /// 0.0 to 1.0, normalized by the core count.
    pub cpu_utilization: f64,
    /// Total physical memory. Lower axis only; not sent upward.
    pub memory_total_bytes: u64,
    /// In use.
    pub memory_used_bytes: u64,
    /// Share of swap in use, 0.0 to 1.0; `None` without swap.
    pub swap_in_use_ratio: Option<f64>,
    /// Share of the last 10 s in which some task waited for memory, 0.0 to 1.0; `None` where
    /// the platform does not measure it.
    pub memory_pressure: Option<f64>,
    /// Sum over all mounts. Lower axis only; not sent upward.
    pub disk_total_bytes: u64,
    /// Sum of what is free.
    pub disk_free_bytes: u64,
    /// Logical core count. Sent on neither axis: `cpu_utilization` is already normalized by
    /// it, so a receiver does not need it.
    pub core_count: u32,
    /// Host uptime.
    pub host_uptime_secs: u64,
    /// When non-empty, the values above are not to be trusted.
    pub degraded_reason: String,
    /// Same value as `GetHostInfo.revision`. It is a property of the machine, not of the
    /// snapshot, so the sampler reads it once at startup and stamps it on every frame.
    ///
    /// That lets a [`Self::degraded`] frame carry it too: a broken metric reading and what the
    /// machine is are separate facts.
    pub host_info_revision: String,
}

impl HostIndicators {
    /// The observation failed; carries a reason instead of values.
    #[must_use]
    pub fn degraded(reason: impl Into<String>) -> Self {
        Self {
            degraded_reason: reason.into(),
            ..Self::default()
        }
    }

    /// Whether the values in this frame can be trusted.
    #[must_use]
    pub fn is_usable(&self) -> bool {
        self.degraded_reason.is_empty()
    }

    /// Stamps the identity revision.
    ///
    /// It has a different lifetime from the observation (`snapshot`), so it is set in a
    /// different place: metrics are read every tick, this value once per sampler lifetime.
    #[must_use]
    pub fn with_host_info_revision(mut self, revision: impl Into<String>) -> Self {
        self.host_info_revision = revision.into();
        self
    }
}

/// Observed state of one managed program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagedStatus {
    /// Package name.
    pub package_name: String,
    /// Installed version.
    pub version: String,
    /// Current state.
    pub state: SoftwareState,
}

/// One frame for one host.
#[derive(Debug, Clone, PartialEq)]
pub struct HealthFrame {
    /// Host indicators.
    pub host: HostIndicators,
    /// Managed programs.
    pub managed: Vec<ManagedStatus>,
}

/// Records the name in the missing list and falls back to the default, so the rule
/// *never send a silent 0* lives in one place rather than three.
fn or_missing<T: Default>(
    value: Option<T>,
    name: &'static str,
    missing: &mut Vec<&'static str>,
) -> T {
    value.unwrap_or_else(|| {
        missing.push(name);
        T::default()
    })
}

/// Folds a `probe-system` snapshot into remote indicators.
///
/// Disks arrive per mount but are sent summed: which mount is not needed for a remote
/// judgement, and when it is, `GetStatus` looks at that host directly. Frames are periodic,
/// so their size is a standing bandwidth cost; nothing is carried that is not needed.
#[must_use]
pub fn indicators_from(snapshot: &SystemSnapshot) -> HostIndicators {
    let mut missing: Vec<&'static str> = Vec::new();

    let cpu_utilization = or_missing(
        snapshot.cpu.as_ref().map(|cpu| cpu.utilization),
        "cpu",
        &mut missing,
    );

    let (memory_total_bytes, memory_used_bytes) = or_missing(
        snapshot
            .memory
            .as_ref()
            .map(|memory| (memory.total_bytes, memory.used_bytes)),
        "memory",
        &mut missing,
    );
    // Optional by nature: a host without swap or PSI is not a failed reading.
    let swap_in_use_ratio = snapshot.memory.and_then(|m| m.swap_in_use_ratio);
    let memory_pressure = snapshot.memory.and_then(|m| m.pressure);

    // An empty list is not a failure: enumeration worked and there are no mounts
    // (`probe-system` already separates the two as `Option` and an empty `Vec`).
    let (disk_total_bytes, disk_free_bytes) = or_missing(
        snapshot.disks.as_ref().map(|disks| {
            disks.iter().fold((0u64, 0u64), |(total, free), disk| {
                (
                    total.saturating_add(disk.total_bytes),
                    free.saturating_add(disk.available_bytes),
                )
            })
        }),
        "disks",
        &mut missing,
    );

    HostIndicators {
        cpu_utilization,
        memory_total_bytes,
        memory_used_bytes,
        swap_in_use_ratio,
        memory_pressure,
        disk_total_bytes,
        disk_free_bytes,
        core_count: u32::try_from(snapshot.core_count).unwrap_or(u32::MAX),
        host_uptime_secs: snapshot.uptime_seconds,
        // A partial failure still records a reason. Sending the rest as valid when only the CPU
        // was unreadable would draw a healthy host at 0% CPU.
        degraded_reason: if missing.is_empty() {
            String::new()
        } else {
            format!("no reading for: {}", missing.join(", "))
        },
        // The snapshot does not know the identity; the sampler stamps it with
        // [`HostIndicators::with_host_info_revision`].
        host_info_revision: String::new(),
    }
}

/// Reads the monitor once. A frame goes out even on failure: if reporting stopped when
/// metrics were missing, Solution could not tell *a host whose metrics cannot be read* from
/// *a dead host*.
pub fn read_indicators<M: SystemMonitorPort>(monitor: &mut M) -> HostIndicators {
    match monitor.snapshot() {
        Ok(snapshot) => indicators_from(&snapshot),
        Err(e) => HostIndicators::degraded(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_system::stub::StubSystemMonitor;
    use probe_system::types::{CpuIndicators, DiskIndicators, MemoryIndicators};

    fn cpu(utilization: f64) -> CpuIndicators {
        CpuIndicators {
            utilization,
            pressure: 0.0,
            global_usage_raw_percent: 0.0,
        }
    }

    fn memory(total_bytes: u64, used_bytes: u64) -> MemoryIndicators {
        MemoryIndicators {
            total_bytes,
            used_bytes,
            available_bytes: total_bytes - used_bytes,
            available_ratio: 0.5,
            swap_total_bytes: 0,
            swap_used_bytes: 0,
            swap_in_use_ratio: None,
            pressure: None,
        }
    }

    fn disk(mount: &str, total_bytes: u64, available_bytes: u64) -> DiskIndicators {
        DiskIndicators {
            mount_point: mount.to_owned(),
            name: mount.to_owned(),
            total_bytes,
            available_bytes,
            available_ratio: 0.5,
        }
    }

    fn snapshot(
        cpu: Option<CpuIndicators>,
        memory: Option<MemoryIndicators>,
        disks: Option<Vec<DiskIndicators>>,
    ) -> SystemSnapshot {
        SystemSnapshot {
            timestamp_ms: 0,
            core_count: 8,
            uptime_seconds: 3_600,
            cpu,
            memory,
            disks,
            io: None,
        }
    }

    #[test]
    fn disks_are_summed_across_mounts() {
        let indicators = indicators_from(&snapshot(
            None,
            None,
            Some(vec![disk("C:", 100, 40), disk("D:", 200, 10)]),
        ));
        assert_eq!(indicators.disk_total_bytes, 300);
        assert_eq!(indicators.disk_free_bytes, 50);
    }

    /// Swap and memory pressure ride along when the host has them; a host without them is not a
    /// failed reading.
    #[test]
    fn swap_and_memory_pressure_are_carried_when_the_host_has_them() {
        let mut pressed = memory(16, 8);
        pressed.swap_in_use_ratio = Some(0.25);
        pressed.pressure = Some(0.4);
        let indicators = indicators_from(&snapshot(None, Some(pressed), Some(Vec::new())));
        assert_eq!(indicators.swap_in_use_ratio, Some(0.25));
        assert_eq!(indicators.memory_pressure, Some(0.4));

        let plain = indicators_from(&snapshot(None, Some(memory(16, 8)), Some(Vec::new())));
        assert_eq!(
            (plain.swap_in_use_ratio, plain.memory_pressure),
            (None, None)
        );
        assert!(
            !plain.degraded_reason.contains("memory"),
            "{}",
            plain.degraded_reason
        );
    }

    #[test]
    fn no_mounts_is_not_a_failure() {
        // Enumeration worked and there are no mounts. A reason here would make a healthy reading
        // look broken.
        let indicators = indicators_from(&snapshot(None, None, Some(Vec::new())));
        assert!(
            !indicators.degraded_reason.contains("disks"),
            "{}",
            indicators.degraded_reason
        );
    }

    #[test]
    fn a_partial_reading_still_says_what_is_missing() {
        // Sending a silent 0 when only the CPU was unreadable would draw an idle host.
        let indicators = indicators_from(&snapshot(None, Some(memory(16, 8)), Some(Vec::new())));
        assert!(!indicators.is_usable());
        assert_eq!(indicators.degraded_reason, "no reading for: cpu");
        assert_eq!(
            indicators.memory_total_bytes, 16,
            "what was read is still carried"
        );
    }

    #[test]
    fn a_full_reading_carries_no_reason() {
        let indicators = indicators_from(&snapshot(
            Some(cpu(0.25)),
            Some(memory(16, 8)),
            Some(Vec::new()),
        ));
        assert!(indicators.is_usable());
        assert_eq!(indicators.core_count, 8);
        assert_eq!(indicators.host_uptime_secs, 3_600);
    }

    #[test]
    fn a_failed_read_becomes_a_reason_not_a_silence() {
        // If reporting stopped, Solution could not tell a host whose metrics cannot be read from
        // a dead host.
        let mut monitor = StubSystemMonitor::erroring(Vec::new());
        let indicators = read_indicators(&mut monitor);
        assert!(!indicators.is_usable());
        assert!(!indicators.degraded_reason.is_empty());
    }
}
