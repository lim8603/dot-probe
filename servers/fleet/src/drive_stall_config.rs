//! How long a robot holding a move may stand without progress before the fleet
//! raises an alarm, and how long it may stay blocked before the alarm rises to
//! `Danger`.
//!
//! The alarm only makes a stop visible: nothing else changes for the robot, and
//! its grade says how soon a person should see to it. An administrator changes
//! the limits from the console while the fleet runs and the next tick judges by
//! them. They are kept in the fleet's own database, which a redundant pair
//! replicates, so the fleet that takes over judges by the same values. See
//! ADR-085 and ADR-079.

use std::sync::atomic::{AtomicU64, Ordering};

/// The limit, in seconds, unless an administrator has set another.
pub const DEFAULT_TIMEOUT_S: u64 = 30;

/// Shortest limit accepted: past a robot's start warning and the short waits of
/// ordinary traffic, so the alarm does not stand on stops that end by themselves.
pub const MIN_TIMEOUT_S: u64 = 10;

/// Longest limit accepted. Past this, work backs up behind a stopped robot
/// before anyone hears of it.
pub const MAX_TIMEOUT_S: u64 = 600;

/// How long, in seconds, a robot stays blocked before its alarm rises to
/// `Danger`, unless an administrator has set another.
pub const DEFAULT_DANGER_AFTER_S: u64 = 180;

/// Shortest danger limit accepted, in seconds: an obstacle being cleared is
/// given this long at least.
pub const MIN_DANGER_AFTER_S: u64 = 60;

/// Longest danger limit accepted, in seconds.
pub const MAX_DANGER_AFTER_S: u64 = 3600;

/// Limits, in seconds, that are not accepted.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Refused {
    #[error("timeout_s must be between {MIN_TIMEOUT_S} and {MAX_TIMEOUT_S}, got {0}")]
    Timeout(u64),
    #[error(
        "danger_after_s must be between {MIN_DANGER_AFTER_S} and {MAX_DANGER_AFTER_S}, got {0}"
    )]
    DangerAfter(u64),
    #[error("danger_after_s ({danger_after_s}) must be longer than timeout_s ({timeout_s})")]
    DangerNotLonger { timeout_s: u64, danger_after_s: u64 },
}

/// Checks both limits, in whole seconds, against their ranges and each other.
///
/// # Errors
///
/// [`Refused`] for a limit outside its range, or a danger limit no longer than
/// the alarm's.
pub fn check_s(timeout_s: u64, danger_after_s: u64) -> Result<(), Refused> {
    if !(MIN_TIMEOUT_S..=MAX_TIMEOUT_S).contains(&timeout_s) {
        Err(Refused::Timeout(timeout_s))
    } else if !(MIN_DANGER_AFTER_S..=MAX_DANGER_AFTER_S).contains(&danger_after_s) {
        Err(Refused::DangerAfter(danger_after_s))
    } else if danger_after_s <= timeout_s {
        Err(Refused::DangerNotLonger {
            timeout_s,
            danger_after_s,
        })
    } else {
        Ok(())
    }
}

/// The live limits, shared by the REST surface that writes them and the tick
/// that reads them.
#[derive(Debug)]
pub struct DriveStallConfig {
    timeout_s: AtomicU64,
    danger_after_s: AtomicU64,
}

impl Default for DriveStallConfig {
    fn default() -> Self {
        Self {
            timeout_s: AtomicU64::new(DEFAULT_TIMEOUT_S),
            danger_after_s: AtomicU64::new(DEFAULT_DANGER_AFTER_S),
        }
    }
}

impl DriveStallConfig {
    /// The current limit in whole seconds, as the console speaks it.
    #[must_use]
    pub fn timeout_s(&self) -> u64 {
        self.timeout_s.load(Ordering::Relaxed)
    }

    /// The current limit in milliseconds, as the tick judges it.
    #[must_use]
    pub fn timeout_ms(&self) -> u64 {
        self.timeout_s().saturating_mul(1_000)
    }

    /// The current danger limit in whole seconds.
    #[must_use]
    pub fn danger_after_s(&self) -> u64 {
        self.danger_after_s.load(Ordering::Relaxed)
    }

    /// The current danger limit in milliseconds.
    #[must_use]
    pub fn danger_after_ms(&self) -> u64 {
        self.danger_after_s().saturating_mul(1_000)
    }

    /// The danger limit as the robots are handed it, ms; `None` at the default, which is
    /// what a robot goes by when it is handed none.
    #[must_use]
    pub fn blocked_danger_ms_for_robots(&self) -> Option<u32> {
        let set = self.danger_after_s();
        (set != DEFAULT_DANGER_AFTER_S)
            .then(|| u32::try_from(set.saturating_mul(1_000)).unwrap_or(u32::MAX))
    }

    /// Applies both limits in whole seconds; the next tick judges by them.
    ///
    /// # Errors
    ///
    /// [`Refused`] as [`check_s`]; nothing changes then.
    pub fn apply_s(&self, timeout_s: u64, danger_after_s: u64) -> Result<(), Refused> {
        check_s(timeout_s, danger_after_s)?;
        self.timeout_s.store(timeout_s, Ordering::Relaxed);
        self.danger_after_s.store(danger_after_s, Ordering::Relaxed);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_to_thirty_seconds_and_three_minutes() {
        let config = DriveStallConfig::default();
        assert_eq!(config.timeout_s(), 30);
        assert_eq!(config.timeout_ms(), 30_000);
        assert_eq!(config.danger_after_s(), 180);
        assert_eq!(config.danger_after_ms(), 180_000);
    }

    /// A robot handed none goes by its own time, which must be the default here.
    #[test]
    fn a_robot_handed_no_time_goes_by_the_default() {
        assert_eq!(
            u64::from(probe_robot::blocked::DEFAULT_BLOCKED_DANGER_MS),
            DEFAULT_DANGER_AFTER_S * 1_000
        );
        assert_eq!(
            DriveStallConfig::default().blocked_danger_ms_for_robots(),
            None
        );
    }

    #[test]
    fn applies_values_in_range_and_refuses_the_rest() {
        let config = DriveStallConfig::default();
        config.apply_s(10, 60).expect("the minimums are accepted");
        assert_eq!((config.timeout_s(), config.danger_after_s()), (10, 60));
        config
            .apply_s(600, 3600)
            .expect("the maximums are accepted");

        for (timeout_s, danger_after_s) in [
            (0, 180),
            (9, 180),
            (601, 900),
            (30, 59),
            (30, 3601),
            (90, 90),
            (600, 180),
        ] {
            assert!(
                config.apply_s(timeout_s, danger_after_s).is_err(),
                "{timeout_s} {danger_after_s}"
            );
        }
        assert_eq!(
            (config.timeout_s(), config.danger_after_s()),
            (600, 3600),
            "a refused value changes nothing"
        );
    }
}
