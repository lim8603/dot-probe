//! Deterministic fixture implementation of [`crate::SystemMonitorPort`].
//!
//! `StubSystemMonitor` replays a pre-built queue of snapshots for tests. It
//! never calls the OS and therefore compiles on every target, including wasm.

use crate::{PlatformInfo, SystemError, SystemMonitorPort, SystemSnapshot};
use std::collections::VecDeque;

/// Deterministic stub for [`SystemMonitorPort`] backed by a queue of
/// pre-built snapshots.
///
/// When the queue is exhausted, behavior depends on [`StubExhaustion`]
/// configured at construction:
/// - `RepeatLast`: repeat the last snapshot indefinitely (useful for
///   steady-state tests).
/// - `ErrorAfter`: return [`SystemError::Refresh`] (useful for exercising
///   error-handling paths).
#[derive(Debug)]
pub struct StubSystemMonitor {
    queue: VecDeque<SystemSnapshot>,
    last: Option<SystemSnapshot>,
    exhaustion: StubExhaustion,
    platform: PlatformInfo,
    /// `(pid, exe_name)` pairs the stub reports as live, for
    /// [`process_matches`](SystemMonitorPort::process_matches) (B46). Empty by
    /// default — nothing is running unless a test says so.
    live_processes: Vec<(u32, String)>,
}

/// The machine the stub claims to be until a test says otherwise.
fn default_platform() -> PlatformInfo {
    PlatformInfo {
        os: "linux".to_owned(),
        arch: "x86_64".to_owned(),
        os_version: Some("6.8.0-stub".to_owned()),
        os_name: Some("Probe Stub Linux".to_owned()),
        host_name: Some("stub-host".to_owned()),
        cpu_model: Some("Stub CPU".to_owned()),
        core_count: 4,
        memory_total_bytes: 16 * 1024 * 1024 * 1024,
        disk_total_bytes: 512 * 1024 * 1024 * 1024,
        mac_addresses: vec!["02:00:00:00:00:01".to_owned()],
    }
}

/// Behavior when the stub's pre-built queue runs out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StubExhaustion {
    /// Repeat the last snapshot forever. Requires at least one enqueued
    /// snapshot or the first call returns an error.
    RepeatLast,
    /// Return [`SystemError::Refresh`] on every call past the last one.
    ErrorAfter,
}

impl StubSystemMonitor {
    /// Create a stub that repeats the last snapshot once the queue is empty.
    #[must_use]
    pub fn repeating(snapshots: Vec<SystemSnapshot>) -> Self {
        Self {
            queue: snapshots.into(),
            last: None,
            exhaustion: StubExhaustion::RepeatLast,
            platform: default_platform(),
            live_processes: Vec::new(),
        }
    }

    /// Create a stub that errors after the queue is drained.
    #[must_use]
    pub fn erroring(snapshots: Vec<SystemSnapshot>) -> Self {
        Self {
            queue: snapshots.into(),
            last: None,
            exhaustion: StubExhaustion::ErrorAfter,
            platform: default_platform(),
            live_processes: Vec::new(),
        }
    }

    /// Report `(pid, exe_name)` as a live process — for tests exercising the
    /// `Unresponsive` recovery path (B46).
    #[must_use]
    pub fn with_live_process(mut self, pid: u32, exe_name: impl Into<String>) -> Self {
        self.live_processes.push((pid, exe_name.into()));
        self
    }

    /// Claim to be a specific machine — for tests that fingerprint hosts.
    #[must_use]
    pub fn with_platform(mut self, platform: PlatformInfo) -> Self {
        self.platform = platform;
        self
    }

    /// Remaining queued snapshots.
    #[must_use]
    pub fn remaining(&self) -> usize {
        self.queue.len()
    }
}

impl SystemMonitorPort for StubSystemMonitor {
    fn snapshot(&mut self) -> Result<SystemSnapshot, SystemError> {
        if let Some(next) = self.queue.pop_front() {
            self.last = Some(next.clone());
            return Ok(next);
        }
        match self.exhaustion {
            StubExhaustion::RepeatLast => self.last.clone().ok_or_else(|| {
                SystemError::Refresh("stub queue empty, no last snapshot".to_string())
            }),
            StubExhaustion::ErrorAfter => {
                Err(SystemError::Refresh("stub queue exhausted".to_string()))
            }
        }
    }

    /// A fixed description, so a test that fingerprints a host gets the same
    /// answer twice. Override with [`with_platform`](Self::with_platform)
    /// when a test needs a specific machine.
    fn platform(&mut self) -> Result<PlatformInfo, SystemError> {
        Ok(self.platform.clone())
    }

    fn process_matches(&mut self, pid: u32, exe_name: &str) -> Result<bool, SystemError> {
        Ok(self
            .live_processes
            .iter()
            .any(|(p, name)| *p == pid && name.eq_ignore_ascii_case(exe_name)))
    }

    fn kill_matching(&mut self, pid: u32, exe_name: &str) -> Result<bool, SystemError> {
        // Removing the matching entry models the process dying, so a later
        // `process_matches` reads it as gone — that is what lets a test drive
        // Unresponsive → force-stop → Stopped (B46-B).
        let before = self.live_processes.len();
        self.live_processes
            .retain(|(p, name)| !(*p == pid && name.eq_ignore_ascii_case(exe_name)));
        Ok(self.live_processes.len() != before)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CpuIndicators, MemoryIndicators, SystemSnapshot};

    fn make_snap(ts: u64) -> SystemSnapshot {
        SystemSnapshot {
            timestamp_ms: ts,
            core_count: 4,
            uptime_seconds: ts / 1000,
            cpu: Some(CpuIndicators {
                utilization: 0.10,
                pressure: 0.0,
                global_usage_raw_percent: 10.0,
            }),
            memory: Some(MemoryIndicators {
                total_bytes: 1024,
                used_bytes: 512,
                available_bytes: 512,
                available_ratio: 0.5,
                swap_total_bytes: 0,
                swap_used_bytes: 0,
                swap_in_use_ratio: None,
            }),
            disks: Some(vec![]),
            io: None,
        }
    }

    #[test]
    fn drains_queue_in_order() {
        let mut stub = StubSystemMonitor::repeating(vec![make_snap(1), make_snap(2), make_snap(3)]);
        assert_eq!(stub.snapshot().unwrap().timestamp_ms, 1);
        assert_eq!(stub.snapshot().unwrap().timestamp_ms, 2);
        assert_eq!(stub.snapshot().unwrap().timestamp_ms, 3);
    }

    #[test]
    fn repeating_replays_last_after_drain() {
        let mut stub = StubSystemMonitor::repeating(vec![make_snap(7)]);
        assert_eq!(stub.snapshot().unwrap().timestamp_ms, 7);
        assert_eq!(stub.snapshot().unwrap().timestamp_ms, 7);
        assert_eq!(stub.snapshot().unwrap().timestamp_ms, 7);
    }

    #[test]
    fn erroring_returns_refresh_error_after_drain() {
        let mut stub = StubSystemMonitor::erroring(vec![make_snap(1)]);
        assert!(stub.snapshot().is_ok());
        let err = stub.snapshot().unwrap_err();
        assert!(matches!(err, SystemError::Refresh(_)));
    }

    #[test]
    fn empty_repeating_stub_errors_on_first_call() {
        let mut stub = StubSystemMonitor::repeating(vec![]);
        assert!(stub.snapshot().is_err());
    }

    #[test]
    fn remaining_reflects_queue_length() {
        let stub = StubSystemMonitor::repeating(vec![make_snap(1), make_snap(2)]);
        assert_eq!(stub.remaining(), 2);
    }

    #[test]
    fn remaining_decreases_as_snapshots_consumed() {
        let mut stub = StubSystemMonitor::repeating(vec![make_snap(1), make_snap(2)]);
        let _ = stub.snapshot();
        assert_eq!(stub.remaining(), 1);
        let _ = stub.snapshot();
        assert_eq!(stub.remaining(), 0);
    }

    #[test]
    fn erroring_preserves_error_after_multiple_calls() {
        let mut stub = StubSystemMonitor::erroring(vec![]);
        assert!(stub.snapshot().is_err());
        assert!(stub.snapshot().is_err());
    }

    #[test]
    fn repeating_clones_last_snapshot() {
        let mut stub = StubSystemMonitor::repeating(vec![make_snap(42)]);
        let a = stub.snapshot().unwrap();
        let b = stub.snapshot().unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn kill_matching_removes_the_process_and_guards_reuse() {
        let mut stub =
            StubSystemMonitor::repeating(vec![make_snap(1)]).with_live_process(4242, "order-sim");
        // Wrong name → no-op, still alive.
        assert!(!stub.kill_matching(4242, "something-else").unwrap());
        assert!(stub.process_matches(4242, "order-sim").unwrap());
        // Right name → killed, and now gone (Unresponsive → Stopped).
        assert!(stub.kill_matching(4242, "order-sim").unwrap());
        assert!(!stub.process_matches(4242, "order-sim").unwrap());
        // Second kill → already down.
        assert!(!stub.kill_matching(4242, "order-sim").unwrap());
    }

    #[test]
    fn stub_is_send() {
        fn assert_send<T: Send>() {}
        assert_send::<StubSystemMonitor>();
    }

    #[test]
    fn stub_works_for_wasm_target_compilation() {
        // Compile-time smoke: StubSystemMonitor has no cfg gates, so this
        // test exists primarily to document that wasm consumers can use it.
        let mut stub = StubSystemMonitor::repeating(vec![make_snap(0)]);
        assert!(stub.snapshot().is_ok());
    }
}
