//! What the real-time threads count for the robot's lifetime counters.
//!
//! A real-time thread cannot take the lock the counter book sits behind, so it adds
//! to these atomics instead, and a sampler off the real-time path reads the totals
//! and adds what changed since its last read. The totals start from zero every run:
//! what came before lives in the book. See ADR-091.

use std::sync::atomic::{AtomicU64, Ordering};

/// Lock-free totals of one run, written by the control loop.
#[derive(Debug, Default)]
pub struct Tally {
    /// Distance driven, in micrometres: whole units keep the sum exact over years.
    odometer_um: AtomicU64,
    /// Times the fault axis went into the E-Stop.
    estop_entries: AtomicU64,
}

impl Tally {
    /// Adds the distance a tick drove, in metres. Wait-free.
    pub(crate) fn add_distance(&self, metres: f64) {
        if metres.is_nan() || metres <= 0.0 {
            return;
        }
        // A float cast saturates, and no tick drives anywhere near `u64::MAX` µm.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let um = (metres * 1e6).round() as u64;
        self.odometer_um.fetch_add(um, Ordering::Relaxed);
    }

    /// Counts the fault axis going into the E-Stop. Wait-free.
    pub(crate) fn count_estop_entry(&self) {
        self.estop_entries.fetch_add(1, Ordering::Relaxed);
    }

    /// The distance driven this run, in metres.
    #[must_use]
    pub fn odometer_m(&self) -> f64 {
        // Exact below 2^53 µm, some 9,000 km in one run.
        #[allow(clippy::cast_precision_loss)]
        let um = self.odometer_um.load(Ordering::Relaxed) as f64;
        um / 1e6
    }

    /// The times the fault axis went into the E-Stop this run.
    #[must_use]
    pub fn estop_entries(&self) -> u64 {
        self.estop_entries.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distance_adds_up_in_whole_micrometres_and_never_goes_back() {
        let tally = Tally::default();
        for _ in 0..1_000 {
            tally.add_distance(0.012_345_6);
        }
        tally.add_distance(-1.0);
        tally.add_distance(f64::NAN);
        assert!((tally.odometer_m() - 12.346).abs() < 1e-9);
    }

    #[test]
    fn estop_entries_count_one_each() {
        let tally = Tally::default();
        tally.count_estop_entry();
        tally.count_estop_entry();
        assert_eq!(tally.estop_entries(), 2);
    }
}
