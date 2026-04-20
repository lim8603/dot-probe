//! Dynamic motion envelope applied downstream of the path / velocity
//! command layer.
//!
//! [`SafetySpeedLimit`](crate::safety::SafetySpeedLimit) caps velocity
//! magnitude in response to ISO-3691-4 safety grades. [`MotionEnvelope`]
//! is a separate axis: it caps **acceleration** (and optionally velocity
//! via a factor) based on the battery's current delivery capability
//! (`SoC`, cell temperature, DCL). The two compose — the
//! [`VelocityShaper`](crate::motion::VelocityShaper) clamps first by the
//! safety grade, then by the motion envelope, then by its own jerk /
//! comfort ramp.

/// Dynamic acceleration / velocity cap published by the power-envelope
/// monitor.
///
/// Fields use SI units: `m/s²` for linear / `rad/s²` for angular
/// acceleration, and a dimensionless `velocity_factor` in `[0.0, 1.0]`
/// applied multiplicatively to the commanded speed. `UNRESTRICTED`
/// disables the cap (sentinel values chosen so `min` composition still
/// produces sensible results).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionEnvelope {
    /// Maximum allowed linear acceleration magnitude (m/s²).
    pub max_linear_accel: f64,
    /// Maximum allowed angular acceleration magnitude (rad/s²).
    pub max_angular_accel: f64,
    /// Proportional velocity cap. `1.0` = no reduction, `0.0` = full stop.
    pub velocity_factor: f64,
}

impl MotionEnvelope {
    /// No restriction — acts as the additive identity for [`min`](Self::min).
    ///
    /// Uses `INFINITY` for acceleration caps so `min`-composition leaves
    /// a narrower envelope unchanged, and `1.0` for the velocity factor.
    pub const UNRESTRICTED: Self = Self {
        max_linear_accel: f64::INFINITY,
        max_angular_accel: f64::INFINITY,
        velocity_factor: 1.0,
    };

    /// Full-stop sentinel — all fields zeroed.
    pub const FULL_STOP: Self = Self {
        max_linear_accel: 0.0,
        max_angular_accel: 0.0,
        velocity_factor: 0.0,
    };

    /// Construct an envelope; the caller is responsible for supplying
    /// non-negative, non-NaN values. `VelocityShaper` defends against
    /// misconfigured values at apply time.
    #[must_use]
    pub const fn new(max_linear_accel: f64, max_angular_accel: f64, velocity_factor: f64) -> Self {
        Self {
            max_linear_accel,
            max_angular_accel,
            velocity_factor,
        }
    }

    /// Pointwise minimum of two envelopes — narrower wins.
    ///
    /// NaN inputs are coerced to `0.0` (fail-safe); `velocity_factor` is
    /// additionally clamped to `[0.0, 1.0]`.
    #[must_use]
    pub fn min(self, other: Self) -> Self {
        fn safe_min(a: f64, b: f64) -> f64 {
            let a = if a.is_nan() { 0.0 } else { a };
            let b = if b.is_nan() { 0.0 } else { b };
            a.min(b).max(0.0)
        }
        Self {
            max_linear_accel: safe_min(self.max_linear_accel, other.max_linear_accel),
            max_angular_accel: safe_min(self.max_angular_accel, other.max_angular_accel),
            velocity_factor: safe_min(self.velocity_factor, other.velocity_factor).min(1.0),
        }
    }

    /// `true` when every field indicates a full stop.
    #[must_use]
    pub fn is_full_stop(&self) -> bool {
        self.max_linear_accel == 0.0 && self.max_angular_accel == 0.0 && self.velocity_factor == 0.0
    }
}

impl Default for MotionEnvelope {
    fn default() -> Self {
        Self::UNRESTRICTED
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unrestricted_is_identity_under_min() {
        let narrow = MotionEnvelope::new(1.5, 0.8, 0.6);
        assert_eq!(MotionEnvelope::UNRESTRICTED.min(narrow), narrow);
        assert_eq!(narrow.min(MotionEnvelope::UNRESTRICTED), narrow);
    }

    #[test]
    fn min_takes_narrower_on_each_axis() {
        let a = MotionEnvelope::new(2.0, 1.0, 0.8);
        let b = MotionEnvelope::new(1.0, 1.5, 0.5);
        let m = a.min(b);
        assert!((m.max_linear_accel - 1.0).abs() < 1e-12);
        assert!((m.max_angular_accel - 1.0).abs() < 1e-12);
        assert!((m.velocity_factor - 0.5).abs() < 1e-12);
    }

    // RATIONALE: asserts the NaN fail-safe contract — fields must be
    //            coerced to the literal sentinel `0.0` bit-exact.
    #[allow(clippy::float_cmp)]
    #[test]
    fn min_coerces_nan_inputs_to_zero() {
        let bad = MotionEnvelope::new(f64::NAN, f64::NAN, f64::NAN);
        let good = MotionEnvelope::new(2.0, 1.0, 0.8);
        let m = bad.min(good);
        assert_eq!(m.max_linear_accel, 0.0);
        assert_eq!(m.max_angular_accel, 0.0);
        assert_eq!(m.velocity_factor, 0.0);
    }

    #[test]
    fn velocity_factor_clamped_to_one() {
        // A misconfigured envelope with factor > 1 should still not
        // amplify when composed.
        let amp = MotionEnvelope::new(10.0, 10.0, 2.0);
        let m = amp.min(MotionEnvelope::UNRESTRICTED);
        assert!(m.velocity_factor <= 1.0);
    }

    #[test]
    fn full_stop_is_full_stop() {
        assert!(MotionEnvelope::FULL_STOP.is_full_stop());
        assert!(!MotionEnvelope::UNRESTRICTED.is_full_stop());
    }

    #[test]
    fn default_is_unrestricted() {
        assert_eq!(MotionEnvelope::default(), MotionEnvelope::UNRESTRICTED);
    }
}
