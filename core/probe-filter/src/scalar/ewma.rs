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
    /// Feed a new raw value.
    ///
    /// # Non-finite inputs
    ///
    /// `NaN` and `±Infinity` are treated as a transient sensor glitch:
    /// state is left untouched and the previous smoothed value is
    /// returned. Without this guard, a single `NaN` would poison the
    /// recurrence — all subsequent outputs would be `NaN` regardless of
    /// later inputs. Callers that want strict behaviour should validate
    /// at the source and never forward non-finite samples.
    fn update(&mut self, value: f64) -> f64 {
        if !value.is_finite() {
            return self.state.unwrap_or(0.0);
        }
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
        assert!((f.update(10.0) - 10.0).abs() < TOL);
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

    // ── S3.2: NaN / Infinity defence ────────────────────────────────

    #[test]
    fn nan_input_preserves_state() {
        let mut f = Ewma::new(0.3);
        f.update(10.0);
        let before = f.value().unwrap();
        let returned = f.update(f64::NAN);
        assert!((returned - before).abs() < TOL);
        assert!((f.value().unwrap() - before).abs() < TOL);
    }

    #[test]
    fn infinity_input_preserves_state() {
        let mut f = Ewma::new(0.3);
        f.update(10.0);
        f.update(f64::INFINITY);
        f.update(f64::NEG_INFINITY);
        // State still equals the single 10.0 we fed.
        assert!((f.value().unwrap() - 10.0).abs() < TOL);
    }

    #[test]
    fn nan_before_first_update_returns_neutral_zero() {
        let mut f = Ewma::new(0.5);
        let v = f.update(f64::NAN);
        assert!(v.abs() < TOL);
        assert!(f.value().is_none()); // state still uninitialized
        // A legitimate first sample now initialises normally.
        assert!((f.update(7.0) - 7.0).abs() < TOL);
    }

    #[test]
    fn nan_does_not_propagate_through_long_sequence() {
        // Regression: a non-finite sample used to set state = Some(NaN),
        // poisoning every subsequent output.
        let mut f = Ewma::new(0.3);
        f.update(5.0);
        f.update(f64::NAN);
        f.update(f64::INFINITY);
        let v = f.update(10.0);
        // 0.3 * 10 + 0.7 * 5 = 6.5
        assert!((v - 6.5).abs() < TOL, "got {v}");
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
