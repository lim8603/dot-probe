//! How long a robot holding a move may stand without progress before the fleet
//! raises an alarm.
//!
//! The alarm only makes a stop visible: nothing else changes for the robot. An
//! administrator changes the limit from the console while the fleet runs and the
//! next tick judges by it. It is kept in the fleet's own database, which a
//! redundant pair replicates, so the fleet that takes over judges by the same
//! value. See ADR-085.

use std::sync::atomic::{AtomicU64, Ordering};

/// The limit, in seconds, unless an administrator has set another.
pub const DEFAULT_TIMEOUT_S: u64 = 30;

/// Shortest limit accepted: past a robot's start warning and the short waits of
/// ordinary traffic, so the alarm does not stand on stops that end by themselves.
pub const MIN_TIMEOUT_S: u64 = 10;

/// Longest limit accepted. Past this, work backs up behind a stopped robot
/// before anyone hears of it.
pub const MAX_TIMEOUT_S: u64 = 600;

/// A limit, in seconds, outside the accepted range.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("timeout_s must be between {MIN_TIMEOUT_S} and {MAX_TIMEOUT_S}, got {0}")]
pub struct OutOfRange(pub u64);

/// Checks a limit in whole seconds against the accepted range.
///
/// # Errors
///
/// [`OutOfRange`] outside [`MIN_TIMEOUT_S`]..=[`MAX_TIMEOUT_S`].
pub fn check_s(seconds: u64) -> Result<(), OutOfRange> {
    if (MIN_TIMEOUT_S..=MAX_TIMEOUT_S).contains(&seconds) {
        Ok(())
    } else {
        Err(OutOfRange(seconds))
    }
}

/// The live limit, shared by the REST surface that writes it and the tick that
/// reads it.
#[derive(Debug)]
pub struct DriveStallConfig {
    timeout_s: AtomicU64,
}

impl Default for DriveStallConfig {
    fn default() -> Self {
        Self {
            timeout_s: AtomicU64::new(DEFAULT_TIMEOUT_S),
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

    /// Applies a limit in whole seconds; the next tick judges by it.
    ///
    /// # Errors
    ///
    /// [`OutOfRange`] as [`check_s`]; nothing changes then.
    pub fn apply_s(&self, seconds: u64) -> Result<(), OutOfRange> {
        check_s(seconds)?;
        self.timeout_s.store(seconds, Ordering::Relaxed);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_to_thirty_seconds() {
        let config = DriveStallConfig::default();
        assert_eq!(config.timeout_s(), 30);
        assert_eq!(config.timeout_ms(), 30_000);
    }

    #[test]
    fn applies_a_value_in_range_and_refuses_one_outside() {
        let config = DriveStallConfig::default();
        config.apply_s(10).expect("the minimum is accepted");
        assert_eq!(config.timeout_s(), 10);
        config.apply_s(600).expect("the maximum is accepted");

        for refused in [0, 9, 601] {
            assert_eq!(config.apply_s(refused), Err(OutOfRange(refused)));
        }
        assert_eq!(config.timeout_s(), 600, "a refused value changes nothing");
    }
}
