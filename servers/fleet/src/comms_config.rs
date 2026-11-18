//! How long a robot may stay silent before the fleet takes it as offline, and
//! how long one may stay silent holding work before its alarm turns Danger.
//!
//! An administrator changes them from the console while the fleet runs, and the
//! robot Actors and the tick loop read them on their next pass, so a change
//! applies without a restart.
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

/// Silence, holding work, after which a robot's comms alarm turns Danger, unless
/// an administrator has set another. Its work and the ground it holds stay with
/// it however long it is lost, since it may still be driving or carrying; past
/// this a person has to decide what becomes of them.
pub const DEFAULT_DANGER_AFTER: Duration = Duration::from_mins(5);

/// Shortest danger threshold accepted, in minutes: under a minute a robot
/// roaming between access points would call a person for nothing.
pub const MIN_DANGER_AFTER_MINS: u64 = 1;

/// Longest danger threshold accepted, in minutes.
pub const MAX_DANGER_AFTER_MINS: u64 = 60;

/// A danger threshold, in minutes, outside the accepted range.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "danger_after_mins must be between {min} and {max}, got {got}",
    min = MIN_DANGER_AFTER_MINS,
    max = MAX_DANGER_AFTER_MINS,
    got = .0
)]
pub struct DangerOutOfRange(pub u64);

/// Checks a danger threshold in whole minutes against the accepted range.
///
/// # Errors
///
/// [`DangerOutOfRange`] outside
/// [`MIN_DANGER_AFTER_MINS`]..=[`MAX_DANGER_AFTER_MINS`].
pub fn check_danger_mins(mins: u64) -> Result<(), DangerOutOfRange> {
    if (MIN_DANGER_AFTER_MINS..=MAX_DANGER_AFTER_MINS).contains(&mins) {
        Ok(())
    } else {
        Err(DangerOutOfRange(mins))
    }
}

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

/// The live thresholds, shared by the REST surface that writes them and the
/// robot Actors and tick loop that read them.
#[derive(Debug)]
pub struct CommsConfig {
    offline_after_ms: AtomicU64,
    danger_after_ms: AtomicU64,
}

impl Default for CommsConfig {
    fn default() -> Self {
        Self {
            offline_after_ms: AtomicU64::new(duration_ms(DEFAULT_OFFLINE_AFTER)),
            danger_after_ms: AtomicU64::new(duration_ms(DEFAULT_DANGER_AFTER)),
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

    /// The current danger threshold.
    #[must_use]
    pub fn danger_after(&self) -> Duration {
        Duration::from_millis(self.danger_after_ms.load(Ordering::Relaxed))
    }

    /// The current danger threshold in whole minutes, as the console speaks it.
    #[must_use]
    pub fn danger_after_mins(&self) -> u64 {
        self.danger_after().as_secs() / 60
    }

    /// Applies a danger threshold in whole minutes at once; the next tick
    /// judges by it.
    ///
    /// # Errors
    ///
    /// [`DangerOutOfRange`] as [`check_danger_mins`]; nothing changes then.
    pub fn apply_danger_mins(&self, mins: u64) -> Result<(), DangerOutOfRange> {
        check_danger_mins(mins)?;
        self.danger_after_ms
            .store(mins.saturating_mul(60_000), Ordering::Relaxed);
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

    #[test]
    fn the_danger_threshold_defaults_to_five_minutes_and_keeps_to_its_range() {
        let config = CommsConfig::default();
        assert_eq!(config.danger_after_mins(), 5);
        config
            .apply_danger_mins(1)
            .expect("the minimum is accepted");
        assert_eq!(config.danger_after(), Duration::from_mins(1));
        for refused in [0, 61] {
            assert_eq!(
                config.apply_danger_mins(refused),
                Err(DangerOutOfRange(refused))
            );
        }
        assert_eq!(config.danger_after_mins(), 1);
    }
}
