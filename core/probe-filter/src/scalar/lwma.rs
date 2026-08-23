//! Linear Weighted Moving Average (LWMA) filter.
//!
//! Maintains a sliding window of the last *N* values and computes a
//! weighted average where the newest sample gets the highest weight
//! (linearly increasing: 1, 2, 3, … N).
//!
//! Unlike [`Ewma`](super::Ewma) which is O(1) memory, LWMA stores the
//! full window.  The benefit is a sharper transition when the signal
//! changes — old samples are fully evicted after N steps.
//!
//! # Complexity
//!
//! Both [`update`](ScalarFilter::update) and [`value`](ScalarFilter::value)
//! are O(1) amortised: the sum of samples (`raw_sum`) and the weighted
//! sum (`weighted_sum`) are maintained incrementally. The classic
//! recurrence when a new sample `xₙ` arrives and the oldest sample `x₀`
//! is evicted from a full window is
//!
//! ```text
//! weighted_sumₙ = weighted_sumₙ₋₁ + N·xₙ − raw_sumₙ₋₁
//! raw_sumₙ      = raw_sumₙ₋₁      +   xₙ − x₀
//! ```
//!
//! The identity `Σ(i+1)·x[i] (new) = Σ(i)·x[i] (old) − x₀ − x₁ − … − x_{N-2} + N·xₙ`
//! plus the shift-by-one bookkeeping reduces to the two lines above.
//! During the initial fill (window not yet full) only the new sample is
//! folded in; no eviction happens.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use super::ScalarFilter;

/// LWMA scalar filter with a fixed-size sliding window.
///
/// Maintains `raw_sum` and `weighted_sum` incrementally so that each
/// `update` / `value` call is O(1) regardless of `window_size`.
/// `buffer` is kept to permit correct eviction of the oldest sample.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(from = "LwmaRepr")]
pub struct Lwma {
    window_size: usize,
    buffer: VecDeque<f64>,
    /// Σ x[i] over the current buffer.
    raw_sum: f64,
    /// Σ (i+1)·x[i] with i=0 for the oldest sample — matches the returned
    /// weighted average when divided by the triangular weight total.
    weighted_sum: f64,
}

/// Deserialization helper — rebuilds `raw_sum` / `weighted_sum` from the
/// buffer so that old JSON produced before the incremental-state fields
/// existed still round-trips to a consistent `Lwma` state.
#[derive(Deserialize)]
struct LwmaRepr {
    window_size: usize,
    buffer: VecDeque<f64>,
    #[serde(default)]
    raw_sum: Option<f64>,
    #[serde(default)]
    weighted_sum: Option<f64>,
}

impl From<LwmaRepr> for Lwma {
    fn from(r: LwmaRepr) -> Self {
        // Accept cached sums if present AND structurally consistent; otherwise
        // recompute from the buffer. This protects against JSON that was
        // produced before the incremental fields existed as well as JSON
        // that was tampered with.
        let (raw, weighted) = recompute_sums(&r.buffer);
        let raw_sum = match r.raw_sum {
            Some(v) if (v - raw).abs() < 1e-9 => v,
            _ => raw,
        };
        let weighted_sum = match r.weighted_sum {
            Some(v) if (v - weighted).abs() < 1e-9 => v,
            _ => weighted,
        };
        Lwma {
            window_size: r.window_size,
            buffer: r.buffer,
            raw_sum,
            weighted_sum,
        }
    }
}

// SAFETY: `i` is bounded by `buffer.len() ≤ Lwma::window_size`. Typical
// robotics window sizes are 5–50 samples, far below `f64` mantissa (2^52).
#[allow(clippy::cast_precision_loss)]
fn recompute_sums(buffer: &VecDeque<f64>) -> (f64, f64) {
    let mut raw = 0.0;
    let mut weighted = 0.0;
    for (i, &v) in buffer.iter().enumerate() {
        raw += v;
        weighted += ((i + 1) as f64) * v;
    }
    (raw, weighted)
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
        assert!(
            window_size > 0,
            "window_size must be ≥ 1, got {window_size}"
        );
        Self {
            window_size,
            buffer: VecDeque::with_capacity(window_size),
            raw_sum: 0.0,
            weighted_sum: 0.0,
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

    /// Triangular weight total `1 + 2 + … + n = n(n+1)/2` as `f64`.
    // SAFETY: `n` is `self.buffer.len()` which is bounded by `window_size`.
    // Typical windows are 5–50 samples, far below `f64` mantissa (2^52).
    #[allow(clippy::cast_precision_loss)]
    fn weight_total(n: usize) -> f64 {
        (n as f64) * ((n as f64) + 1.0) / 2.0
    }

    /// Report the current weighted average.
    ///
    /// Uses the cached `weighted_sum` so this is O(1).
    /// Returns `0.0` on an empty buffer — callers that need to distinguish
    /// "no samples yet" from "smoothed zero" should use [`value`](Self::value)
    /// which returns `Option<f64>`.
    fn weighted_avg(&self) -> f64 {
        let n = self.buffer.len();
        if n == 0 {
            return 0.0;
        }
        self.weighted_sum / Self::weight_total(n)
    }
}

impl ScalarFilter for Lwma {
    /// Feed a new raw value into the sliding window in O(1).
    ///
    /// # Non-finite inputs
    ///
    /// `NaN` and `±Infinity` are treated as a transient sensor glitch:
    /// the buffer is left untouched and the current weighted average is
    /// returned. Without this guard a non-finite sample would persist
    /// inside the window for up to `window_size` steps, silently
    /// corrupting every output until it was evicted.
    // SAFETY: `window_size` and `buffer.len()` are both bounded by the
    // window size chosen at construction. Typical robotics windows are
    // 5–50 samples, far below `f64` mantissa (2^52).
    #[allow(clippy::cast_precision_loss)]
    fn update(&mut self, value: f64) -> f64 {
        if !value.is_finite() {
            return self.weighted_avg();
        }

        if self.buffer.len() == self.window_size {
            // Full window: shift weights down by one, drop the oldest.
            // Derivation:
            //   Σᵢ(i+1)·x[i]        (after push, before drop)
            //   = Σᵢ'(i'+1)·x[i'+1] + 1·x[0]
            // Shifting indices after drop:
            //   new weighted_sum = old_weighted_sum - raw_sum + (N-1)·new_value?
            //
            // The clean recurrence is:
            //   weighted_sum_new = weighted_sum_old - raw_sum_old + N·new_value
            //   raw_sum_new      = raw_sum_old      - oldest       + new_value
            // after the oldest sample is evicted.
            let Some(oldest) = self.buffer.pop_front() else {
                // Only reachable for a zero window, where "full" and "empty"
                // are the same state and there is nothing to evict or update.
                return self.weighted_avg();
            };
            let n = self.window_size as f64;
            self.weighted_sum = self.weighted_sum - self.raw_sum + n * value;
            self.raw_sum = self.raw_sum - oldest + value;
        } else {
            // Initial fill: append at the end, weight = len_after_push.
            // weighted_sum_new = weighted_sum_old + (len+1)·new_value
            let new_weight = (self.buffer.len() as f64) + 1.0;
            self.weighted_sum += new_weight * value;
            self.raw_sum += value;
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
        self.raw_sum = 0.0;
        self.weighted_sum = 0.0;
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

    // ── S3.2: NaN / Infinity defence ────────────────────────────────

    #[test]
    fn nan_input_is_ignored() {
        let mut f = Lwma::new(3);
        f.update(10.0);
        f.update(20.0);
        let before = f.value().unwrap();
        let returned = f.update(f64::NAN);
        assert!((returned - before).abs() < TOL);
        // Buffer must not contain the NaN.
        assert_eq!(f.len(), 2);
        // A later legitimate sample integrates as if NaN never arrived.
        let v = f.update(30.0);
        // window: [10, 20, 30], weights [1,2,3], (10+40+90)/6
        assert!((v - 140.0 / 6.0).abs() < TOL);
    }

    #[test]
    fn infinity_input_is_ignored() {
        let mut f = Lwma::new(3);
        f.update(10.0);
        f.update(f64::INFINITY);
        f.update(f64::NEG_INFINITY);
        assert_eq!(f.len(), 1);
        assert!((f.value().unwrap() - 10.0).abs() < TOL);
    }

    #[test]
    fn nan_before_first_update_returns_neutral_zero() {
        let mut f = Lwma::new(3);
        let v = f.update(f64::NAN);
        assert!(v.abs() < TOL);
        assert!(f.is_empty());
    }

    // ── S5.6: incremental O(1) update correctness ───────────────────

    // SAFETY: `i` is bounded by `naive_buffer.len() ≤ 5` (window size),
    // so `(i + 1) as f64` produces exact values in [1.0, 5.0] — well within
    // f64 mantissa range. No precision loss possible for such small indices.
    #[allow(clippy::cast_precision_loss)]
    #[test]
    fn incremental_matches_recomputation_over_many_samples() {
        // Feed a varied sequence through the incremental filter and
        // compare against a fresh brute-force recomputation after each
        // step. Any drift in the incremental math would surface here.
        let mut f = Lwma::new(5);
        let mut naive_buffer = Vec::<f64>::new();
        let samples = [
            1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 1.5, 2.5, 3.5,
        ];
        for &x in &samples {
            let incremental = f.update(x);
            if naive_buffer.len() == 5 {
                naive_buffer.remove(0);
            }
            naive_buffer.push(x);
            let mut num = 0.0_f64;
            let mut den = 0.0_f64;
            for (i, &v) in naive_buffer.iter().enumerate() {
                let weight = (i + 1) as f64;
                num += weight * v;
                den += weight;
            }
            let naive = num / den;
            assert!(
                (incremental - naive).abs() < 1e-9,
                "drift at sample {x}: incremental={incremental}, naive={naive}"
            );
        }
    }

    #[test]
    fn deserialize_legacy_json_without_sums_still_works() {
        // JSON produced before the incremental-state fields existed.
        let legacy = r#"{"window_size":3,"buffer":[10.0,20.0,30.0]}"#;
        let f: Lwma = serde_json::from_str(legacy).unwrap();
        // Weighted average: (10 + 40 + 90) / 6 = 140 / 6.
        assert!((f.value().unwrap() - 140.0 / 6.0).abs() < TOL);
    }

    #[test]
    fn deserialize_tampered_sums_are_rebuilt() {
        // Sums that do not agree with the buffer are silently replaced by
        // the correct recomputation — stale or tampered caches cannot
        // produce wrong output.
        let tampered =
            r#"{"window_size":3,"buffer":[10.0,20.0,30.0],"raw_sum":9999.0,"weighted_sum":9999.0}"#;
        let f: Lwma = serde_json::from_str(tampered).unwrap();
        assert!((f.value().unwrap() - 140.0 / 6.0).abs() < TOL);
    }

    #[test]
    fn reset_zeroes_cached_sums() {
        let mut f = Lwma::new(4);
        f.update(1.0);
        f.update(2.0);
        f.reset();
        // After reset a single new sample gives raw value.
        assert!((f.update(7.0) - 7.0).abs() < TOL);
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
