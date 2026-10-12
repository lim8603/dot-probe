//! How long the host has been up since it booted, leaving out the time it was
//! suspended: the clock the robot's "PC on" lifetime counter runs on.
//!
//! Each system has its own clock for it: `CLOCK_MONOTONIC` on Linux,
//! `QueryUnbiasedInterruptTime` on Windows and `CLOCK_UPTIME_RAW` on macOS. Linux's
//! `/proc/uptime` is not used, since it counts suspend. None of them follows the wall
//! clock, so setting the time does not move it. See ADR-091.

use std::time::Duration;

/// The time since the host booted, suspend not counted; `None` where it cannot be read.
#[must_use]
pub fn since_boot() -> Option<Duration> {
    sys::since_boot()
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[allow(
    unsafe_code,
    reason = "libc clock_gettime has no safe std equivalent that reads the boot-based clock"
)]
mod sys {
    use std::time::Duration;

    #[cfg(target_os = "linux")]
    const CLOCK: libc::clockid_t = libc::CLOCK_MONOTONIC;
    #[cfg(target_os = "macos")]
    const CLOCK: libc::clockid_t = libc::CLOCK_UPTIME_RAW;

    pub(super) fn since_boot() -> Option<Duration> {
        // SAFETY: `timespec` is plain data, valid when zeroed.
        let mut ts: libc::timespec = unsafe { std::mem::zeroed() };
        // SAFETY: `ts` is a valid, writable `timespec` for the call to fill.
        if unsafe { libc::clock_gettime(CLOCK, &raw mut ts) } != 0 {
            return None;
        }
        Some(Duration::new(
            u64::try_from(ts.tv_sec).ok()?,
            u32::try_from(ts.tv_nsec).ok()?,
        ))
    }
}

#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "the Win32 call that reads the unbiased interrupt time has no safe std equivalent"
)]
mod sys {
    use std::time::Duration;

    pub(super) fn since_boot() -> Option<Duration> {
        let mut ticks: u64 = 0;
        // SAFETY: `ticks` is a valid, writable `u64` for the call to fill.
        let read = unsafe {
            windows::Win32::System::WindowsProgramming::QueryUnbiasedInterruptTime(&raw mut ticks)
        };
        // In 100 ns ticks.
        read.as_bool()
            .then(|| Duration::from_nanos(ticks.saturating_mul(100)))
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
mod sys {
    pub(super) fn since_boot() -> Option<std::time::Duration> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_host_clock_runs_with_the_process_clock() {
        let host = since_boot().expect("this host has the clock");
        let process = std::time::Instant::now();
        std::thread::sleep(Duration::from_millis(200));
        let gained = since_boot()
            .expect("this host has the clock")
            .saturating_sub(host);
        let elapsed = process.elapsed();
        assert!(host > Duration::ZERO);
        assert!(
            gained + Duration::from_millis(50) >= elapsed
                && gained <= elapsed + Duration::from_millis(50),
            "host clock gained {gained:?} while the process clock gained {elapsed:?}"
        );
    }
}
