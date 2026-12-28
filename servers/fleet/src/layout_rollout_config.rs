//! How the robots fetch a reserved world's layout: how many at once, and how
//! long the swap waits for them.
//!
//! An administrator changes both from the console while the fleet runs and the
//! next tick decides by them. They are kept in the fleet's own database, which
//! a redundant pair replicates, so the fleet that takes over decides by the
//! same values. See ADR-087 D4.
//!
//! The defaults are sized for a few hundred robots on a site of a couple of
//! thousand nodes: a layout of that size is a few hundred kilobytes, and a
//! robot takes a few seconds from being told to reporting it holds it, so
//! eight at a time all hold it well inside two minutes. Fewer at a time or a
//! shorter wait would let the swap go ahead with many robots still to fetch,
//! and those then all fetch at once after it.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// Seconds the swap waits for the robots, unless an administrator has set
/// another.
pub const DEFAULT_TAKE_LIMIT_S: u64 = 120;

/// Shortest wait accepted: a large layout over a busy wireless link takes
/// seconds per robot, and a shorter wait would raise the alarm on robots that
/// are fetching.
pub const MIN_TAKE_LIMIT_S: u64 = 30;

/// Longest wait accepted. Past this a new solution waits on its robots longer
/// than a site waits on a line changeover.
pub const MAX_TAKE_LIMIT_S: u64 = 900;

/// Robots that fetch at once, unless an administrator has set another.
pub const DEFAULT_FETCHES_AT_ONCE: u64 = 8;

/// Fewest robots fetching at once: one, the slowest rollout and the lightest
/// on the wireless link.
pub const MIN_FETCHES_AT_ONCE: u64 = 1;

/// Most robots fetching at once. Past this the limit no longer keeps fetches
/// from crowding out control messages.
pub const MAX_FETCHES_AT_ONCE: u64 = 32;

/// A value outside its accepted range.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum OutOfRange {
    /// The wait, in seconds.
    #[error("take_limit_s must be between {MIN_TAKE_LIMIT_S} and {MAX_TAKE_LIMIT_S}, got {0}")]
    TakeLimit(u64),
    /// The number fetching at once.
    #[error(
        "fetches_at_once must be between {MIN_FETCHES_AT_ONCE} and {MAX_FETCHES_AT_ONCE}, got {0}"
    )]
    FetchesAtOnce(u64),
}

/// Checks both values against their accepted ranges.
///
/// # Errors
///
/// [`OutOfRange`] for the first value outside its range.
pub fn check(take_limit_s: u64, fetches_at_once: u64) -> Result<(), OutOfRange> {
    if !(MIN_TAKE_LIMIT_S..=MAX_TAKE_LIMIT_S).contains(&take_limit_s) {
        return Err(OutOfRange::TakeLimit(take_limit_s));
    }
    if !(MIN_FETCHES_AT_ONCE..=MAX_FETCHES_AT_ONCE).contains(&fetches_at_once) {
        return Err(OutOfRange::FetchesAtOnce(fetches_at_once));
    }
    Ok(())
}

/// The live values, shared by the REST surface that writes them and the tick
/// that reads them.
#[derive(Debug)]
pub struct LayoutRolloutConfig {
    take_limit_s: AtomicU64,
    fetches_at_once: AtomicU64,
}

impl Default for LayoutRolloutConfig {
    fn default() -> Self {
        Self {
            take_limit_s: AtomicU64::new(DEFAULT_TAKE_LIMIT_S),
            fetches_at_once: AtomicU64::new(DEFAULT_FETCHES_AT_ONCE),
        }
    }
}

impl LayoutRolloutConfig {
    /// How long the swap waits for the robots, in whole seconds, as the
    /// console speaks it. Also how long a robot may go without the layout it is
    /// told before it is shown.
    #[must_use]
    pub fn take_limit_s(&self) -> u64 {
        self.take_limit_s.load(Ordering::Relaxed)
    }

    /// [`Self::take_limit_s`] as the rollout judges it.
    #[must_use]
    pub fn take_limit(&self) -> Duration {
        Duration::from_secs(self.take_limit_s())
    }

    /// How many robots fetch at once.
    #[must_use]
    pub fn fetches_at_once(&self) -> u64 {
        self.fetches_at_once.load(Ordering::Relaxed)
    }

    /// Applies both values; the next tick decides by them.
    ///
    /// # Errors
    ///
    /// [`OutOfRange`] as [`check`]; nothing changes then.
    pub fn apply(&self, take_limit_s: u64, fetches_at_once: u64) -> Result<(), OutOfRange> {
        check(take_limit_s, fetches_at_once)?;
        self.take_limit_s.store(take_limit_s, Ordering::Relaxed);
        self.fetches_at_once
            .store(fetches_at_once, Ordering::Relaxed);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_to_eight_at_once_for_two_minutes() {
        let config = LayoutRolloutConfig::default();
        assert_eq!(config.take_limit_s(), 120);
        assert_eq!(config.take_limit(), Duration::from_mins(2));
        assert_eq!(config.fetches_at_once(), 8);
    }

    #[test]
    fn applies_values_in_range_and_refuses_either_outside() {
        let config = LayoutRolloutConfig::default();
        config.apply(30, 1).expect("the minimums are accepted");
        assert_eq!((config.take_limit_s(), config.fetches_at_once()), (30, 1));

        for (limit, at_once, refused) in [
            (29, 4, OutOfRange::TakeLimit(29)),
            (901, 4, OutOfRange::TakeLimit(901)),
            (60, 0, OutOfRange::FetchesAtOnce(0)),
            (60, 33, OutOfRange::FetchesAtOnce(33)),
        ] {
            assert_eq!(config.apply(limit, at_once), Err(refused));
        }
        assert_eq!(
            (config.take_limit_s(), config.fetches_at_once()),
            (30, 1),
            "a refused pair changes neither"
        );
    }
}
