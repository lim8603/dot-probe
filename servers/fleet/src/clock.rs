//! The clocks the tick driver, its sessions and the core read.
//!
//! Every monotonic reading goes through tokio's clock, so a test that runs
//! [`FleetRuntime`](crate::FleetRuntime) on a paused tokio clock moves the
//! silence judgement, the answer deadlines and the handover wait along with the
//! timers. A build without tokio's `test-util` reads the system clocks.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The monotonic clock now.
pub(crate) fn now() -> Instant {
    tokio::time::Instant::now().into_std()
}

/// Time passed since `at`; zero for an instant still to come.
pub(crate) fn since(at: Instant) -> Duration {
    now().saturating_duration_since(at)
}

/// The wall clock, Unix ms. Before 1970 reads as 0.
pub(crate) fn wall_ms() -> i64 {
    wall()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

#[cfg(not(test))]
fn wall() -> SystemTime {
    SystemTime::now()
}

/// The system's wall clock at the first reading, moved on by [`now`].
///
/// One anchor for the whole test process: adding the distance to a fresh
/// reading each time would shake by the time between the two readings. A paused
/// clock may stand before the anchor, so the distance is signed.
#[cfg(test)]
fn wall() -> SystemTime {
    static ANCHOR: std::sync::OnceLock<(Instant, SystemTime)> = std::sync::OnceLock::new();
    let (at, wall) = *ANCHOR.get_or_init(|| (Instant::now(), SystemTime::now()));
    let now = now();
    now.checked_duration_since(at)
        .map_or_else(|| wall - at.duration_since(now), |ahead| wall + ahead)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn both_clocks_go_with_the_paused_one() {
        let (mono, wall) = (now(), wall_ms());
        std::thread::sleep(Duration::from_millis(5));
        assert_eq!(now(), mono, "a paused clock stands");
        assert_eq!(wall_ms(), wall, "and the wall clock with it");

        tokio::time::advance(Duration::from_secs(90)).await;
        assert_eq!(since(mono), Duration::from_secs(90));
        assert_eq!(wall_ms() - wall, 90_000);
    }
}
