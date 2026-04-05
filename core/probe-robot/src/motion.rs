//! Velocity shaping — applies [`DriveProfile`] to smooth commanded
//! velocities with asymmetric acceleration/deceleration.
//!
//! The shaper sits between the planner output and the motor input in the
//! tick pipeline: `planner → VelocityShaper → MotorController`.

use crate::types::{DriveMethod, DriveProfile, VelocityCommand};

/// Shapes velocity commands using a [`DriveProfile`] for the active
/// [`DriveMethod`]. Each tick, the shaper moves the current velocity
/// toward the target using asymmetric accel/decel ramps.
#[derive(Debug)]
pub struct VelocityShaper {
    method: DriveMethod,
    profile: DriveProfile,
    /// Current shaped linear velocity (m/s).
    current_linear: f64,
    /// Current shaped lateral velocity (m/s).
    current_lateral: f64,
    /// Current shaped angular velocity (rad/s).
    current_angular: f64,
}

impl VelocityShaper {
    #[must_use]
    pub fn new(method: DriveMethod) -> Self {
        Self {
            profile: DriveProfile::for_method(method),
            method,
            current_linear: 0.0,
            current_lateral: 0.0,
            current_angular: 0.0,
        }
    }

    /// Current drive method.
    #[must_use]
    pub fn method(&self) -> DriveMethod {
        self.method
    }

    /// Current shaped velocity.
    #[must_use]
    pub fn current_velocity(&self) -> VelocityCommand {
        VelocityCommand::new_3axis(self.current_linear, self.current_lateral, self.current_angular)
    }

    /// Switch drive method and its associated profile.
    pub fn set_method(&mut self, method: DriveMethod) {
        self.method = method;
        self.profile = DriveProfile::for_method(method);
    }

    /// Override the profile (e.g. for custom tuning).
    pub fn set_profile(&mut self, profile: DriveProfile) {
        self.profile = profile;
    }

    /// Shape the target velocity command over `dt` seconds.
    ///
    /// Applies asymmetric acceleration/deceleration ramps per axis,
    /// then clamps to the profile's speed limits.
    ///
    /// Returns the shaped velocity command to send to the motor.
    #[must_use]
    pub fn shape(&mut self, target: &VelocityCommand, dt: f64) -> VelocityCommand {
        if dt <= 0.0 {
            return self.current_velocity();
        }

        self.current_linear = ramp(
            self.current_linear,
            target.linear,
            self.profile.linear_accel,
            self.profile.linear_decel,
            dt,
        );
        self.current_lateral = ramp(
            self.current_lateral,
            target.lateral,
            self.profile.linear_accel,
            self.profile.linear_decel,
            dt,
        );
        self.current_angular = ramp(
            self.current_angular,
            target.angular,
            self.profile.angular_accel,
            self.profile.angular_decel,
            dt,
        );

        // Clamp to profile limits.
        // Min-speed dead zone only applies when target is near zero (stopping).
        // During acceleration, allow speeds below min_speed.
        let lin_min = if target.linear.abs() < 1e-9 { self.profile.min_linear_speed } else { 0.0 };
        let lat_min = if target.lateral.abs() < 1e-9 { self.profile.min_linear_speed } else { 0.0 };
        let ang_min = if target.angular.abs() < 1e-9 { self.profile.min_angular_speed } else { 0.0 };

        self.current_linear = clamp_speed(
            self.current_linear,
            self.profile.max_linear_speed,
            lin_min,
        );
        self.current_lateral = clamp_speed(
            self.current_lateral,
            self.profile.max_linear_speed,
            lat_min,
        );
        self.current_angular = clamp_speed(
            self.current_angular,
            self.profile.max_angular_speed,
            ang_min,
        );

        self.current_velocity()
    }

    /// Immediately stop (e.g. emergency stop). Bypasses ramp.
    pub fn stop(&mut self) {
        self.current_linear = 0.0;
        self.current_lateral = 0.0;
        self.current_angular = 0.0;
    }
}

/// Asymmetric ramp: move `current` toward `target` using different rates
/// for acceleration vs deceleration.
///
/// When `current` and `target` have opposite signs (direction reversal),
/// the function splits the step at zero: decel to 0, then accel from 0.
/// This avoids applying the wrong rate across the zero-crossing.
fn ramp(current: f64, target: f64, accel: f64, decel: f64, dt: f64) -> f64 {
    let error = target - current;
    if error.abs() < 1e-12 {
        return target;
    }

    // Direction reversal: split the tick at zero.
    // Phase 1: decel current → 0, Phase 2: accel 0 → target.
    let reversing = current.abs() > 1e-9
        && target.abs() > 1e-9
        && current.signum() != target.signum();

    if reversing {
        // Phase 1: decelerate toward zero.
        let decel_dist = decel * dt;
        if current.abs() > decel_dist {
            // Didn't reach zero yet — still decelerating.
            return current - current.signum() * decel_dist;
        }
        // Reached zero — spend remaining dt accelerating toward target.
        let dt_remaining = dt - current.abs() / decel;
        let accel_dist = accel * dt_remaining;
        let result = target.signum() * accel_dist;
        return if result.abs() >= target.abs() { target } else { result };
    }

    // Same-sign or one side is near zero: single-phase ramp.
    let is_decelerating = current.abs() > target.abs();
    let rate = if is_decelerating { decel } else { accel };
    let max_change = rate * dt;

    if error.abs() <= max_change {
        target
    } else {
        current + error.signum() * max_change
    }
}

// ── Arrival deceleration ──────────────────────────────────────────────

/// Physics-based arrival speed limit.
///
/// Computes the maximum speed at which the robot can travel and still
/// decelerate to `min_speed` over the remaining `distance`, assuming
/// constant deceleration `decel` (m/s² or rad/s²).
///
/// Derived from the kinematic equation `v² = v₀² + 2·a·s`:
///   `max_speed = sqrt(min_speed² + 2 · decel · effective_dist)`
///
/// Returns `f64::INFINITY` when `distance` is large enough that no
/// limiting is needed (caller should clamp to profile max).
#[must_use]
pub fn arrival_speed_limit(distance: f64, decel: f64, min_speed: f64) -> f64 {
    if distance < 0.0 || decel <= 0.0 {
        return min_speed;
    }
    // The last `min_speed_dist` meters are covered at min_speed,
    // so we only need to decelerate over the portion beyond that.
    // min_speed_dist = min_speed² / (2 · decel)
    let min_speed_dist = if decel > 1e-12 {
        min_speed * min_speed / (2.0 * decel)
    } else {
        0.0
    };

    let effective_dist = distance - min_speed_dist;
    if effective_dist <= 0.0 {
        return min_speed;
    }

    (min_speed * min_speed + 2.0 * decel * effective_dist).sqrt()
}

/// Compute arrival-limited velocity command.
///
/// Caps each axis of `target` so the robot can stop at the goal given
/// `remaining_distance` (m) and `remaining_angle` (rad).
/// Uses the active `DriveProfile`'s deceleration parameters.
#[must_use]
pub fn apply_arrival_limit(
    target: &VelocityCommand,
    remaining_distance: f64,
    remaining_angle: f64,
    profile: &DriveProfile,
) -> VelocityCommand {
    let lin_limit = arrival_speed_limit(
        remaining_distance,
        profile.linear_decel,
        profile.min_linear_speed,
    );
    let ang_limit = arrival_speed_limit(
        remaining_angle.abs(),
        profile.angular_decel,
        profile.min_angular_speed,
    );

    VelocityCommand::new_3axis(
        target.linear.clamp(-lin_limit, lin_limit),
        target.lateral.clamp(-lin_limit, lin_limit),
        target.angular.clamp(-ang_limit, ang_limit),
    )
}

/// Clamp speed: if magnitude is above max, clamp. If magnitude is
/// below min (but non-zero), snap to zero (dead zone).
fn clamp_speed(value: f64, max: f64, min: f64) -> f64 {
    let abs = value.abs();
    if abs < 1e-12 {
        return 0.0;
    }
    if abs < min {
        return 0.0;
    }
    if abs > max {
        return value.signum() * max;
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOL: f64 = 1e-6;

    #[test]
    fn shaper_starts_at_zero() {
        let shaper = VelocityShaper::new(DriveMethod::Straight);
        let v = shaper.current_velocity();
        assert!(v.is_stopped());
    }

    #[test]
    fn ramp_accelerates_gradually() {
        let mut shaper = VelocityShaper::new(DriveMethod::Straight);
        let target = VelocityCommand::new(1.0, 0.0);

        // First tick: should not jump to 1.0 instantly
        let v = shaper.shape(&target, 0.1);
        assert!(v.linear > 0.0, "should start moving");
        assert!(v.linear < 1.0, "should not reach target instantly");
    }

    #[test]
    fn ramp_reaches_target_eventually() {
        let mut shaper = VelocityShaper::new(DriveMethod::Straight);
        let target = VelocityCommand::new(1.0, 0.0);

        // Tick many times
        for _ in 0..100 {
            let _ = shaper.shape(&target, 0.05);
        }
        let v = shaper.current_velocity();
        assert!((v.linear - 1.0).abs() < TOL, "should reach target");
    }

    #[test]
    fn deceleration_faster_than_acceleration() {
        let profile = DriveProfile::for_method(DriveMethod::Straight);
        assert!(
            profile.linear_decel > profile.linear_accel,
            "decel ({}) should be > accel ({})",
            profile.linear_decel,
            profile.linear_accel,
        );
    }

    #[test]
    fn asymmetric_ramp_behavior() {
        let mut shaper = VelocityShaper::new(DriveMethod::Straight);

        // Accelerate to 1.0
        let target = VelocityCommand::new(1.0, 0.0);
        let mut ticks_to_accel = 0;
        for _ in 0..200 {
            let _ = shaper.shape(&target, 0.05);
            ticks_to_accel += 1;
            if (shaper.current_velocity().linear - 1.0).abs() < TOL {
                break;
            }
        }

        // Decelerate to 0
        let stop = VelocityCommand::ZERO;
        let mut ticks_to_decel = 0;
        for _ in 0..200 {
            let _ = shaper.shape(&stop, 0.05);
            ticks_to_decel += 1;
            if shaper.current_velocity().linear.abs() < TOL {
                break;
            }
        }

        assert!(
            ticks_to_decel < ticks_to_accel,
            "decel ({} ticks) should be faster than accel ({} ticks)",
            ticks_to_decel,
            ticks_to_accel,
        );
    }

    #[test]
    fn speed_clamped_to_profile_max() {
        let mut shaper = VelocityShaper::new(DriveMethod::Accurate);
        let target = VelocityCommand::new(10.0, 0.0); // way above max

        for _ in 0..200 {
            let _ = shaper.shape(&target, 0.05);
        }
        let v = shaper.current_velocity();
        assert!(
            v.linear <= 0.3 + TOL,
            "Accurate max is 0.3, got {}",
            v.linear,
        );
    }

    #[test]
    fn min_speed_dead_zone() {
        // Below min_linear_speed → snap to 0
        let result = clamp_speed(0.01, 1.5, 0.05);
        assert_eq!(result, 0.0);
    }

    #[test]
    fn stop_is_immediate() {
        let mut shaper = VelocityShaper::new(DriveMethod::Straight);
        let _ = shaper.shape(&VelocityCommand::new(1.0, 0.0), 1.0);
        assert!(shaper.current_velocity().linear > 0.0);

        shaper.stop();
        assert!(shaper.current_velocity().is_stopped());
    }

    #[test]
    fn switch_method_changes_profile() {
        let mut shaper = VelocityShaper::new(DriveMethod::Straight);
        assert_eq!(shaper.method(), DriveMethod::Straight);

        shaper.set_method(DriveMethod::Accurate);
        assert_eq!(shaper.method(), DriveMethod::Accurate);
    }

    #[test]
    fn lateral_axis_shaped() {
        let mut shaper = VelocityShaper::new(DriveMethod::Straight);
        let target = VelocityCommand::new_3axis(0.0, 1.0, 0.0);

        let v = shaper.shape(&target, 0.1);
        assert!(v.lateral > 0.0, "lateral should ramp up");
        assert!(v.lateral < 1.0, "lateral should not jump");
    }

    #[test]
    fn angular_axis_shaped() {
        let mut shaper = VelocityShaper::new(DriveMethod::AlignAngle);
        let target = VelocityCommand::new(0.0, 0.5);

        let v = shaper.shape(&target, 0.1);
        assert!(v.angular > 0.0, "angular should ramp up");
        assert!(v.angular < 0.5, "angular should not jump");
    }

    // ── Zero-crossing ramp tests (TASK-026) ──────────────────────────

    #[test]
    fn ramp_direction_reversal_uses_decel_then_accel() {
        // Start at +0.5, target -1.0.
        // Should decelerate to 0 first, then accelerate toward -1.0.
        let accel = 0.8;
        let decel = 1.2;
        let dt = 0.05;

        let mut v = 0.5_f64;
        let target = -1.0;

        // First few ticks: should be decelerating (moving toward zero).
        let v1 = ramp(v, target, accel, decel, dt);
        assert!(v1 < v, "should decrease: {} < {}", v1, v);
        assert!(v1 > 0.0, "should not cross zero in one tick from 0.5");

        // Run until we cross zero.
        v = v1;
        for _ in 0..100 {
            let next = ramp(v, target, accel, decel, dt);
            if next < 0.0 {
                // Just crossed zero — the negative portion should use accel rate.
                // The step that crosses zero should be split:
                // Phase 1: decel |v| → 0, Phase 2: accel 0 → negative.
                let decel_time = v.abs() / decel;
                let remaining_dt = dt - decel_time;
                let expected_magnitude = accel * remaining_dt;
                assert!(
                    (next.abs() - expected_magnitude).abs() < TOL,
                    "zero-crossing: expected magnitude {}, got {}",
                    expected_magnitude,
                    next.abs(),
                );
                break;
            }
            v = next;
        }
    }

    #[test]
    fn ramp_reversal_reaches_target() {
        let mut v = 1.0;
        let target = -1.0;

        for _ in 0..500 {
            v = ramp(v, target, 0.8, 1.2, 0.02);
        }
        assert!((v - target).abs() < TOL, "should reach -1.0, got {}", v);
    }

    #[test]
    fn ramp_same_sign_unchanged() {
        // Same sign, acceleration: original behavior preserved.
        let result = ramp(0.5, 1.0, 0.8, 1.2, 0.05);
        // Accel rate: 0.8 * 0.05 = 0.04
        let expected = 0.5 + 0.04;
        assert!((result - expected).abs() < TOL);
    }

    #[test]
    fn ramp_same_sign_decel() {
        // Same sign, deceleration (slowing down).
        let result = ramp(1.0, 0.5, 0.8, 1.2, 0.05);
        // Decel rate: 1.2 * 0.05 = 0.06
        let expected = 1.0 - 0.06;
        assert!((result - expected).abs() < TOL);
    }

    // ── Arrival deceleration tests (TASK-026) ────────────────────────

    #[test]
    fn arrival_limit_far_away_no_restriction() {
        // Far from goal: arrival limit should be very high.
        let limit = arrival_speed_limit(10.0, 1.2, 0.05);
        assert!(limit > 4.0, "far away limit should be high, got {}", limit);
    }

    #[test]
    fn arrival_limit_close_to_goal() {
        // 0.5m away, decel=1.2, min_speed=0.05
        let limit = arrival_speed_limit(0.5, 1.2, 0.05);
        // sqrt(0.05^2 + 2 * 1.2 * (0.5 - 0.05^2/(2*1.2)))
        // ≈ sqrt(0.0025 + 2 * 1.2 * 0.4990) ≈ sqrt(1.2001) ≈ 1.095
        assert!(limit > 0.05, "should be above min_speed");
        assert!(limit < 1.5, "should be capped for 0.5m, got {}", limit);
    }

    #[test]
    fn arrival_limit_at_min_speed_dist() {
        // At exactly min_speed_dist, limit should be min_speed.
        let decel = 1.2;
        let min_speed = 0.1;
        let min_speed_dist = min_speed * min_speed / (2.0 * decel);

        let limit = arrival_speed_limit(min_speed_dist, decel, min_speed);
        assert!(
            (limit - min_speed).abs() < TOL,
            "at min_speed_dist, limit should be min_speed, got {}",
            limit,
        );
    }

    #[test]
    fn arrival_limit_zero_distance() {
        let limit = arrival_speed_limit(0.0, 1.2, 0.05);
        assert!((limit - 0.05).abs() < TOL, "at d=0, should be min_speed");
    }

    #[test]
    fn arrival_limit_negative_distance() {
        let limit = arrival_speed_limit(-1.0, 1.2, 0.05);
        assert!((limit - 0.05).abs() < TOL, "negative d → min_speed");
    }

    #[test]
    fn apply_arrival_limit_caps_linear() {
        let profile = DriveProfile::for_method(DriveMethod::Straight);
        let target = VelocityCommand::new(1.5, 0.0);

        // Close to goal: should cap linear speed.
        let limited = apply_arrival_limit(&target, 0.3, f64::INFINITY, &profile);
        assert!(limited.linear < 1.5, "should be capped, got {}", limited.linear);
        assert!(limited.linear > 0.0, "should still be positive");
    }

    #[test]
    fn apply_arrival_limit_caps_angular() {
        let profile = DriveProfile::for_method(DriveMethod::Straight);
        let target = VelocityCommand::new(0.0, 1.0);

        // Small remaining angle.
        let limited = apply_arrival_limit(&target, f64::INFINITY, 0.1, &profile);
        assert!(limited.angular < 1.0, "angular should be capped, got {}", limited.angular);
    }

    #[test]
    fn apply_arrival_limit_preserves_sign() {
        let profile = DriveProfile::for_method(DriveMethod::Straight);
        let target = VelocityCommand::new(-1.0, -0.5);

        let limited = apply_arrival_limit(&target, 0.3, 0.2, &profile);
        assert!(limited.linear < 0.0, "should preserve negative sign");
        assert!(limited.angular < 0.0, "should preserve negative angular sign");
    }
}
