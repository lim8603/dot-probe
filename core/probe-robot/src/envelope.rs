//! Dynamic motion envelope applied downstream of the path / velocity
//! command layer.
//!
//! [`SafetySpeedLimit`](crate::safety::SafetySpeedLimit) caps velocity
//! magnitude in response to ISO-3691-4 safety grades. [`MotionEnvelope`]
//! is a separate axis: it caps **acceleration** (and optionally velocity
//! via a factor) based on the battery's current delivery capability
//! (`SoC`, cell temperature, DCL), and its speed, normal deceleration and jerk
//! as well by what the robot carries ([`crate::payload_limits`]). The two compose — the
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
    /// Maximum allowed linear **traction** acceleration magnitude (m/s²) —
    /// the speeding-up direction, drawing from the pack (bounded by DCL).
    pub max_linear_accel: f64,
    /// Maximum allowed angular acceleration magnitude (rad/s²).
    pub max_angular_accel: f64,
    /// Maximum allowed **regenerative** (motor-braking) deceleration
    /// magnitude (m/s²): the slowing-down direction, pushing current *into*
    /// the pack (bounded by the BMS charge-current limit, CCL). See ADR-005.
    ///
    /// **This caps normal regen braking only.** Emergency stops and the
    /// `FULL_STOP` envelope are served by the mechanical brake
    /// (`brake_binding`), which dissipates energy as heat and is *not* bounded
    /// by the pack's charge acceptance, so this field is `INFINITY` in both
    /// `UNRESTRICTED` and `FULL_STOP`: a robot must always be able to stop,
    /// even when the pack cannot accept regen current.
    pub max_regen_accel: f64,
    /// Proportional velocity cap. `1.0` = no reduction, `0.0` = full stop.
    pub velocity_factor: f64,
    /// Maximum allowed **lateral** (centripetal) acceleration on a curve (m/s²):
    /// a curve is driven no faster than `√(this / curvature)`. It narrows the
    /// model's own curve limit, as a payload that must not be shaken would; it
    /// never widens it. See ADR-096.
    pub max_lateral_accel: f64,
    /// Fastest ground speed allowed (m/s), as a payload limits it.
    pub max_speed: f64,
    /// Maximum **normal** deceleration (m/s²), as a payload limits it: apart from
    /// [`max_regen_accel`](Self::max_regen_accel), so the two causes do not mix,
    /// and like it never bounding an emergency stop or [`FULL_STOP`](Self::FULL_STOP).
    /// See ADR-099.
    pub max_decel: f64,
    /// Maximum rate the linear acceleration may change at (m/s³), as a payload
    /// limits it. It narrows the drive profile's jerk, and gives one to a profile
    /// that has none.
    pub max_jerk: f64,
    /// Maximum rate the turn may slow at (rad/s²), as a payload limits it — the
    /// battery leaves it open, as it does angular deceleration. With
    /// [`max_angular_accel`](Self::max_angular_accel) it bounds how fast the turn
    /// changes either way.
    pub max_angular_decel: f64,
}

impl MotionEnvelope {
    /// No restriction: the identity element for [`min`](Self::min).
    ///
    /// Uses `INFINITY` for acceleration caps so `min`-composition leaves
    /// a narrower envelope unchanged, and `1.0` for the velocity factor.
    pub const UNRESTRICTED: Self = Self {
        max_linear_accel: f64::INFINITY,
        max_angular_accel: f64::INFINITY,
        max_regen_accel: f64::INFINITY,
        velocity_factor: 1.0,
        max_lateral_accel: f64::INFINITY,
        max_speed: f64::INFINITY,
        max_decel: f64::INFINITY,
        max_jerk: f64::INFINITY,
        max_angular_decel: f64::INFINITY,
    };

    /// Full-stop sentinel — traction/velocity zeroed, but `max_regen_accel`
    /// stays `INFINITY`: stopping must never be regen-bounded (the mechanical
    /// brake provides the stopping force). See [`max_regen_accel`](Self::max_regen_accel).
    pub const FULL_STOP: Self = Self {
        max_linear_accel: 0.0,
        max_angular_accel: 0.0,
        max_regen_accel: f64::INFINITY,
        velocity_factor: 0.0,
        max_lateral_accel: f64::INFINITY,
        max_speed: f64::INFINITY,
        max_decel: f64::INFINITY,
        max_jerk: f64::INFINITY,
        max_angular_decel: f64::INFINITY,
    };

    /// Constructs an envelope with **unrestricted** regen (deceleration not
    /// gated by the pack). Use [`new_with_regen`](Self::new_with_regen) to also
    /// bound regen braking. The caller supplies non-negative, non-NaN values;
    /// `VelocityShaper` defends against misconfigured values at apply time.
    #[must_use]
    pub const fn new(max_linear_accel: f64, max_angular_accel: f64, velocity_factor: f64) -> Self {
        Self {
            max_linear_accel,
            max_angular_accel,
            max_regen_accel: f64::INFINITY,
            velocity_factor,
            max_lateral_accel: f64::INFINITY,
            max_speed: f64::INFINITY,
            max_decel: f64::INFINITY,
            max_jerk: f64::INFINITY,
            max_angular_decel: f64::INFINITY,
        }
    }

    /// Construct an envelope that also bounds regenerative (motor-braking)
    /// deceleration — used by the power-envelope monitor when the BMS reports
    /// a charge-current limit (CCL).
    #[must_use]
    pub const fn new_with_regen(
        max_linear_accel: f64,
        max_angular_accel: f64,
        velocity_factor: f64,
        max_regen_accel: f64,
    ) -> Self {
        Self {
            max_linear_accel,
            max_angular_accel,
            max_regen_accel,
            velocity_factor,
            max_lateral_accel: f64::INFINITY,
            max_speed: f64::INFINITY,
            max_decel: f64::INFINITY,
            max_jerk: f64::INFINITY,
            max_angular_decel: f64::INFINITY,
        }
    }

    /// This envelope with curves driven at no more than `max_lateral_accel`
    /// (m/s²) of lateral acceleration.
    #[must_use]
    pub const fn with_lateral_accel(mut self, max_lateral_accel: f64) -> Self {
        self.max_lateral_accel = max_lateral_accel;
        self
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
            max_regen_accel: safe_min(self.max_regen_accel, other.max_regen_accel),
            velocity_factor: safe_min(self.velocity_factor, other.velocity_factor).min(1.0),
            max_lateral_accel: safe_min(self.max_lateral_accel, other.max_lateral_accel),
            max_speed: safe_min(self.max_speed, other.max_speed),
            max_decel: safe_min(self.max_decel, other.max_decel),
            max_jerk: safe_min(self.max_jerk, other.max_jerk),
            max_angular_decel: safe_min(self.max_angular_decel, other.max_angular_decel),
        }
    }

    /// `true` when traction and velocity indicate a full stop.
    ///
    /// `max_regen_accel` is intentionally **not** part of this predicate: it
    /// is a braking cap, not a motion-enabling field, and is `INFINITY` even
    /// in [`FULL_STOP`](Self::FULL_STOP) (stopping is never regen-bounded).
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

    // ── Regen ─────────────────────────────────────────────────────────

    #[test]
    fn new_leaves_regen_unrestricted() {
        // A 3-arg envelope does not gate deceleration.
        let e = MotionEnvelope::new(1.5, 0.8, 0.6);
        assert!(e.max_regen_accel.is_sign_positive() && e.max_regen_accel.is_infinite());
    }

    #[test]
    fn new_with_regen_sets_the_regen_cap() {
        let e = MotionEnvelope::new_with_regen(1.5, 0.8, 0.6, 0.4);
        assert!((e.max_regen_accel - 0.4).abs() < 1e-12);
        assert!((e.max_linear_accel - 1.5).abs() < 1e-12);
    }

    #[test]
    fn full_stop_keeps_regen_unrestricted_so_braking_is_never_gated() {
        // Critical safety contract: a robot must always be able to stop, so
        // FULL_STOP must NOT zero the regen cap (the mechanical brake serves
        // the stop, regardless of pack charge acceptance).
        let regen = MotionEnvelope::FULL_STOP.max_regen_accel;
        assert!(regen.is_sign_positive() && regen.is_infinite());
        assert!(MotionEnvelope::FULL_STOP.is_full_stop());
    }

    #[test]
    fn min_takes_narrower_regen() {
        let a = MotionEnvelope::new_with_regen(2.0, 1.0, 0.8, 1.2);
        let b = MotionEnvelope::new_with_regen(2.0, 1.0, 0.8, 0.5);
        assert!((a.min(b).max_regen_accel - 0.5).abs() < 1e-12);
    }
}
