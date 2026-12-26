//! How many live orders the fleet holds before it refuses new ones.
//!
//! The host may set what a run starts with (`FLEET_MAX_LIVE_ORDERS`), and what an
//! administrator saves from the console replaces it, at later starts too: a
//! number, or that the guard follows the robots. It is kept in the fleet's own
//! database, which a redundant pair replicates. Only a new order meets the guard:
//! one the fleet holds is never let go for a lower number. See ADR-043.

use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};

use crate::fleet_core::default_max_live_orders;

/// Fewest live orders accepted. Lower would refuse the ordinary load of even a
/// few robots.
pub const MIN_LIVE_ORDERS: u64 = 10;

/// Most live orders accepted. Past this the guard no longer tells the upstream
/// of a queue that only grows.
pub const MAX_LIVE_ORDERS: u64 = 5_000;

/// A guard outside the accepted range.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("max_live_orders must be between {MIN_LIVE_ORDERS} and {MAX_LIVE_ORDERS}, got {0}")]
pub struct OutOfRange(pub u64);

/// What an administrator chose, as stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredIntake {
    /// Live orders before a new one is refused; `None` follows the robots, which
    /// is a choice of its own and stands over the host's number too.
    pub max_live_orders: Option<u64>,
}

/// Checks a guard against the accepted range; one that follows the robots is
/// always accepted.
///
/// # Errors
///
/// [`OutOfRange`] outside [`MIN_LIVE_ORDERS`]..=[`MAX_LIVE_ORDERS`].
pub fn check(chosen: StoredIntake) -> Result<(), OutOfRange> {
    match chosen.max_live_orders {
        Some(orders) if !(MIN_LIVE_ORDERS..=MAX_LIVE_ORDERS).contains(&orders) => {
            Err(OutOfRange(orders))
        }
        _ => Ok(()),
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct Values {
    host: Option<u64>,
    saved: Option<StoredIntake>,
    robots: usize,
}

/// The live guard, shared by the REST surface that writes it and the tick that
/// reads it.
#[derive(Debug, Default)]
pub struct IntakeConfig {
    values: Mutex<Values>,
}

impl IntakeConfig {
    fn values(&self) -> MutexGuard<'_, Values> {
        self.values.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The number the host gave its run, without the range check. A saved choice
    /// stands over it.
    pub fn set_host(&self, orders: u64) {
        self.values().host = Some(orders);
    }

    /// How many robots are registered, which a guard with no number follows.
    pub fn note_robots(&self, robots: usize) {
        self.values().robots = robots;
    }

    /// The number set, by the console or else the host; `None` = it follows the
    /// robots.
    #[must_use]
    pub fn chosen(&self) -> Option<u64> {
        let values = self.values();
        values
            .saved
            .map_or(values.host, |saved| saved.max_live_orders)
    }

    /// Whether an administrator chose the guard, over the host's.
    #[must_use]
    pub fn is_saved(&self) -> bool {
        self.values().saved.is_some()
    }

    /// The guard when it follows the robots registered now.
    #[must_use]
    pub fn by_robots(&self) -> usize {
        default_max_live_orders(self.values().robots)
    }

    /// The guard in force.
    #[must_use]
    pub fn limit(&self) -> usize {
        self.chosen().map_or_else(
            || self.by_robots(),
            |orders| usize::try_from(orders).unwrap_or(usize::MAX),
        )
    }

    /// Applies what an administrator chose; the next tick takes orders by it.
    ///
    /// # Errors
    ///
    /// [`OutOfRange`] as [`check`]; nothing changes then.
    pub fn apply(&self, chosen: StoredIntake) -> Result<(), OutOfRange> {
        check(chosen)?;
        self.values().saved = Some(chosen);
        Ok(())
    }

    /// Applies what the fleet database holds over what the run started with.
    /// With none saved, or one out of range, that stands.
    pub fn apply_saved(&self, saved: Option<StoredIntake>) {
        if let Some(Err(e)) = saved.map(|chosen| self.apply(chosen)) {
            tracing::warn!("fleet settings: saved order guard refused ({e})");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn orders(max_live_orders: Option<u64>) -> StoredIntake {
        StoredIntake { max_live_orders }
    }

    #[test]
    fn a_saved_choice_stands_over_the_hosts_number_and_may_be_to_follow_the_robots() {
        let config = IntakeConfig::default();
        config.note_robots(150);
        assert_eq!((config.chosen(), config.limit()), (None, 300));
        config.set_host(50);
        assert_eq!((config.chosen(), config.limit()), (Some(50), 50));
        config.apply(orders(Some(400))).expect("in range");
        config.set_host(60);
        assert_eq!(config.limit(), 400);
        config.apply(orders(None)).expect("accepted");
        assert_eq!((config.chosen(), config.limit()), (None, 300));
        config.note_robots(1);
        assert_eq!(config.limit(), 200, "never below the default");
    }

    #[test]
    fn a_number_outside_the_range_changes_nothing() {
        let config = IntakeConfig::default();
        for refused in [0, 9, 5_001] {
            assert_eq!(
                config.apply(orders(Some(refused))),
                Err(OutOfRange(refused))
            );
        }
        config.apply_saved(Some(orders(Some(0))));
        assert_eq!(config.chosen(), None);
        for accepted in [10, 5_000] {
            config.apply(orders(Some(accepted))).expect("in range");
        }
    }
}
