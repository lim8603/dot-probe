//! How long a robot may stay silent before the fleet takes it as offline.
//!
//! An administrator changes it from the console while the fleet runs, and every
//! robot Actor reads it on its next poll, so a change applies without a restart.
//! It is a property of the site's network rather than of a solution version,
//! which is why it lives with the fleet and not in the solution's site policy.
//!
//! The value is persisted in the fleet's own database, which a redundant pair
//! replicates, so the fleet that takes over judges by the same value.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// Silence a robot is allowed before it reads as offline, unless an
/// administrator has set another.
pub const DEFAULT_OFFLINE_AFTER: Duration = Duration::from_secs(10);

/// Shortest threshold accepted: three conduit heartbeats, so one late beat on a
/// roaming robot never takes it offline.
pub const MIN_OFFLINE_AFTER: Duration = Duration::from_secs(3);

/// Longest threshold accepted. Past this a lost robot keeps being assigned work
/// for longer than any operator would wait to hear about it.
pub const MAX_OFFLINE_AFTER: Duration = Duration::from_mins(5);

/// A threshold, in seconds, outside the accepted range.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "offline_after_secs must be between {min} and {max}, got {got}",
    min = MIN_OFFLINE_AFTER.as_secs(),
    max = MAX_OFFLINE_AFTER.as_secs(),
    got = .0
)]
pub struct OutOfRange(pub u64);

/// Checks a threshold in whole seconds against the accepted range.
///
/// # Errors
///
/// [`OutOfRange`] outside [`MIN_OFFLINE_AFTER`]..=[`MAX_OFFLINE_AFTER`].
pub fn check_secs(secs: u64) -> Result<(), OutOfRange> {
    if (MIN_OFFLINE_AFTER.as_secs()..=MAX_OFFLINE_AFTER.as_secs()).contains(&secs) {
        Ok(())
    } else {
        Err(OutOfRange(secs))
    }
}

/// The live threshold, shared by the REST surface that writes it and the robot
/// Actors that read it every poll.
#[derive(Debug)]
pub struct CommsConfig {
    offline_after_ms: AtomicU64,
}

impl Default for CommsConfig {
    fn default() -> Self {
        Self {
            offline_after_ms: AtomicU64::new(duration_ms(DEFAULT_OFFLINE_AFTER)),
        }
    }
}

impl CommsConfig {
    /// The current threshold.
    #[must_use]
    pub fn offline_after(&self) -> Duration {
        Duration::from_millis(self.offline_after_ms.load(Ordering::Relaxed))
    }

    /// The current threshold in whole seconds, as the console speaks it.
    #[must_use]
    pub fn offline_after_secs(&self) -> u64 {
        self.offline_after().as_secs()
    }

    /// Applies a threshold in whole seconds at once; Actors use it from their
    /// next poll.
    ///
    /// # Errors
    ///
    /// [`OutOfRange`] as [`check_secs`]; nothing changes then.
    pub fn apply_secs(&self, secs: u64) -> Result<(), OutOfRange> {
        check_secs(secs)?;
        self.offline_after_ms
            .store(secs.saturating_mul(1000), Ordering::Relaxed);
        Ok(())
    }

    /// Sets the threshold without the range check, for tests that need a robot
    /// to go offline faster than any site would allow.
    #[doc(hidden)]
    pub fn set_unchecked(&self, offline_after: Duration) {
        self.offline_after_ms
            .store(duration_ms(offline_after), Ordering::Relaxed);
    }
}

fn duration_ms(d: Duration) -> u64 {
    u64::try_from(d.as_millis()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_to_ten_seconds() {
        let config = CommsConfig::default();
        assert_eq!(config.offline_after(), Duration::from_secs(10));
        assert_eq!(config.offline_after_secs(), 10);
    }

    #[test]
    fn applies_a_value_in_range_and_refuses_one_outside() {
        let config = CommsConfig::default();
        config.apply_secs(3).expect("the minimum is accepted");
        assert_eq!(config.offline_after(), Duration::from_secs(3));

        for refused in [0, 2, 301] {
            assert_eq!(config.apply_secs(refused), Err(OutOfRange(refused)));
        }
        assert_eq!(
            config.offline_after(),
            Duration::from_secs(3),
            "a refused value leaves the threshold as it was"
        );
    }
}
