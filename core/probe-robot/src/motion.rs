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
/// "Acceleration" = increasing magnitude in the target direction.
/// "Deceleration" = decreasing magnitude or reversing direction.
fn ramp(current: f64, target: f64, accel: f64, decel: f64, dt: f64) -> f64 {
    let error = target - current;
    if error.abs() < 1e-12 {
        return target;
    }

    // Determine if this is acceleration or deceleration.
    // Deceleration: moving toward zero, or reversing.
    // Acceleration: moving away from zero in the target direction.
    let is_decelerating = current.abs() > target.abs()
        || (current.signum() != target.signum() && current.abs() > 1e-9);

    let rate = if is_decelerating { decel } else { accel };
    let max_change = rate * dt;

    if error.abs() <= max_change {
        target
    } else {
        current + error.signum() * max_change
    }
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
            shaper.shape(&target, 0.05);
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
            shaper.shape(&target, 0.05);
            ticks_to_accel += 1;
            if (shaper.current_velocity().linear - 1.0).abs() < TOL {
                break;
            }
        }

        // Decelerate to 0
        let stop = VelocityCommand::ZERO;
        let mut ticks_to_decel = 0;
        for _ in 0..200 {
            shaper.shape(&stop, 0.05);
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
            shaper.shape(&target, 0.05);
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
        shaper.shape(&VelocityCommand::new(1.0, 0.0), 1.0);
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
}
