//! Linear Weighted Moving Average (LWMA) filter.
//!
//! Maintains a sliding window of the last *N* values and computes a
//! weighted average where the newest sample gets the highest weight
//! (linearly increasing: 1, 2, 3, … N).
//!
//! Unlike [`Ewma`](super::Ewma) which is O(1) memory, LWMA stores the
//! full window.  The benefit is a sharper transition when the signal
//! changes — old samples are fully evicted after N steps.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use super::ScalarFilter;

/// LWMA scalar filter with a fixed-size sliding window.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Lwma {
    window_size: usize,
    buffer: VecDeque<f64>,
}

impl Lwma {
    /// Create a new LWMA filter.
    ///
    /// `window_size` — number of samples to keep.  Must be ≥ 1.
    ///
    /// # Panics
    ///
    /// Panics if `window_size` is zero.
    #[must_use]
    pub fn new(window_size: usize) -> Self {
        assert!(window_size > 0, "window_size must be ≥ 1, got {window_size}");
        Self {
            window_size,
            buffer: VecDeque::with_capacity(window_size),
        }
    }

    /// Current window size setting.
    #[must_use]
    pub fn window_size(&self) -> usize {
        self.window_size
    }

    /// Number of samples currently stored (≤ `window_size`).
    #[must_use]
    pub fn len(&self) -> usize {
        self.buffer.len()
    }

    /// Whether the buffer is empty (no updates yet).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.buffer.is_empty()
    }

    /// Compute weighted average of the current buffer.
    /// Weights: oldest=1, …, newest=N.
    #[allow(clippy::cast_precision_loss)] // window index ≪ 2^52
    fn weighted_avg(&self) -> f64 {
        let n = self.buffer.len();
        if n == 0 {
            return 0.0;
        }
        let mut weighted_sum = 0.0;
        let mut weight_total = 0.0;
        for (i, &v) in self.buffer.iter().enumerate() {
            let w = (i + 1) as f64;
            weighted_sum += w * v;
            weight_total += w;
        }
        weighted_sum / weight_total
    }
}

impl ScalarFilter for Lwma {
    fn update(&mut self, value: f64) -> f64 {
        if self.buffer.len() == self.window_size {
            self.buffer.pop_front();
        }
        self.buffer.push_back(value);
        self.weighted_avg()
    }

    fn value(&self) -> Option<f64> {
        if self.buffer.is_empty() {
            None
        } else {
            Some(self.weighted_avg())
        }
    }

    fn reset(&mut self) {
        self.buffer.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOL: f64 = 1e-12;

    #[test]
    fn first_update_returns_raw() {
        let mut f = Lwma::new(5);
        assert!((f.update(10.0) - 10.0).abs() < TOL);
    }

    #[test]
    fn two_samples_weighted() {
        let mut f = Lwma::new(5);
        f.update(10.0);
        let v = f.update(20.0);
        // weights: [1, 2], sum = 1*10 + 2*20 = 50, total = 3
        assert!((v - 50.0 / 3.0).abs() < TOL);
    }

    #[test]
    fn window_eviction() {
        let mut f = Lwma::new(3);
        f.update(10.0);
        f.update(20.0);
        f.update(30.0);
        // buffer: [10, 20, 30], weights [1, 2, 3]
        // (10 + 40 + 90) / 6 = 140/6
        let full = f.value().unwrap();
        assert!((full - 140.0 / 6.0).abs() < TOL);

        // Push 40 → evicts 10, buffer: [20, 30, 40]
        let v = f.update(40.0);
        // (1*20 + 2*30 + 3*40) / 6 = (20+60+120)/6 = 200/6
        assert!((v - 200.0 / 6.0).abs() < TOL);
        assert_eq!(f.len(), 3);
    }

    #[test]
    fn converges_to_constant() {
        let mut f = Lwma::new(10);
        for _ in 0..50 {
            f.update(42.0);
        }
        assert!((f.value().unwrap() - 42.0).abs() < TOL);
    }

    #[test]
    fn newest_has_most_weight() {
        // window=2: weights [1, 2]. New value should dominate.
        let mut f = Lwma::new(2);
        f.update(0.0);
        let v = f.update(90.0);
        // (1*0 + 2*90) / 3 = 60
        assert!((v - 60.0).abs() < TOL);
    }

    #[test]
    fn window_size_one_passes_through() {
        let mut f = Lwma::new(1);
        f.update(5.0);
        assert!((f.update(99.0) - 99.0).abs() < TOL);
    }

    #[test]
    fn reset_clears_buffer() {
        let mut f = Lwma::new(5);
        f.update(10.0);
        f.update(20.0);
        f.reset();
        assert!(f.value().is_none());
        assert!(f.is_empty());
        assert!((f.update(50.0) - 50.0).abs() < TOL);
    }

    #[test]
    fn value_before_update_is_none() {
        let f = Lwma::new(5);
        assert!(f.value().is_none());
    }

    #[test]
    #[should_panic(expected = "window_size must be")]
    fn zero_window_panics() {
        let _ = Lwma::new(0);
    }

    #[test]
    fn serde_roundtrip() {
        let mut f = Lwma::new(4);
        f.update(1.0);
        f.update(2.0);
        f.update(3.0);
        let json = serde_json::to_string(&f).unwrap();
        let restored: Lwma = serde_json::from_str(&json).unwrap();
        assert!((restored.value().unwrap() - f.value().unwrap()).abs() < TOL);
        assert_eq!(restored.len(), 3);
    }
}
