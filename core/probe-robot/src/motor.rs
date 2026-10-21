use crate::types::{KinematicsModel, VelocityCommand, WheelVelocities};

// ── Steering Servo (PID) ───────────────────────────────────────────

/// Configurable steering readiness thresholds (degrees).
///
/// When the steering angle error exceeds these thresholds, the drive
/// speed is reduced to prevent the robot from moving before the
/// steering is aligned. Derived from field experience: operators
/// commanding forward drive while steering is still misaligned.
#[derive(Debug, Clone, Copy)]
pub struct SteeringReadiness {
    /// Error above this → full stop (factor 0.0). Default: 25°.
    pub stop_deg: f64,
    /// Error above this → creep speed (factor 0.3). Default: 10°.
    pub creep_deg: f64,
    /// Error above this → low speed (factor 0.6). Default: 5°.
    pub slow_deg: f64,
}

impl SteeringReadiness {
    /// The share of the drive speed a wheel `error` (rad) short of its target
    /// angle may drive at.
    #[must_use]
    pub fn factor(&self, error: f64) -> f64 {
        let error_deg = error.abs().to_degrees();
        if error_deg > self.stop_deg {
            0.0
        } else if error_deg > self.creep_deg {
            0.3
        } else if error_deg > self.slow_deg {
            0.6
        } else {
            1.0
        }
    }
}

impl Default for SteeringReadiness {
    fn default() -> Self {
        Self {
            stop_deg: 25.0,
            creep_deg: 10.0,
            slow_deg: 5.0,
        }
    }
}

/// PID-controlled steering servo model for SingleSteer/DoubleSteer.
///
/// Simulates the physical delay of the steering motor reaching its
/// target angle. In production, this maps to the real servo feedback.
///
/// **Cable-wrap protection:** the steering angle is hard-clamped to
/// `[-max_angle, +max_angle]` to prevent continuous rotation that
/// would damage internal cables. Default: ±98° (1.71 rad).
#[derive(Debug, Clone)]
pub struct SteeringServo {
    /// Current actual steering angle (radians).
    pub current_angle: f64,
    /// PID proportional gain.
    pub kp: f64,
    /// PID integral gain.
    pub ki: f64,
    /// PID derivative gain.
    pub kd: f64,
    /// Maximum steering angular velocity (rad/s).
    pub max_rate: f64,
    /// Maximum absolute steering angle (radians). Cable-wrap protection.
    /// Default: 98° (1.71 rad) — the double-steer cable-wrap limit.
    pub max_angle: f64,
    /// Readiness thresholds for drive speed limiting.
    pub readiness: SteeringReadiness,
    /// Accumulated integral error.
    integral: f64,
    /// Previous error for derivative term.
    prev_error: f64,
}

impl SteeringServo {
    /// Create with field-tuned default gains.
    #[must_use]
    pub fn new() -> Self {
        Self {
            current_angle: 0.0,
            kp: 15.0,
            ki: 0.1,
            kd: 0.1,
            max_rate: 2.0,
            max_angle: 98.0_f64.to_radians(), // ±98° cable-wrap limit
            readiness: SteeringReadiness::default(),
            integral: 0.0,
            prev_error: 0.0,
        }
    }

    /// Update the servo toward `target_angle` over `dt` seconds.
    ///
    /// The target is first clamped to `[-max_angle, max_angle]` to
    /// prevent cable damage, then PID drives the servo toward it.
    /// Returns the new actual angle.
    pub fn update(&mut self, target_angle: f64, dt: f64) -> f64 {
        if dt <= 0.0 {
            return self.current_angle;
        }

        // Cable-wrap protection: clamp target to safe range.
        let safe_target = target_angle.clamp(-self.max_angle, self.max_angle);

        let error = safe_target - self.current_angle;
        self.integral += error * dt;
        // Anti-windup: clamp integral to prevent accumulation during saturation.
        // Limit is derived from max_angle / ki to bound the integral contribution
        // to at most the full output range.
        let integral_limit = self.max_angle / self.ki.max(1e-6);
        self.integral = self.integral.clamp(-integral_limit, integral_limit);
        let derivative = (error - self.prev_error) / dt;
        self.prev_error = error;

        let output = self.kp * error + self.ki * self.integral + self.kd * derivative;
        let rate = output.clamp(-self.max_rate, self.max_rate);
        self.current_angle += rate * dt;

        // Hard clamp: never exceed mechanical limits.
        self.current_angle = self.current_angle.clamp(-self.max_angle, self.max_angle);

        self.current_angle
    }

    /// Steering readiness factor based on the angle error.
    ///
    /// 3-stage deceleration from field experience:
    /// - error > `stop_deg`  → factor 0.0 (don't move, wait for steering)
    /// - error > `creep_deg` → factor 0.3 (creep only)
    /// - error > `slow_deg`  → factor 0.6 (low speed)
    /// - error ≤ `slow_deg`  → factor 1.0 (full speed)
    #[must_use]
    pub fn readiness_factor(&self, target_angle: f64) -> f64 {
        // Clamp target to mechanical limits — match update() behavior.
        let safe_target = target_angle.clamp(-self.max_angle, self.max_angle);
        self.readiness.factor(safe_target - self.current_angle)
    }

    /// Smooth (linearly interpolated) steering readiness factor.
    ///
    /// Unlike `readiness_factor` which uses discrete steps, this produces
    /// continuous output that avoids velocity jumps at threshold boundaries.
    /// Range: 0.0 (stop) → 1.0 (full speed).
    #[must_use]
    pub fn smooth_readiness_factor(&self, target_angle: f64) -> f64 {
        let safe_target = target_angle.clamp(-self.max_angle, self.max_angle);
        let error_deg = (safe_target - self.current_angle).abs().to_degrees();
        let r = &self.readiness;
        if error_deg >= r.stop_deg {
            0.0
        } else if error_deg <= r.slow_deg {
            1.0
        } else {
            // Linear interpolation: stop_deg → 0.0, slow_deg → 1.0
            1.0 - (error_deg - r.slow_deg) / (r.stop_deg - r.slow_deg)
        }
    }

    /// Whether the steering is currently at its mechanical limit.
    #[must_use]
    pub fn is_at_limit(&self) -> bool {
        (self.current_angle.abs() - self.max_angle).abs() < 1e-6
    }

    /// Margin remaining before hitting the cable-wrap limit (radians).
    /// Returns 0.0 if already at limit.
    #[must_use]
    pub fn angle_margin(&self) -> f64 {
        (self.max_angle - self.current_angle.abs()).max(0.0)
    }

    /// Reset servo state to a known angle.
    pub fn reset(&mut self, angle: f64) {
        self.current_angle = angle.clamp(-self.max_angle, self.max_angle);
        self.integral = 0.0;
        self.prev_error = 0.0;
    }
}

impl Default for SteeringServo {
    fn default() -> Self {
        Self::new()
    }
}

/// Compute steering angle and drive speed for a single steered axle
/// given its velocity components (vx, vy) in the robot frame.
///
/// Returns `(steering_angle, drive_speed)`.
/// - Steering angle = atan2(vy, vx), kept in [-π/2, π/2] by flipping
///   the drive speed sign when needed (reverse driving).
/// - Drive speed = magnitude with correct forward/reverse sign.
fn axle_ik(vx: f64, vy: f64) -> (f64, f64) {
    let speed_sq = vx * vx + vy * vy;
    if speed_sq < 1e-18 {
        return (0.0, 0.0);
    }

    let raw_angle = vy.atan2(vx);

    // Keep steering in [-π/2, π/2] — if the angle is outside,
    // the axle drives in reverse.
    if raw_angle.abs() <= std::f64::consts::FRAC_PI_2 {
        (raw_angle, speed_sq.sqrt())
    } else {
        // Flip: steer the opposite way, drive in reverse
        let flipped = if raw_angle > 0.0 {
            raw_angle - std::f64::consts::PI
        } else {
            raw_angle + std::f64::consts::PI
        };
        (flipped, -speed_sq.sqrt())
    }
}

/// Motor controller — translates `VelocityCommand` to wheel-level velocities
/// using the configured kinematics model.
#[derive(Debug, Clone, Copy)]
pub struct MotorController {
    model: KinematicsModel,
    /// Wheelbase width in meters (distance between left and right wheels).
    pub wheelbase: f64,
    /// Maximum linear velocity (m/s).
    pub max_linear: f64,
    /// Maximum angular velocity (rad/s).
    pub max_angular: f64,
    /// `SingleSteer` eccentric offset (meters). 0.0 for ideal bicycle model.
    pub eccentric_offset: f64,
    /// Farthest the `SingleSteer` wheel steers either way (rad): the model's
    /// mechanical limit. At `π/2` or more the robot turns on the spot about its
    /// fixed axle.
    pub max_steer_angle: f64,
}

/// The steering limit of a single-steer model that names none, rad.
pub const DEFAULT_MAX_STEER_RAD: f64 = std::f64::consts::FRAC_PI_4;

impl MotorController {
    #[must_use]
    pub fn new(model: KinematicsModel, wheelbase: f64) -> Self {
        Self {
            model,
            wheelbase,
            max_linear: 1.5,
            max_angular: 1.0,
            eccentric_offset: 0.0,
            max_steer_angle: DEFAULT_MAX_STEER_RAD,
        }
    }

    /// Current kinematics model.
    #[must_use]
    pub fn model(&self) -> KinematicsModel {
        self.model
    }

    /// Clamp velocity command to limits and compute wheel velocities.
    #[must_use]
    pub fn compute(&self, cmd: &VelocityCommand) -> WheelVelocities {
        let clamped = VelocityCommand::new_3axis(
            cmd.linear.clamp(-self.max_linear, self.max_linear),
            cmd.lateral.clamp(-self.max_linear, self.max_linear),
            cmd.angular.clamp(-self.max_angular, self.max_angular),
        );

        match self.model {
            KinematicsModel::Differential => self.compute_differential(&clamped),
            KinematicsModel::SingleSteer => self.compute_single_steer(&clamped),
            KinematicsModel::Mecanum => self.compute_mecanum(&clamped),
            KinematicsModel::DoubleSteer => self.compute_double_steer(&clamped),
        }
    }

    /// Emergency stop: zero all wheel velocities.
    #[must_use]
    pub fn stop(&self) -> WheelVelocities {
        self.compute(&VelocityCommand::ZERO)
    }

    // ── Kinematics implementations ──────────────────────────────────

    /// Differential drive: `v_left = linear - angular * wheelbase / 2`
    fn compute_differential(&self, cmd: &VelocityCommand) -> WheelVelocities {
        let half_wb = self.wheelbase / 2.0;
        WheelVelocities::Differential {
            left: cmd.linear - cmd.angular * half_wb,
            right: cmd.linear + cmd.angular * half_wb,
        }
    }

    /// Single-steer (bicycle model) with eccentric offset compensation.
    ///
    /// Solves the rolling equations of [`SingleSteerFK`](crate::kinematics::SingleSteerFK)
    /// for the wheel. With `u = s − ω·e` they read `u·sin δ = ω·L` and
    /// `u·cos δ = vx`, so `δ = atan(ω·L / vx)`, `u = vx / cos δ` and
    /// `s = u + ω·e`. Driving backwards keeps the wheel within ±90° and turns
    /// its speed negative.
    ///
    /// Past the model's steering limit the wheel stops at it and keeps the
    /// linear speed: the robot turns no tighter than it can.
    fn compute_single_steer(&self, cmd: &VelocityCommand) -> WheelVelocities {
        let vx = cmd.linear;
        let omega = cmd.angular;
        let offset = self.eccentric_offset;
        let limit = self.max_steer_angle.max(0.0);

        // A turn on the spot: the wheel across the robot, about the fixed axle's
        // centre, where it steers that far; nothing where it does not.
        if vx.abs() <= 1e-9 {
            if omega.abs() > 1e-9 && limit >= std::f64::consts::FRAC_PI_2 - 1e-9 {
                return WheelVelocities::SingleSteer {
                    steering_angle: std::f64::consts::FRAC_PI_2.copysign(omega),
                    drive_speed: omega.abs().mul_add(self.wheelbase, omega * offset),
                };
            }
            return WheelVelocities::SingleSteer {
                steering_angle: 0.0,
                drive_speed: 0.0,
            };
        }

        let steering_angle = (omega * self.wheelbase / vx).atan().clamp(-limit, limit);
        let (sin_d, cos_d) = steering_angle.sin_cos();
        // `u` along the wheel's heading; the turn it gives, which is the asked one
        // unless the wheel stopped at its limit.
        let along = vx / cos_d;
        let turn = along * sin_d / self.wheelbase;

        WheelVelocities::SingleSteer {
            steering_angle,
            drive_speed: turn.mul_add(offset, along),
        }
    }

    /// Double-steer (quad): ICC-based inverse kinematics for all 6 drive modes.
    ///
    /// Given `(vx, vy, ω)`, computes steering angles and drive speeds for
    /// front and rear axles. The mode is automatically determined:
    /// - `vx ≈ 0, vy ≈ 0, ω ≠ 0` → `PivotTurn`
    /// - `vy ≠ 0, ω ≈ 0`           → `CrabSteer`
    /// - `ω ≠ 0, vx ≠ 0`           → `CounterSteer` (general curved)
    /// - `ω ≈ 0, vy ≈ 0`           → Straight
    ///
    /// Assumes symmetric geometry: front/rear offsets = wheelbase / 2.
    fn compute_double_steer(&self, cmd: &VelocityCommand) -> WheelVelocities {
        let half_wb = self.wheelbase / 2.0;
        let vx = cmd.linear;
        let vy = cmd.lateral;
        let omega = cmd.angular;

        // Front axle velocity in robot frame:
        //   (vx, vy + ω · L_f)  where L_f = wheelbase/2
        // Rear axle velocity:
        //   (vx, vy - ω · L_r)  where L_r = wheelbase/2
        let vy_front = vy + omega * half_wb;
        let vy_rear = vy - omega * half_wb;

        let (front_steering, front_drive) = axle_ik(vx, vy_front);
        let (rear_steering, rear_drive) = axle_ik(vx, vy_rear);

        WheelVelocities::DoubleSteer {
            front_steering,
            rear_steering,
            front_drive,
            rear_drive,
        }
    }

    /// Mecanum (omnidirectional): full 3-axis (vx, vy, ω) support.
    ///
    /// Assumes **X-configuration** rollers (rollers form an X pattern
    /// when viewed from above). O-configuration would negate `vy` terms.
    ///
    /// Uses `wheelbase` (≈ lx+ly for square chassis) as the omega coefficient
    /// so that `FK(IK(cmd)) == cmd`.
    fn compute_mecanum(&self, cmd: &VelocityCommand) -> WheelVelocities {
        // Standard Mecanum inverse kinematics (45° roller angle, X-config):
        // FL = vx - vy - (lx+ly)·ω
        // FR = vx + vy + (lx+ly)·ω
        // RL = vx + vy - (lx+ly)·ω
        // RR = vx - vy + (lx+ly)·ω
        let vx = cmd.linear;
        let vy = cmd.lateral;
        let w = cmd.angular * self.wheelbase;
        WheelVelocities::Mecanum {
            front_left: vx - vy - w,
            front_right: vx + vy + w,
            rear_left: vx + vy - w,
            rear_right: vx - vy + w,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};

    use super::*;

    // ── Differential ────────────────────────────────────────────────

    #[test]
    fn differential_straight() {
        let mc = MotorController::new(KinematicsModel::Differential, 0.5);
        let wv = mc.compute(&VelocityCommand::new(1.0, 0.0));
        match wv {
            WheelVelocities::Differential { left, right } => {
                assert!((left - 1.0).abs() < 1e-10);
                assert!((right - 1.0).abs() < 1e-10);
            }
            _ => panic!("expected Differential"),
        }
    }

    #[test]
    fn differential_turn_in_place() {
        let mc = MotorController::new(KinematicsModel::Differential, 0.5);
        let wv = mc.compute(&VelocityCommand::new(0.0, 1.0));
        match wv {
            WheelVelocities::Differential { left, right } => {
                // left = 0 - 1.0 * 0.25 = -0.25, right = 0 + 1.0 * 0.25 = 0.25
                assert!((left - (-0.25)).abs() < 1e-10);
                assert!((right - 0.25).abs() < 1e-10);
            }
            _ => panic!("expected Differential"),
        }
    }

    #[test]
    fn differential_stop() {
        let mc = MotorController::new(KinematicsModel::Differential, 0.5);
        let wv = mc.stop();
        match wv {
            WheelVelocities::Differential { left, right } => {
                assert!(left.abs() < 1e-10);
                assert!(right.abs() < 1e-10);
            }
            _ => panic!("expected Differential"),
        }
    }

    // ── SingleSteer ─────────────────────────────────────────────────

    #[test]
    fn single_steer_straight() {
        let mc = MotorController::new(KinematicsModel::SingleSteer, 1.0);
        let wv = mc.compute(&VelocityCommand::new(1.0, 0.0));
        match wv {
            WheelVelocities::SingleSteer {
                steering_angle,
                drive_speed,
            } => {
                assert!(steering_angle.abs() < 1e-10);
                assert!((drive_speed - 1.0).abs() < 1e-10);
            }
            _ => panic!("expected SingleSteer"),
        }
    }

    #[test]
    fn single_steer_turning() {
        let mc = MotorController::new(KinematicsModel::SingleSteer, 1.0);
        let wv = mc.compute(&VelocityCommand::new(1.0, 0.5));
        match wv {
            WheelVelocities::SingleSteer {
                steering_angle,
                drive_speed,
            } => {
                // δ = atan(ω·L/v) = atan(0.5)
                let expected_angle = (0.5_f64).atan();
                assert!((steering_angle - expected_angle).abs() < 1e-10);
                // drive_speed = v / cos(δ) — wheel speed, not robot vx
                let expected_speed = 1.0 / expected_angle.cos();
                assert!(
                    (drive_speed - expected_speed).abs() < 1e-10,
                    "drive_speed: {drive_speed} vs {expected_speed}",
                );
            }
            _ => panic!("expected SingleSteer"),
        }
    }

    // ── DoubleSteer ──────────────────────────────────────────────────

    #[test]
    fn double_steer_straight() {
        let mc = MotorController::new(KinematicsModel::DoubleSteer, 1.0);
        let wv = mc.compute(&VelocityCommand::new(1.0, 0.0));
        match wv {
            WheelVelocities::DoubleSteer {
                front_steering,
                rear_steering,
                front_drive,
                rear_drive,
            } => {
                assert!(front_steering.abs() < 1e-10);
                assert!(rear_steering.abs() < 1e-10);
                assert!((front_drive - 1.0).abs() < 1e-10);
                assert!((rear_drive - 1.0).abs() < 1e-10);
            }
            _ => panic!("expected DoubleSteer"),
        }
    }

    #[test]
    fn double_steer_turning() {
        // vx=1.0, vy=0, ω=0.5, wheelbase=1.0 (half_wb = 0.5)
        // vy_front = 0 + 0.5*0.5 = 0.25
        // vy_rear  = 0 - 0.5*0.5 = -0.25
        // front: atan2(0.25, 1.0), sqrt(1.0 + 0.0625)
        // rear:  atan2(-0.25, 1.0), sqrt(1.0 + 0.0625)
        let mc = MotorController::new(KinematicsModel::DoubleSteer, 1.0);
        let wv = mc.compute(&VelocityCommand::new(1.0, 0.5));
        match wv {
            WheelVelocities::DoubleSteer {
                front_steering,
                rear_steering,
                front_drive,
                rear_drive,
            } => {
                let expected_angle = (0.25_f64).atan2(1.0);
                assert!((front_steering - expected_angle).abs() < 1e-10);
                assert!((rear_steering - (-expected_angle)).abs() < 1e-10);
                let expected_speed = (1.0_f64 + 0.0625).sqrt();
                assert!((front_drive - expected_speed).abs() < 1e-10);
                assert!((rear_drive - expected_speed).abs() < 1e-10);
            }
            _ => panic!("expected DoubleSteer"),
        }
    }

    #[test]
    fn double_steer_opposite_steering() {
        // Pure turn: front and rear steer in opposite directions (symmetric)
        let mc = MotorController::new(KinematicsModel::DoubleSteer, 1.0);
        let wv = mc.compute(&VelocityCommand::new(1.0, 1.0));
        match wv {
            WheelVelocities::DoubleSteer {
                front_steering,
                rear_steering,
                ..
            } => {
                assert!(front_steering > 0.0, "front should steer positive");
                assert!(rear_steering < 0.0, "rear should steer negative");
                assert!(
                    (front_steering + rear_steering).abs() < 1e-10,
                    "symmetric: front and rear should be equal magnitude",
                );
            }
            _ => panic!("expected DoubleSteer"),
        }
    }

    #[test]
    fn double_steer_pivot_turn() {
        // vx=0, vy=0, ω=1.0, wheelbase=1.0
        // vy_front = 0 + 1.0*0.5 = 0.5 → axle_ik(0, 0.5) = (π/2, 0.5)
        // vy_rear  = 0 - 1.0*0.5 = -0.5 → axle_ik(0, -0.5) = (-π/2, 0.5)
        let mc = MotorController::new(KinematicsModel::DoubleSteer, 1.0);
        let wv = mc.compute(&VelocityCommand::new(0.0, 1.0));
        match wv {
            WheelVelocities::DoubleSteer {
                front_steering,
                rear_steering,
                front_drive,
                rear_drive,
            } => {
                assert!(
                    (front_steering - std::f64::consts::FRAC_PI_2).abs() < 1e-10,
                    "front should steer +90°, got {front_steering}",
                );
                assert!(
                    (rear_steering - (-std::f64::consts::FRAC_PI_2)).abs() < 1e-10,
                    "rear should steer -90°, got {rear_steering}",
                );
                assert!((front_drive - 0.5).abs() < 1e-10);
                assert!((rear_drive - 0.5).abs() < 1e-10);
            }
            _ => panic!("expected DoubleSteer"),
        }
    }

    #[test]
    fn double_steer_crab_steer() {
        // vx=1.0, vy=0.5, ω=0 → crab: both axles steer same direction
        let mc = MotorController::new(KinematicsModel::DoubleSteer, 1.0);
        let wv = mc.compute(&VelocityCommand::new_3axis(1.0, 0.5, 0.0));
        match wv {
            WheelVelocities::DoubleSteer {
                front_steering,
                rear_steering,
                ..
            } => {
                // Both axles have same vy (0.5), same vx (1.0)
                let expected_angle = (0.5_f64).atan2(1.0);
                assert!(
                    (front_steering - expected_angle).abs() < 1e-10,
                    "crab front={front_steering}",
                );
                assert!(
                    (rear_steering - expected_angle).abs() < 1e-10,
                    "crab rear={rear_steering} (should equal front)",
                );
            }
            _ => panic!("expected DoubleSteer"),
        }
    }

    // ── Mecanum ─────────────────────────────────────────────────────

    #[test]
    fn mecanum_straight() {
        let mc = MotorController::new(KinematicsModel::Mecanum, 0.5);
        let wv = mc.compute(&VelocityCommand::new(1.0, 0.0));
        match wv {
            WheelVelocities::Mecanum {
                front_left,
                front_right,
                rear_left,
                rear_right,
            } => {
                assert!((front_left - 1.0).abs() < 1e-10);
                assert!((front_right - 1.0).abs() < 1e-10);
                assert!((rear_left - 1.0).abs() < 1e-10);
                assert!((rear_right - 1.0).abs() < 1e-10);
            }
            _ => panic!("expected Mecanum"),
        }
    }

    // ── Clamping ────────────────────────────────────────────────────

    #[test]
    fn velocity_clamped() {
        let mc = MotorController::new(KinematicsModel::Differential, 0.5);
        // Exceeding max linear (1.5)
        let wv = mc.compute(&VelocityCommand::new(10.0, 0.0));
        match wv {
            WheelVelocities::Differential { left, right } => {
                assert!((left - 1.5).abs() < 1e-10);
                assert!((right - 1.5).abs() < 1e-10);
            }
            _ => panic!("expected Differential"),
        }
    }

    // ── SteeringServo — cable-wrap & readiness ──────────

    #[test]
    fn servo_cable_wrap_clamps_angle() {
        let mut servo = SteeringServo::new();
        // Default max_angle = 98° ≈ 1.71 rad.
        // Try to steer to 180° — should clamp.
        let target = std::f64::consts::PI; // 180°
        for _ in 0..200 {
            servo.update(target, 0.02);
        }
        assert!(
            servo.current_angle <= servo.max_angle + 1e-6,
            "should be clamped to ±98°, got {:.1}°",
            servo.current_angle.to_degrees(),
        );
        assert!(servo.is_at_limit(), "should be at limit");
    }

    #[test]
    fn servo_cable_wrap_negative_direction() {
        let mut servo = SteeringServo::new();
        let target = -std::f64::consts::PI; // -180°
        for _ in 0..200 {
            servo.update(target, 0.02);
        }
        assert!(
            servo.current_angle >= -servo.max_angle - 1e-6,
            "should be clamped to -98°, got {:.1}°",
            servo.current_angle.to_degrees(),
        );
    }

    #[test]
    fn servo_within_range_not_clamped() {
        let mut servo = SteeringServo::new();
        let target = 45.0_f64.to_radians(); // 45° — well within 98°
        for _ in 0..200 {
            servo.update(target, 0.02);
        }
        assert!(
            (servo.current_angle - target).abs() < 0.01,
            "should reach 45°, got {:.1}°",
            servo.current_angle.to_degrees(),
        );
        assert!(!servo.is_at_limit());
    }

    #[test]
    fn servo_angle_margin() {
        let servo = SteeringServo::new();
        // At 0°, margin = 98°
        let margin_deg = servo.angle_margin().to_degrees();
        assert!(
            (margin_deg - 98.0).abs() < 0.1,
            "margin should be ~98°, got {margin_deg:.1}°",
        );
    }

    #[test]
    fn servo_custom_max_angle() {
        let mut servo = SteeringServo::new();
        servo.max_angle = 45.0_f64.to_radians(); // Tighter limit
        for _ in 0..200 {
            servo.update(90.0_f64.to_radians(), 0.02);
        }
        assert!(
            servo.current_angle <= 45.0_f64.to_radians() + 1e-6,
            "custom max should clamp at 45°, got {:.1}°",
            servo.current_angle.to_degrees(),
        );
    }

    // RATIONALE: `readiness_factor` is a stepwise function returning
    //            discrete literal factors (`0.0`, `0.3`, `0.6`, `1.0`);
    //            sentinels must be asserted bit-exact to detect drift.
    #[allow(clippy::float_cmp)]
    #[test]
    fn readiness_3stage_default() {
        let servo = SteeringServo::new();
        // error > 25° → 0.0
        assert_eq!(servo.readiness_factor(30.0_f64.to_radians()), 0.0);
        // error > 10° → 0.3
        assert_eq!(servo.readiness_factor(15.0_f64.to_radians()), 0.3);
        // error > 5° → 0.6
        assert_eq!(servo.readiness_factor(7.0_f64.to_radians()), 0.6);
        // error ≤ 5° → 1.0
        assert_eq!(servo.readiness_factor(3.0_f64.to_radians()), 1.0);
        // exact 0 → 1.0
        assert_eq!(servo.readiness_factor(0.0), 1.0);
    }

    // RATIONALE: same stepwise sentinel contract with custom thresholds.
    #[allow(clippy::float_cmp)]
    #[test]
    fn readiness_custom_thresholds() {
        let mut servo = SteeringServo::new();
        servo.readiness = SteeringReadiness {
            stop_deg: 30.0,
            creep_deg: 15.0,
            slow_deg: 8.0,
        };
        // error = 20° → between creep(15) and stop(30) → 0.3
        assert_eq!(servo.readiness_factor(20.0_f64.to_radians()), 0.3);
        // error = 10° → between slow(8) and creep(15) → 0.6
        assert_eq!(servo.readiness_factor(10.0_f64.to_radians()), 0.6);
    }

    // RATIONALE: misalignment block returns literal `0.0` sentinel.
    #[allow(clippy::float_cmp)]
    #[test]
    fn readiness_blocks_drive_when_misaligned() {
        // Scenario: steering at 0°, trying to drive with target angle 40°.
        // readiness_factor should be 0.0 — robot must NOT move.
        let servo = SteeringServo::new();
        let factor = servo.readiness_factor(40.0_f64.to_radians());
        assert_eq!(factor, 0.0, "must not drive with 40° misalignment");
    }

    #[test]
    fn servo_reset_clamps_to_max() {
        let mut servo = SteeringServo::new();
        servo.reset(std::f64::consts::PI); // 180° > max 98°
        assert!(
            servo.current_angle <= servo.max_angle + 1e-6,
            "reset should clamp, got {:.1}°",
            servo.current_angle.to_degrees(),
        );
    }

    // ── axle_ik boundary continuity test ────────────────────

    #[test]
    fn axle_ik_boundary_continuity() {
        // vx near zero, vy positive: angle should be near ±π/2
        // At the π/2 boundary, sign flip of drive_speed is expected (reverse).
        // Verify that the angle stays within [-π/2, π/2] and speed magnitude is correct.
        use super::axle_ik;

        // vx = +ε, vy > 0 → angle just under π/2, forward
        let (angle_pos, speed_pos) = axle_ik(1e-6, 1.0);
        // vx = -ε, vy > 0 → angle just over π/2 → flipped to reverse
        let (angle_neg, speed_neg) = axle_ik(-1e-6, 1.0);

        // Both angles must stay within [-π/2, π/2] (steering constraint).
        assert!(angle_pos.abs() <= std::f64::consts::FRAC_PI_2 + 1e-6);
        assert!(angle_neg.abs() <= std::f64::consts::FRAC_PI_2 + 1e-6);
        // Speed magnitude should be ~1.0 for both.
        assert!((speed_pos.abs() - 1.0).abs() < 0.01, "got {speed_pos}");
        assert!((speed_neg.abs() - 1.0).abs() < 0.01, "got {speed_neg}");
    }

    // ── Eccentric offset IK roundtrip tests ─────────────

    /// With an eccentric offset the wheel the IK gives rolls without slip, and the
    /// FK reads the asked motion back from it, driving forwards or backwards,
    /// turning either way, the contact point on either side of the steering axis.
    ///
    /// The rolling check does not go through the FK: it takes the body's velocity
    /// at the contact point straight from the geometry, so an IK and an FK that
    /// agreed on the same wrong geometry would still fail it.
    #[test]
    fn an_eccentric_wheel_rolls_without_slip_and_reads_back_the_asked_motion() {
        use crate::kinematics::{ForwardKinematics, SingleSteerFK};

        let wheelbase = 1.0;
        for offset in [0.0, 0.1, -0.1, 0.25] {
            let mut motor = MotorController::new(KinematicsModel::SingleSteer, wheelbase);
            motor.eccentric_offset = offset;
            let fk = SingleSteerFK::with_offset(wheelbase, offset);
            for (vx, omega) in [
                (1.0, 0.5),
                (1.0, -0.5),
                (-1.0, 0.5),
                (-1.0, -0.5),
                (0.5, 0.2),
                (0.3, 0.0),
            ] {
                let wheels = motor.compute(&VelocityCommand::new(vx, omega));
                let WheelVelocities::SingleSteer {
                    steering_angle,
                    drive_speed,
                } = wheels
                else {
                    panic!("single steer");
                };
                assert!(
                    steering_angle.abs() <= FRAC_PI_4 + 1e-12,
                    "{steering_angle}"
                );

                let (sin_d, cos_d) = steering_angle.sin_cos();
                let contact = (offset.mul_add(sin_d, wheelbase), -offset * cos_d);
                let at_contact = (vx - omega * contact.1, omega * contact.0);
                let case = format!("e={offset} cmd=({vx}, {omega}) wheels={wheels:?}");
                assert!(
                    (at_contact.0 - drive_speed * cos_d).abs() < 1e-12
                        && (at_contact.1 - drive_speed * sin_d).abs() < 1e-12,
                    "the wheel slips: {case} contact velocity {at_contact:?}"
                );

                let back = fk.forward(&wheels);
                assert!((back.vx - vx).abs() < 1e-12, "{case} -> {back:?}");
                assert!((back.omega - omega).abs() < 1e-12, "{case} -> {back:?}");
            }
        }
    }

    /// A wheel with an eccentric offset that steers across turns the robot on the
    /// spot at the asked rate either way.
    #[test]
    fn an_eccentric_wheel_across_turns_on_the_spot_at_the_asked_rate() {
        use crate::kinematics::{ForwardKinematics, SingleSteerFK};

        for offset in [0.1, -0.1] {
            let mut motor = MotorController::new(KinematicsModel::SingleSteer, 1.0);
            motor.eccentric_offset = offset;
            motor.max_steer_angle = FRAC_PI_2;
            let fk = SingleSteerFK::with_offset(1.0, offset);
            for omega in [0.5, -0.5] {
                let turned = fk.forward(&motor.compute(&VelocityCommand::new(0.0, omega)));
                assert!(turned.vx.abs() < 1e-12, "e={offset} {turned:?}");
                assert!(
                    (turned.omega - omega).abs() < 1e-12,
                    "e={offset} {turned:?}"
                );
            }
        }
    }

    #[test]
    fn eccentric_offset_ik_straight_line() {
        // Straight line (omega=0) with eccentric offset should produce δ=0.
        let e = 0.15;
        let wheelbase = 1.0;
        let mut motor = MotorController::new(KinematicsModel::SingleSteer, wheelbase);
        motor.eccentric_offset = e;

        let cmd = VelocityCommand::new(1.0, 0.0);
        let wheels = motor.compute(&cmd);
        match wheels {
            WheelVelocities::SingleSteer {
                steering_angle,
                drive_speed,
            } => {
                assert!(
                    steering_angle.abs() < 1e-6,
                    "straight line should have δ≈0, got {steering_angle}",
                );
                assert!(
                    (drive_speed - 1.0).abs() < 0.01,
                    "drive_speed should be ≈v, got {drive_speed}",
                );
            }
            _ => panic!("expected SingleSteer variant"),
        }
    }

    /// A single-steer wheel never steers past the model's limit: a turn on the
    /// spot is the wheel across about the fixed axle where it steers that far,
    /// and nothing where it does not; a tighter turn than it allows is held to it.
    #[test]
    fn a_single_steer_wheel_keeps_to_its_limit_and_turns_on_the_spot_across() {
        let mut motor = MotorController::new(KinematicsModel::SingleSteer, 1.0);
        let fk = crate::kinematics::SingleSteerFK::ideal(1.0);
        let spot = VelocityCommand::new(0.0, 0.5);
        let still = motor.compute(&spot);
        assert_eq!(
            still,
            WheelVelocities::SingleSteer {
                steering_angle: 0.0,
                drive_speed: 0.0
            },
            "at 45° the robot cannot turn on the spot"
        );
        let WheelVelocities::SingleSteer { steering_angle, .. } =
            motor.compute(&VelocityCommand::new(0.1, 1.0))
        else {
            panic!("single steer");
        };
        assert!(
            (steering_angle - FRAC_PI_4).abs() < 1e-12,
            "{steering_angle}"
        );

        motor.max_steer_angle = FRAC_PI_2;
        let across = motor.compute(&spot);
        let moved = crate::kinematics::ForwardKinematics::forward(&fk, &across);
        assert!(moved.vx.abs() < 1e-9, "{moved:?}");
        assert!((moved.omega - 0.5).abs() < 1e-9, "{moved:?}");
        let back = crate::kinematics::ForwardKinematics::forward(
            &fk,
            &motor.compute(&VelocityCommand::new(0.0, -0.5)),
        );
        assert!((back.omega + 0.5).abs() < 1e-9, "{back:?}");
    }

    /// A turn tighter than an eccentric wheel steers to stops at the limit and keeps
    /// the linear speed, turning at the corner radius.
    #[test]
    fn a_tight_turn_with_an_eccentric_wheel_stops_at_the_limit_and_keeps_the_speed() {
        use crate::kinematics::{ForwardKinematics, SingleSteerFK};

        let wheelbase = 0.8;
        let mut motor = MotorController::new(KinematicsModel::SingleSteer, wheelbase);
        motor.eccentric_offset = 0.2;
        motor.max_steer_angle = 0.35;
        motor.max_angular = 10.0;
        let wheels = motor.compute(&VelocityCommand::new(0.3, 5.0));
        let WheelVelocities::SingleSteer { steering_angle, .. } = wheels else {
            panic!("single steer");
        };
        assert!((steering_angle - 0.35).abs() < 1e-12, "{steering_angle}");
        let moved = SingleSteerFK::with_offset(wheelbase, 0.2).forward(&wheels);
        let radius =
            crate::kinematics::corner_radius(KinematicsModel::SingleSteer, wheelbase, 0.35)
                .unwrap();
        assert!((moved.vx - 0.3).abs() < 1e-12, "{moved:?}");
        assert!(
            (moved.vx / moved.omega - radius).abs() < 1e-9,
            "{moved:?} R={radius}"
        );
    }
}
