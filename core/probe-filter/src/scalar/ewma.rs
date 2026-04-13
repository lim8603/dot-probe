//! Exponentially Weighted Moving Average (EWMA) filter.
//!
//! ```text
//! smoothed = α × raw  +  (1 − α) × previous_smoothed
//! ```
//!
//! O(1) memory, single parameter (α).  Higher α tracks the signal more
//! closely; lower α suppresses noise more aggressively.

use serde::{Deserialize, Serialize};

use super::ScalarFilter;

/// EWMA scalar filter.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Ewma {
    alpha: f64,
    state: Option<f64>,
}

impl Ewma {
    /// Create a new EWMA filter.
    ///
    /// `alpha` ∈ (0, 1] — weight of the newest measurement.
    ///
    /// # Panics
    ///
    /// Panics if `alpha` is not in (0, 1].
    #[must_use]
    pub fn new(alpha: f64) -> Self {
        assert!(
            alpha > 0.0 && alpha <= 1.0,
            "alpha must be in (0, 1], got {alpha}"
        );
        Self { alpha, state: None }
    }

    /// Current smoothing factor.
    #[must_use]
    pub fn alpha(&self) -> f64 {
        self.alpha
    }
}

impl ScalarFilter for Ewma {
    fn update(&mut self, value: f64) -> f64 {
        let smoothed = match self.state {
            Some(prev) => self.alpha * value + (1.0 - self.alpha) * prev,
            None => value,
        };
        self.state = Some(smoothed);
        smoothed
    }

    fn value(&self) -> Option<f64> {
        self.state
    }

    fn reset(&mut self) {
        self.state = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOL: f64 = 1e-12;

    #[test]
    fn first_update_returns_raw() {
        let mut f = Ewma::new(0.3);
        assert_eq!(f.update(10.0), 10.0);
    }

    #[test]
    fn second_update_blends() {
        let mut f = Ewma::new(0.3);
        f.update(10.0);
        let v = f.update(20.0);
        // 0.3 * 20 + 0.7 * 10 = 13.0
        assert!((v - 13.0).abs() < TOL);
    }

    #[test]
    fn alpha_one_passes_through() {
        let mut f = Ewma::new(1.0);
        f.update(5.0);
        assert!((f.update(99.0) - 99.0).abs() < TOL);
    }

    #[test]
    fn converges_to_constant() {
        let mut f = Ewma::new(0.1);
        for _ in 0..200 {
            f.update(42.0);
        }
        assert!((f.value().unwrap() - 42.0).abs() < 1e-6);
    }

    #[test]
    fn low_alpha_suppresses_noise() {
        let mut f = Ewma::new(0.05);
        let signal = [24.1, 23.8, 24.3, 24.0, 23.9, 24.2, 23.7, 24.1];
        let mut last = 0.0;
        for &v in &signal {
            last = f.update(v);
        }
        // Should be close to the mean (~24.01) and not swing wildly
        assert!((last - 24.0).abs() < 0.2);
    }

    #[test]
    fn reset_clears_state() {
        let mut f = Ewma::new(0.5);
        f.update(100.0);
        f.reset();
        assert!(f.value().is_none());
        assert!((f.update(50.0) - 50.0).abs() < TOL);
    }

    #[test]
    fn value_before_update_is_none() {
        let f = Ewma::new(0.5);
        assert!(f.value().is_none());
    }

    #[test]
    #[should_panic(expected = "alpha must be in (0, 1]")]
    fn zero_alpha_panics() {
        let _ = Ewma::new(0.0);
    }

    #[test]
    #[should_panic(expected = "alpha must be in (0, 1]")]
    fn negative_alpha_panics() {
        let _ = Ewma::new(-0.1);
    }

    #[test]
    #[should_panic(expected = "alpha must be in (0, 1]")]
    fn alpha_over_one_panics() {
        let _ = Ewma::new(1.1);
    }

    #[test]
    fn serde_roundtrip() {
        let mut f = Ewma::new(0.3);
        f.update(10.0);
        f.update(20.0);
        let json = serde_json::to_string(&f).unwrap();
        let restored: Ewma = serde_json::from_str(&json).unwrap();
        assert!((restored.value().unwrap() - f.value().unwrap()).abs() < TOL);
        assert!((restored.alpha() - 0.3).abs() < TOL);
    }
}
