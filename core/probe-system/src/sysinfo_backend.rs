//! Real [`crate::SystemMonitorPort`] implementation wrapping the `sysinfo` crate.
//!
//! Not compiled on wasm targets. Call `snapshot()` from a slow-cadence thread
//! (1–5 Hz typical) — each call triggers CPU / memory / disk refresh
//! syscalls.
//!
//! This file is where platform normalization happens. `sysinfo` reports raw
//! counters; we translate them into the consumer-facing indicators defined
//! in [`crate::types`].

use crate::io_backend::IoBackend;
use crate::{
    CpuIndicators, DiskIndicators, MemoryIndicators, PlatformInfo, SystemError, SystemMonitorPort,
    SystemSnapshot,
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
    io: IoBackend,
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
        let io = IoBackend::new();
        Ok(Self {
            system,
            disks,
            epoch: Instant::now(),
            io,
        })
    }

    fn core_count(&self) -> usize {
        self.system.cpus().len()
    }

    fn build_cpu_indicators(&mut self, core_count: usize) -> Option<CpuIndicators> {
        if core_count == 0 {
            return None;
        }
        self.system.refresh_cpu_usage();
        let raw_percent = self.system.global_cpu_usage();
        let utilization = f64::from(raw_percent) / 100.0;
        let la_one = System::load_average().one;
        // Core counts are far below 2^52, so the f64 cast is exact.
        #[allow(clippy::cast_precision_loss)]
        let core_f = core_count as f64;
        let pressure = platform_cpu_pressure(la_one, core_f);
        Some(CpuIndicators {
            utilization,
            pressure,
            global_usage_raw_percent: raw_percent,
        })
    }

    fn build_memory_indicators(&mut self) -> Option<MemoryIndicators> {
        self.system
            .refresh_memory_specifics(MemoryRefreshKind::everything());
        let total = self.system.total_memory();
        if total == 0 {
            return None;
        }
        let available = self.system.available_memory();
        let swap_total = self.system.total_swap();
        let swap_used = self.system.used_swap();
        // f64 loses precision only above 2^53 bytes (~9 PB), which no host
        // reaches.
        #[allow(clippy::cast_precision_loss)]
        let available_ratio = available as f64 / total as f64;
        let swap_in_use_ratio = if swap_total == 0 {
            None
        } else {
            #[allow(clippy::cast_precision_loss)]
            let r = swap_used as f64 / swap_total as f64;
            Some(r)
        };
        Some(MemoryIndicators {
            total_bytes: total,
            used_bytes: self.system.used_memory(),
            available_bytes: available,
            available_ratio,
            swap_total_bytes: swap_total,
            swap_used_bytes: swap_used,
            swap_in_use_ratio,
            pressure: memory_pressure(),
        })
    }

    /// Per-mount disk indicators.
    ///
    /// `sysinfo` does not signal disk-enumeration failure separately, so this
    /// always succeeds; `SystemSnapshot::disks` stays `Option<_>` so other
    /// backends can report enumeration failure as `None`.
    fn build_disk_indicators(&mut self) -> Vec<DiskIndicators> {
        self.disks.refresh(true);
        self.disks
            .list()
            .iter()
            .map(|d| {
                let total = d.total_space();
                let available = d.available_space();
                let available_ratio = if total == 0 {
                    0.0
                } else {
                    // f64 loses precision only above 2^53 bytes.
                    #[allow(clippy::cast_precision_loss)]
                    let r = available as f64 / total as f64;
                    r
                };
                DiskIndicators {
                    mount_point: d.mount_point().to_string_lossy().into_owned(),
                    name: d.name().to_string_lossy().into_owned(),
                    total_bytes: total,
                    available_bytes: available,
                    available_ratio,
                }
            })
            .collect()
    }
}

impl SystemMonitorPort for SysinfoBackend {
    fn snapshot(&mut self) -> Result<SystemSnapshot, SystemError> {
        let core_count = self.core_count();
        let cpu = self.build_cpu_indicators(core_count);
        let memory = self.build_memory_indicators();
        let disks = Some(self.build_disk_indicators());
        // `as_millis()` is u128; u64 milliseconds cover ~584 million years.
        #[allow(clippy::cast_possible_truncation)]
        let timestamp_ms = self.epoch.elapsed().as_millis() as u64;

        Ok(SystemSnapshot {
            timestamp_ms,
            core_count,
            uptime_seconds: System::uptime(),
            cpu,
            memory,
            disks,
            io: self.io.sample(),
        })
    }

    fn platform(&mut self) -> Result<PlatformInfo, SystemError> {
        // `std::env::consts` beats asking `sysinfo` for these two: they are
        // properties of the binary that is running, and that is exactly the
        // question a release catalog asks. A host may report an `x86_64`
        // kernel while running us under emulation, and then the build that
        // matches is the emulated one.
        let os = std::env::consts::OS.to_owned();
        let arch = std::env::consts::ARCH.to_owned();

        let core_count = self.core_count();
        let cpu_model = self
            .system
            .cpus()
            .first()
            .map(|cpu| cpu.brand().trim().to_owned())
            .filter(|brand| !brand.is_empty());

        let disk_total_bytes = Disks::new_with_refreshed_list()
            .iter()
            .map(sysinfo::Disk::total_space)
            .sum();

        // Sorting is part of the contract: if the order moved, two readings of
        // the same machine would differ and the list could not serve as a
        // fingerprint. The all-zero address (loopback and similar) is on every
        // machine and tells nothing apart, so it is dropped.
        let mut mac_addresses: Vec<String> = sysinfo::Networks::new_with_refreshed_list()
            .values()
            .map(|net| net.mac_address().to_string().to_lowercase())
            .filter(|mac| mac != "00:00:00:00:00:00")
            .collect();
        mac_addresses.sort_unstable();
        mac_addresses.dedup();

        Ok(PlatformInfo {
            os,
            arch,
            os_version: System::kernel_version(),
            os_name: System::long_os_version().or_else(System::name),
            host_name: System::host_name(),
            cpu_model,
            core_count,
            memory_total_bytes: self.system.total_memory(),
            disk_total_bytes,
            mac_addresses,
        })
    }

    fn process_matches(&mut self, pid: u32, exe_name: &str) -> Result<bool, SystemError> {
        // Refresh only the process table — the whole point of this call is that it
        // is cheaper than a full `new_all`, and it is made on the rare recovery
        // path (a managed process the agent lost the handle to), not every frame.
        self.system
            .refresh_processes(sysinfo::ProcessesToUpdate::All, true);
        let Some(process) = self.system.process(sysinfo::Pid::from_u32(pid)) else {
            return Ok(false); // no live process holds this pid
        };
        Ok(exe_name_matches(process, exe_name))
    }

    fn kill_matching(&mut self, pid: u32, exe_name: &str) -> Result<bool, SystemError> {
        self.system
            .refresh_processes(sysinfo::ProcessesToUpdate::All, true);
        let Some(process) = self.system.process(sysinfo::Pid::from_u32(pid)) else {
            return Ok(false); // nothing holds this pid — already down
        };
        // The pid-reuse guard: if the name no longer matches, the process we meant
        // to kill is gone and something else took its pid. Report "already down"
        // rather than terminating an unrelated process.
        if !exe_name_matches(process, exe_name) {
            return Ok(false);
        }
        // `kill()` sends SIGKILL (Unix) / TerminateProcess (Windows) — the hard,
        // no-cleanup stop the "force" in force-stop means. Returns whether the
        // signal was dispatched.
        Ok(process.kill())
    }
}

/// Whether `process`'s executable file name matches `exe_name`
/// (case-insensitive) — the pid-reuse guard.
///
/// Matches the file name, not the full path: the agent knows the launch
/// command's name, and `exe()` may be absolute or (rarely) empty depending on OS
/// permissions. When `exe()` is unavailable, fall back to the process name
/// sysinfo carries, which is populated more often.
fn exe_name_matches(process: &sysinfo::Process, exe_name: &str) -> bool {
    process
        .exe()
        .and_then(std::path::Path::file_name)
        .map_or_else(
            || process.name().eq_ignore_ascii_case(exe_name),
            |name| name.eq_ignore_ascii_case(exe_name),
        )
}

/// Memory pressure where the platform measures it. See [`MemoryIndicators::pressure`].
fn memory_pressure() -> Option<f64> {
    #[cfg(target_os = "linux")]
    {
        crate::io_backend::psi_some_fraction("/proc/pressure/memory")
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

#[cfg(test)]
mod platform_tests {
    use crate::{SysinfoBackend, SystemMonitorPort};

    /// The two fields a release catalog keys on must never be empty — a blank
    /// `arch` would let an `x86_64` build onto an `aarch64` host, where it
    /// installs cleanly and then refuses to start.
    #[test]
    fn os_and_arch_are_always_answered() {
        let mut backend = SysinfoBackend::new().expect("backend");
        let info = backend.platform().expect("platform");
        assert!(!info.os.is_empty());
        assert!(!info.arch.is_empty());
        assert!(
            info.core_count > 0,
            "a host with no cores cannot be running us"
        );
    }

    /// **A fingerprint that changes between two readings is not a fingerprint.**
    /// The MAC list is sorted for exactly this reason; if enumeration order
    /// leaked through, the same machine would look like two.
    #[test]
    fn reading_the_same_host_twice_gives_the_same_answer() {
        let mut backend = SysinfoBackend::new().expect("backend");
        let first = backend.platform().expect("first");
        let second = backend.platform().expect("second");
        assert_eq!(first.mac_addresses, second.mac_addresses);
        assert_eq!(first.os, second.os);
        assert_eq!(first.arch, second.arch);
        assert_eq!(first.core_count, second.core_count);
        assert!(
            first.mac_addresses.windows(2).all(|w| w[0] <= w[1]),
            "sorting is part of the contract: {:?}",
            first.mac_addresses
        );
    }

    /// `process_matches` finds a live process by pid **and** name, and the
    /// name check makes a stale pid (reused by something else) read as "not ours"
    /// rather than a false positive that force-kill would act on.
    #[test]
    fn process_matches_finds_this_process_and_guards_against_pid_reuse() {
        let mut backend = SysinfoBackend::new().expect("backend");
        let exe = std::env::current_exe().expect("current exe");
        let name = exe.file_name().unwrap().to_str().unwrap();

        // Our own process: alive, and named what we say.
        assert!(
            backend.process_matches(std::process::id(), name).unwrap(),
            "our own pid+name must match"
        );
        // Same live pid, wrong name → the pid-reuse guard rejects it.
        assert!(
            !backend
                .process_matches(std::process::id(), "not-a-real-probe-binary")
                .unwrap()
        );
        // A pid nothing holds → not running.
        assert!(!backend.process_matches(u32::MAX - 1, name).unwrap());
    }

    /// A short-lived child process the test can spawn on any OS, plus the file
    /// name its pid runs under. Windows has no bare `sleep` binary but `ping`
    /// runs a bounded wait without a console; Unix has `sleep`.
    #[cfg(target_os = "windows")]
    const SLEEPER: (&str, &[&str], &str) = ("ping", &["-n", "30", "127.0.0.1"], "ping.exe");
    #[cfg(not(target_os = "windows"))]
    const SLEEPER: (&str, &[&str], &str) = ("sleep", &["30"], "sleep");

    /// `kill_matching` force-kills a real child by pid, but the name
    /// guard makes a wrong-name call a no-op (never kills the wrong process), and
    /// a pid nothing holds reads as "already down".
    #[test]
    fn kill_matching_kills_a_real_child_and_guards_pid_reuse() {
        use std::process::{Command, Stdio};
        let mut backend = SysinfoBackend::new().expect("backend");
        let (cmd, args, name) = SLEEPER;
        let mut child = Command::new(cmd)
            .args(args)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn sleeper");
        let pid = child.id();

        // Wrong name → the reuse guard refuses; the child is untouched.
        assert!(
            !backend
                .kill_matching(pid, "definitely-not-the-sleeper")
                .unwrap(),
            "a name mismatch must not kill"
        );
        assert!(
            backend.process_matches(pid, name).unwrap(),
            "the guarded no-op left the child alive"
        );

        // Matching name → the signal is sent and the child dies.
        assert!(
            backend.kill_matching(pid, name).unwrap(),
            "a matching kill dispatches the signal"
        );
        let _ = child.wait(); // reap it so the process table clears
        assert!(
            !backend.process_matches(pid, name).unwrap(),
            "the process is gone after the kill"
        );

        // A pid nothing holds → already down, not an error.
        assert!(!backend.kill_matching(u32::MAX - 1, name).unwrap());
    }
}

/// Platform-normalized CPU pressure derivation — Windows.
///
/// Exposed as a free function so unit tests can exercise the arithmetic
/// without spinning up a real `sysinfo::System`.
#[cfg(target_os = "windows")]
fn platform_cpu_pressure(load_avg_one: f64, core_count: f64) -> f64 {
    // `sysinfo` maps Windows load_average to the `\System\Cpu Queue Length`
    // PDH counter, which excludes currently-running threads. Dividing by
    // core count yields "extra waiting work per core" directly — no `-1.0`
    // adjustment is needed.
    if core_count <= 0.0 {
        return 0.0;
    }
    (load_avg_one / core_count).max(0.0)
}

/// Platform-normalized CPU pressure derivation — Unix (Linux / macOS / BSD).
///
/// Exposed as a free function so unit tests can exercise the arithmetic
/// without spinning up a real `sysinfo::System`.
#[cfg(not(target_os = "windows"))]
fn platform_cpu_pressure(load_avg_one: f64, core_count: f64) -> f64 {
    // Unix `loadavg.one` counts R + D threads; steady state on a fully-loaded
    // but not-backlogged system is `load == core_count`. Subtract that
    // baseline before dividing so `0.0` means "no backlog" regardless of
    // core count.
    if core_count <= 0.0 {
        return 0.0;
    }
    (load_avg_one / core_count - 1.0).max(0.0)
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
    fn snapshot_produces_cpu_memory_and_disks() {
        let mut backend = SysinfoBackend::new().expect("backend init");
        let snap = backend.snapshot().expect("snapshot");
        assert!(snap.cpu.is_some(), "cpu should be present");
        assert!(snap.memory.is_some(), "memory should be present");
        assert!(snap.disks.is_some(), "disks enumeration returns Some(_)");
        assert!(snap.core_count > 0, "core_count must be positive");
        // `io` is platform-dependent: Linux with PSI will populate it;
        // Windows may need warmup (2nd sample) before returning Some;
        // macOS returns None. Either `Some` or `None` is a legitimate
        // outcome for a single-shot test.
        if let Some(io) = snap.io {
            assert!(
                (0.0..=1.0).contains(&io.saturation),
                "io.saturation out of [0,1]: {}",
                io.saturation
            );
        }
    }

    #[test]
    fn snapshot_timestamps_are_monotonic() {
        let mut backend = SysinfoBackend::new().expect("backend init");
        let a = backend.snapshot().expect("first snapshot");
        std::thread::sleep(std::time::Duration::from_millis(2));
        let b = backend.snapshot().expect("second snapshot");
        assert!(
            b.timestamp_ms >= a.timestamp_ms,
            "timestamps must be monotonic"
        );
    }

    #[test]
    fn cpu_indicators_have_bounded_utilization() {
        let mut backend = SysinfoBackend::new().expect("backend init");
        let snap = backend.snapshot().expect("snapshot");
        let cpu = snap.cpu.expect("cpu present");
        assert!(
            (0.0..=1.0).contains(&cpu.utilization),
            "utilization must be in [0, 1], got {}",
            cpu.utilization
        );
        assert!(cpu.pressure >= 0.0, "pressure is non-negative");
    }

    #[test]
    fn memory_indicators_have_bounded_available_ratio() {
        let mut backend = SysinfoBackend::new().expect("backend init");
        let snap = backend.snapshot().expect("snapshot");
        let mem = snap.memory.expect("memory present");
        assert!(
            (0.0..=1.0).contains(&mem.available_ratio),
            "available_ratio must be in [0, 1], got {}",
            mem.available_ratio
        );
    }

    #[test]
    fn pressure_saturation_point_matches_platform_definition() {
        #[cfg(not(target_os = "windows"))]
        {
            // Unix: load == cores means no backlog.
            let p = platform_cpu_pressure(4.0, 4.0);
            assert!(p < f64::EPSILON, "Unix: load==cores means pressure 0");
        }
        #[cfg(target_os = "windows")]
        {
            // Windows: queue==cores means pressure 1.0 (one waiting thread
            // per core on top of the running ones).
            let p = platform_cpu_pressure(4.0, 4.0);
            assert!((p - 1.0).abs() < f64::EPSILON);
        }
    }

    #[test]
    fn pressure_rises_with_oversubscription() {
        #[cfg(not(target_os = "windows"))]
        {
            // Unix load 8 on 4 cores → (8/4) - 1 = 1.0.
            let p = platform_cpu_pressure(8.0, 4.0);
            assert!((p - 1.0).abs() < f64::EPSILON);
        }
        #[cfg(target_os = "windows")]
        {
            // Windows queue 8 on 4 cores → 2.0.
            let p = platform_cpu_pressure(8.0, 4.0);
            assert!((p - 2.0).abs() < f64::EPSILON);
        }
    }

    #[test]
    fn pressure_clamps_to_zero_when_core_count_is_zero() {
        let p = platform_cpu_pressure(5.0, 0.0);
        assert!(p < f64::EPSILON);
    }

    #[test]
    fn pressure_never_negative_under_light_load() {
        #[cfg(not(target_os = "windows"))]
        {
            // load 1 on 4 cores → raw -0.75, clamped to 0.
            let p = platform_cpu_pressure(1.0, 4.0);
            assert!(p < f64::EPSILON);
        }
        #[cfg(target_os = "windows")]
        {
            // queue 1 on 4 cores → 0.25.
            let p = platform_cpu_pressure(1.0, 4.0);
            assert!(p > 0.0 && p < 0.5);
        }
    }
}
