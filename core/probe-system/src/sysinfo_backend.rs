//! Real [`crate::SystemMonitorPort`] implementation wrapping the `sysinfo` crate.
//!
//! Not compiled on wasm targets. Call `snapshot()` from a slow-cadence thread
//! (1–5 Hz typical) — each call triggers CPU / memory / disk refresh syscalls.

use crate::{
    CpuStat, DiskStat, LoadAverage, MemoryStat, SystemError, SystemMonitorPort, SystemSnapshot,
};
use std::time::Instant;
use sysinfo::{Disks, MemoryRefreshKind, System};

/// `sysinfo`-backed implementation.
///
/// The struct owns a `sysinfo::System` handle and a monotonic epoch so every
/// snapshot timestamp is stable across the process lifetime.
pub struct SysinfoBackend {
    system: System,
    disks: Disks,
    epoch: Instant,
}

impl SysinfoBackend {
    /// Construct a backend with fully-initialized CPU / memory / disk lists.
    ///
    /// The first CPU usage sample after construction is always zero because
    /// sysinfo needs two refreshes separated by at least
    /// `sysinfo::MINIMUM_CPU_UPDATE_INTERVAL`. Callers that care about the
    /// first reading should discard the first `snapshot()` or wait the
    /// documented interval before sampling.
    ///
    /// # Errors
    /// Currently infallible on the constructor path (sysinfo does not surface
    /// init errors), but reserved for future backends that may fail to
    /// allocate OS handles. Returning `Result` avoids a breaking change if
    /// that becomes necessary.
    pub fn new() -> Result<Self, SystemError> {
        let system = System::new_all();
        let disks = Disks::new_with_refreshed_list();
        Ok(Self {
            system,
            disks,
            epoch: Instant::now(),
        })
    }

    fn collect_cpu(&mut self) -> Option<CpuStat> {
        self.system.refresh_cpu_usage();
        let core_count = self.system.cpus().len();
        if core_count == 0 {
            return None;
        }
        Some(CpuStat {
            core_count,
            global_usage_percent: self.system.global_cpu_usage(),
        })
    }

    fn collect_memory(&mut self) -> Option<MemoryStat> {
        self.system
            .refresh_memory_specifics(MemoryRefreshKind::everything());
        let total = self.system.total_memory();
        if total == 0 {
            return None;
        }
        Some(MemoryStat {
            total_bytes: total,
            used_bytes: self.system.used_memory(),
            available_bytes: self.system.available_memory(),
            swap_total_bytes: self.system.total_swap(),
            swap_used_bytes: self.system.used_swap(),
        })
    }

    // `sysinfo` does not signal disk-enumeration failure separately, so this
    // helper always succeeds; the `SystemSnapshot::disks` field stays
    // `Option<_>` so future backends can report enumeration failure by
    // returning `None` at the call site.
    fn collect_disks(&mut self) -> Vec<DiskStat> {
        self.disks.refresh(true);
        self.disks
            .list()
            .iter()
            .map(|d| DiskStat {
                mount_point: d.mount_point().to_string_lossy().into_owned(),
                name: d.name().to_string_lossy().into_owned(),
                total_bytes: d.total_space(),
                available_bytes: d.available_space(),
            })
            .collect()
    }
}

impl SystemMonitorPort for SysinfoBackend {
    fn snapshot(&mut self) -> Result<SystemSnapshot, SystemError> {
        let cpu = self.collect_cpu();
        let memory = self.collect_memory();
        let disks = Some(self.collect_disks());
        let la = System::load_average();
        let load_average = LoadAverage {
            one: la.one,
            five: la.five,
            fifteen: la.fifteen,
        };
        // SAFETY: elapsed().as_millis() returns u128; Probe process lifetimes
        // will not exceed u64::MAX milliseconds (~584 million years).
        #[allow(clippy::cast_possible_truncation)]
        let timestamp_ms = self.epoch.elapsed().as_millis() as u64;

        Ok(SystemSnapshot {
            timestamp_ms,
            cpu,
            memory,
            disks,
            load_average,
            uptime_seconds: System::uptime(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_returns_backend() {
        let backend = SysinfoBackend::new();
        assert!(backend.is_ok());
    }

    #[test]
    fn snapshot_produces_cpu_and_memory() {
        let mut backend = SysinfoBackend::new().expect("backend init");
        let snap = backend.snapshot().expect("snapshot");
        // On any machine capable of running this test, CPU and memory are
        // both populated. Load average / uptime may vary wildly, so we only
        // assert presence of the always-populated items.
        assert!(snap.cpu.is_some(), "cpu should be present");
        assert!(snap.memory.is_some(), "memory should be present");
        assert!(snap.disks.is_some(), "disks enumeration returns Some(_)");
    }

    #[test]
    fn snapshot_timestamps_are_monotonic() {
        let mut backend = SysinfoBackend::new().expect("backend init");
        let a = backend.snapshot().expect("first snapshot");
        // Spin briefly to guarantee monotonic clock advances at least 1 ms.
        std::thread::sleep(std::time::Duration::from_millis(2));
        let b = backend.snapshot().expect("second snapshot");
        assert!(
            b.timestamp_ms >= a.timestamp_ms,
            "timestamps must be monotonic"
        );
    }
}
