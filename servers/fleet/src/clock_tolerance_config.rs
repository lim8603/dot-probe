//! How far a robot's clock may stand from the fleet's before it is reported,
//! and before the robot is given no new work.
//!
//! An administrator changes both from the console while the fleet runs and the
//! next tick judges by them. They are kept in the fleet's own database, which a
//! redundant pair replicates, so the fleet that takes over judges by the same
//! values. The defaults are the solution's tolerance for its hosts' clocks. See
//! ADR-088 D3.

use std::sync::atomic::{AtomicU64, Ordering};

use crate::readiness::ClockTolerance;

/// Smallest threshold accepted, ms. The fleet's measure takes in the time a
/// frame spent on its way, so a tighter one would read the wireless as a clock.
pub const MIN_MS: u64 = 100;

/// Largest threshold accepted, ms: an hour, the largest the solution accepts
/// for its hosts.
pub const MAX_MS: u64 = 3_600_000;

/// A pair of thresholds that is not accepted.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Refused {
    /// The warning threshold, in ms.
    #[error("warn_ms must be between {MIN_MS} and {MAX_MS}, got {0}")]
    Warn(u64),
    /// The error threshold, in ms.
    #[error("error_ms must be between {MIN_MS} and {MAX_MS}, got {0}")]
    Error(u64),
    /// The warning threshold past the error one, which would hold a robot back
    /// without ever having warned.
    #[error("warn_ms ({warn_ms}) must not be past error_ms ({error_ms})")]
    Order { warn_ms: u64, error_ms: u64 },
}

/// Checks both thresholds against the range and against each other.
///
/// # Errors
///
/// [`Refused`] for the first rule the pair breaks.
pub fn check(warn_ms: u64, error_ms: u64) -> Result<(), Refused> {
    if !(MIN_MS..=MAX_MS).contains(&warn_ms) {
        return Err(Refused::Warn(warn_ms));
    }
    if !(MIN_MS..=MAX_MS).contains(&error_ms) {
        return Err(Refused::Error(error_ms));
    }
    if warn_ms > error_ms {
        return Err(Refused::Order { warn_ms, error_ms });
    }
    Ok(())
}

/// The live values, shared by the REST surface that writes them and the tick
/// that reads them.
#[derive(Debug)]
pub struct ClockToleranceConfig {
    /// Both thresholds in one value, the warning one in the high half, so a
    /// reader never sees one of a pair beside the other of the pair before.
    pair: AtomicU64,
}

/// `warn_ms` and `error_ms` as one value; neither is past [`MAX_MS`], which
/// fits a half.
const fn pack(warn_ms: u64, error_ms: u64) -> u64 {
    (warn_ms << 32) | error_ms
}

impl Default for ClockToleranceConfig {
    fn default() -> Self {
        let tolerance = ClockTolerance::default();
        Self {
            pair: AtomicU64::new(pack(tolerance.warn_ms, tolerance.error_ms)),
        }
    }
}

impl ClockToleranceConfig {
    /// The thresholds a tick judges by.
    #[must_use]
    pub fn tolerance(&self) -> ClockTolerance {
        let pair = self.pair.load(Ordering::Relaxed);
        ClockTolerance {
            warn_ms: pair >> 32,
            error_ms: pair & u64::from(u32::MAX),
        }
    }

    /// Applies both thresholds; the next tick judges by them.
    ///
    /// # Errors
    ///
    /// [`Refused`] as [`check`]; nothing changes then.
    pub fn apply(&self, warn_ms: u64, error_ms: u64) -> Result<(), Refused> {
        check(warn_ms, error_ms)?;
        self.pair.store(pack(warn_ms, error_ms), Ordering::Relaxed);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_on_the_solutions_tolerance() {
        let tolerance = ClockToleranceConfig::default().tolerance();
        assert_eq!((tolerance.warn_ms, tolerance.error_ms), (1_000, 5_000));
    }

    #[test]
    fn a_reader_sees_only_pairs_that_were_set() {
        use std::sync::atomic::AtomicBool;

        const PAIRS: [(u64, u64); 2] = [(100, 500), (1_000, 5_000)];
        let config = ClockToleranceConfig::default();
        config.apply(PAIRS[0].0, PAIRS[0].1).expect("in range");
        let done = AtomicBool::new(false);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                for (warn, error) in PAIRS.iter().cycle() {
                    if done.load(Ordering::Relaxed) {
                        break;
                    }
                    config.apply(*warn, *error).expect("in range");
                }
            });
            let mixed = (0..2_000_000)
                .map(|_| config.tolerance())
                .find(|seen| !PAIRS.contains(&(seen.warn_ms, seen.error_ms)));
            done.store(true, Ordering::Relaxed);
            assert!(mixed.is_none(), "{mixed:?}");
        });
    }

    #[test]
    fn applies_a_pair_in_range_and_refuses_one_outside_or_out_of_order() {
        let config = ClockToleranceConfig::default();
        config
            .apply(100, 100)
            .expect("the minimum is accepted, and the two may be equal");
        config.apply(2_000, 3_600_000).expect("an hour is accepted");

        for (warn, error, refused) in [
            (99, 5_000, Refused::Warn(99)),
            (1_000, 3_600_001, Refused::Error(3_600_001)),
            (
                5_001,
                5_000,
                Refused::Order {
                    warn_ms: 5_001,
                    error_ms: 5_000,
                },
            ),
        ] {
            assert_eq!(config.apply(warn, error), Err(refused));
        }
        let kept = config.tolerance();
        assert_eq!(
            (kept.warn_ms, kept.error_ms),
            (2_000, 3_600_000),
            "a refused pair changes neither"
        );
    }
}
