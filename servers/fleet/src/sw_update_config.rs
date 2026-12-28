//! How long a robot held for a software update may wait for an outcome before
//! the fleet raises an alarm.
//!
//! The robot stays held either way: the limit only makes a silence visible. An
//! administrator changes it from the console while the fleet runs and the next
//! tick judges by it. It is kept in the fleet's own database, which a redundant
//! pair replicates, so the fleet that takes over judges by the same value.

use std::sync::atomic::{AtomicU64, Ordering};

/// The limit, in minutes, unless an administrator has set another.
pub const DEFAULT_TIMEOUT_MINS: u64 = 20;

/// Shortest limit accepted: an install moving a large package takes minutes, and
/// a shorter limit would raise the alarm on updates that are fine.
pub const MIN_TIMEOUT_MINS: u64 = 5;

/// Longest limit accepted. Past this a stuck update keeps a robot out of work
/// for longer than any site would wait to hear about it.
pub const MAX_TIMEOUT_MINS: u64 = 240;

/// A limit, in minutes, outside the accepted range.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("timeout_mins must be between {MIN_TIMEOUT_MINS} and {MAX_TIMEOUT_MINS}, got {0}")]
pub struct OutOfRange(pub u64);

/// Checks a limit in whole minutes against the accepted range.
///
/// # Errors
///
/// [`OutOfRange`] outside [`MIN_TIMEOUT_MINS`]..=[`MAX_TIMEOUT_MINS`].
pub fn check_mins(mins: u64) -> Result<(), OutOfRange> {
    if (MIN_TIMEOUT_MINS..=MAX_TIMEOUT_MINS).contains(&mins) {
        Ok(())
    } else {
        Err(OutOfRange(mins))
    }
}

/// The live limit, shared by the REST surface that writes it and the tick that
/// reads it.
#[derive(Debug)]
pub struct SwUpdateConfig {
    timeout_mins: AtomicU64,
}

impl Default for SwUpdateConfig {
    fn default() -> Self {
        Self {
            timeout_mins: AtomicU64::new(DEFAULT_TIMEOUT_MINS),
        }
    }
}

impl SwUpdateConfig {
    /// The current limit in whole minutes, as the console speaks it.
    #[must_use]
    pub fn timeout_mins(&self) -> u64 {
        self.timeout_mins.load(Ordering::Relaxed)
    }

    /// The current limit in milliseconds, as the tick judges it.
    #[must_use]
    pub fn timeout_ms(&self) -> u64 {
        self.timeout_mins().saturating_mul(60_000)
    }

    /// Applies a limit in whole minutes; the next tick judges by it.
    ///
    /// # Errors
    ///
    /// [`OutOfRange`] as [`check_mins`]; nothing changes then.
    pub fn apply_mins(&self, mins: u64) -> Result<(), OutOfRange> {
        check_mins(mins)?;
        self.timeout_mins.store(mins, Ordering::Relaxed);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_to_twenty_minutes() {
        let config = SwUpdateConfig::default();
        assert_eq!(config.timeout_mins(), 20);
        assert_eq!(config.timeout_ms(), 20 * 60 * 1000);
    }

    #[test]
    fn applies_a_value_in_range_and_refuses_one_outside() {
        let config = SwUpdateConfig::default();
        config.apply_mins(5).expect("the minimum is accepted");
        assert_eq!(config.timeout_mins(), 5);

        for refused in [0, 4, 241] {
            assert_eq!(config.apply_mins(refused), Err(OutOfRange(refused)));
        }
        assert_eq!(config.timeout_mins(), 5, "a refused value changes nothing");
    }
}
