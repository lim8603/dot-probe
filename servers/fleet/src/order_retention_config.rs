//! How long the order ledger keeps a finished order.
//!
//! The host sets what a run starts with (`FLEET_LEDGER_RETENTION_DAYS`), and a
//! period saved from the console replaces it, at later starts too. It is kept in
//! the fleet's own database, which a redundant pair replicates. Every clone of
//! the ledger reads the live period, so status answers go by a change at once and
//! the sweep by its next run. See ADR-077.

use std::sync::atomic::{AtomicU32, Ordering};

/// Days a finished order is kept when neither the host nor an administrator set
/// another period.
pub const DEFAULT_DAYS: u32 = 90;

/// Shortest period accepted, in days. An order's external id is free again once
/// the order is deleted, so an upstream that resends one after a long break must
/// still find it here.
pub const MIN_DAYS: u32 = 7;

/// Longest period accepted, in days: ten years.
pub const MAX_DAYS: u32 = 3_650;

/// A period, in days, outside the accepted range.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("order_retention_days must be between {MIN_DAYS} and {MAX_DAYS}, got {0}")]
pub struct OutOfRange(pub u32);

/// Checks a period in days against the accepted range.
///
/// # Errors
///
/// [`OutOfRange`] outside [`MIN_DAYS`]..=[`MAX_DAYS`].
pub fn check(days: u32) -> Result<(), OutOfRange> {
    if (MIN_DAYS..=MAX_DAYS).contains(&days) {
        Ok(())
    } else {
        Err(OutOfRange(days))
    }
}

/// The live period, shared by the REST surface that writes it and the ledger
/// that reads it.
#[derive(Debug)]
pub struct OrderRetentionConfig {
    host_days: AtomicU32,
    /// The period saved from the console; 0 when none was.
    saved_days: AtomicU32,
}

impl Default for OrderRetentionConfig {
    fn default() -> Self {
        Self {
            host_days: AtomicU32::new(DEFAULT_DAYS),
            saved_days: AtomicU32::new(0),
        }
    }
}

impl OrderRetentionConfig {
    /// The period the host gave its run, at least one day and otherwise without
    /// the range check. A saved period stands over it.
    pub fn set_host_days(&self, days: u32) {
        self.host_days.store(days.max(1), Ordering::Relaxed);
    }

    /// Days a finished order is kept and answered for.
    #[must_use]
    pub fn days(&self) -> u32 {
        self.saved_days()
            .unwrap_or_else(|| self.host_days.load(Ordering::Relaxed))
    }

    /// The period saved from the console, if one was. What a change that leaves
    /// it out keeps saved: the host's is never saved as one an administrator chose.
    #[must_use]
    pub fn saved_days(&self) -> Option<u32> {
        Some(self.saved_days.load(Ordering::Relaxed)).filter(|days| *days > 0)
    }

    /// Applies a period saved from the console.
    ///
    /// # Errors
    ///
    /// [`OutOfRange`] as [`check`]; nothing changes then.
    pub fn apply(&self, days: u32) -> Result<(), OutOfRange> {
        check(days)?;
        self.saved_days.store(days, Ordering::Relaxed);
        Ok(())
    }

    /// Applies what the fleet database holds over the period the run started
    /// with. With none saved, or one out of range, that one stands.
    pub fn apply_saved(&self, saved: Option<u32>) {
        if let Some(Err(e)) = saved.map(|days| self.apply(days)) {
            tracing::warn!("fleet settings: saved order retention refused ({e})");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_period_stands_over_the_hosts_whichever_comes_first() {
        let config = OrderRetentionConfig::default();
        assert_eq!((config.days(), config.saved_days()), (90, None));
        config.set_host_days(3);
        assert_eq!(config.days(), 3, "the host is not held to the range");
        config.apply(365).expect("in range");
        config.set_host_days(30);
        assert_eq!((config.days(), config.saved_days()), (365, Some(365)));
    }

    #[test]
    fn a_period_outside_the_range_changes_nothing() {
        let config = OrderRetentionConfig::default();
        for refused in [0, 6, 3_651] {
            assert_eq!(config.apply(refused), Err(OutOfRange(refused)));
        }
        config.apply_saved(Some(6));
        config.apply_saved(None);
        assert_eq!(config.days(), 90);
        config.apply(7).expect("the minimum is accepted");
        config.apply(3_650).expect("the maximum is accepted");
    }
}
