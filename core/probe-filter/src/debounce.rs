//! Debounce filter — confirms a signal only after N consecutive
//! identical readings.
//!
//! Prevents sensor noise from causing alarm flickering.
//!
//! ```text
//! readings: [A, A, B, A, A, A]   (window = 3)
//!                          ^^^ → confirmed = A
//! ```

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

/// A debounce filter that requires `threshold` consecutive identical
/// values before confirming a signal change.
///
/// `T` must be `Eq` so the filter can compare consecutive readings.
///
/// # Panics
///
/// [`Debounce::new`] panics if `threshold` is zero.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Debounce<T> {
    threshold: usize,
    buffer: VecDeque<T>,
    confirmed: Option<T>,
}

impl<T: Eq + Clone> Debounce<T> {
    /// Create a new debounce filter.
    ///
    /// `threshold` — number of consecutive identical readings required
    /// to confirm a value.  Must be ≥ 1.
    ///
    /// # Panics
    ///
    /// Panics if `threshold` is zero.
    #[must_use]
    pub fn new(threshold: usize) -> Self {
        assert!(threshold > 0, "threshold must be ≥ 1, got {threshold}");
        Self {
            threshold,
            buffer: VecDeque::with_capacity(threshold),
            confirmed: None,
        }
    }

    /// Feed a new reading.
    ///
    /// Returns `Some(&confirmed)` if the last `threshold` readings are
    /// identical, `None` otherwise.  Never panics after construction.
    #[allow(clippy::missing_panics_doc)] // redundant: update has no panic path
    pub fn update(&mut self, value: T) -> Option<&T> {
        // If the new value differs from the tail of the buffer, reset.
        if self.buffer.back().is_some_and(|last| *last != value) {
            self.buffer.clear();
        }

        self.buffer.push_back(value);

        // Keep only the last `threshold` entries.
        while self.buffer.len() > self.threshold {
            self.buffer.pop_front();
        }

        if self.buffer.len() == self.threshold {
            // All entries are identical (guaranteed by the reset above). The `?`
            // fires only for a zero threshold, which deserialization can produce:
            // the buffer is then empty and there is nothing to confirm.
            let last = self.buffer.back().cloned()?;
            self.confirmed = Some(last);
            self.confirmed.as_ref()
        } else {
            None
        }
    }

    /// Last confirmed value, or `None` if never confirmed.
    #[must_use]
    pub fn confirmed(&self) -> Option<&T> {
        self.confirmed.as_ref()
    }

    /// Number of consecutive identical readings so far.
    #[must_use]
    pub fn streak(&self) -> usize {
        self.buffer.len()
    }

    /// The confirmation threshold.
    #[must_use]
    pub fn threshold(&self) -> usize {
        self.threshold
    }

    /// Reset internal state.
    pub fn reset(&mut self) {
        self.buffer.clear();
        self.confirmed = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confirms_after_threshold() {
        let mut d = Debounce::new(3);
        assert!(d.update(1).is_none());
        assert!(d.update(1).is_none());
        assert_eq!(d.update(1), Some(&1));
    }

    #[test]
    fn resets_on_different_value() {
        let mut d = Debounce::new(3);
        d.update(1);
        d.update(1);
        d.update(2); // different → reset
        assert!(d.update(2).is_none()); // streak = 2, not 3 yet
        assert_eq!(d.update(2), Some(&2)); // streak = 3 → confirmed
    }

    #[test]
    fn threshold_one_always_confirms() {
        let mut d = Debounce::new(1);
        assert_eq!(d.update(42), Some(&42));
        assert_eq!(d.update(99), Some(&99));
    }

    #[test]
    fn noise_prevents_confirmation() {
        let mut d = Debounce::new(3);
        // Alternating → never reaches 3 consecutive
        assert!(d.update(1).is_none());
        assert!(d.update(2).is_none());
        assert!(d.update(1).is_none());
        assert!(d.update(2).is_none());
        assert!(d.confirmed().is_none());
    }

    #[test]
    fn confirmed_persists_after_noise() {
        let mut d = Debounce::new(2);
        d.update(5);
        d.update(5); // confirmed = 5
        assert_eq!(d.confirmed(), Some(&5));

        d.update(9); // new streak starts, but confirmed stays
        assert_eq!(d.confirmed(), Some(&5));
    }

    #[test]
    fn streak_tracks_consecutive() {
        let mut d = Debounce::new(5);
        assert_eq!(d.streak(), 0);
        d.update(1);
        assert_eq!(d.streak(), 1);
        d.update(1);
        assert_eq!(d.streak(), 2);
        d.update(2); // reset
        assert_eq!(d.streak(), 1);
    }

    #[test]
    fn reset_clears_all() {
        let mut d = Debounce::new(2);
        d.update(1);
        d.update(1);
        assert_eq!(d.confirmed(), Some(&1));
        d.reset();
        assert!(d.confirmed().is_none());
        assert_eq!(d.streak(), 0);
    }

    #[test]
    fn works_with_enum() {
        #[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
        enum Signal {
            Ok,
            Error,
        }

        let mut d = Debounce::new(3);
        d.update(Signal::Error);
        d.update(Signal::Error);
        assert!(d.confirmed().is_none());
        assert_eq!(d.update(Signal::Error), Some(&Signal::Error));
    }

    #[test]
    fn serde_roundtrip() {
        let mut d = Debounce::new(3);
        d.update(10);
        d.update(10);
        d.update(10);
        let json = serde_json::to_string(&d).unwrap();
        let restored: Debounce<i32> = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.confirmed(), Some(&10));
        assert_eq!(restored.threshold(), 3);
    }

    #[test]
    #[should_panic(expected = "threshold must be")]
    fn zero_threshold_panics() {
        let _ = Debounce::<i32>::new(0);
    }
}
