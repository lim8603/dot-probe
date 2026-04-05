use crate::types::{KinematicsModel, VelocityCommand, WheelVelocities};

// ── Steering Servo (PID) ───────────────────────────────────────────

/// PID-controlled steering servo model for SingleSteer.
///
/// Simulates the physical delay of the steering motor reaching its
/// target angle. In production, this maps to the real servo feedback.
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
    /// Accumulated integral error.
    integral: f64,
    /// Previous error for derivative term.
    prev_error: f64,
}

impl SteeringServo {
    #[must_use]
    pub fn new() -> Self {
        Self {
            current_angle: 0.0,
            kp: 15.0,
            ki: 0.1,
            kd: 0.1,
            max_rate: 2.0, // rad/s — typical steering servo speed
            integral: 0.0,
            prev_error: 0.0,
        }
    }

    /// Update the servo toward `target_angle` over `dt` seconds.
    /// Returns the new actual angle.
    pub fn update(&mut self, target_angle: f64, dt: f64) -> f64 {
        if dt <= 0.0 {
            return self.current_angle;
        }

        let error = target_angle - self.current_angle;
        self.integral += error * dt;
        let derivative = (error - self.prev_error) / dt;
        self.prev_error = error;

        let output = self.kp * error + self.ki * self.integral + self.kd * derivative;
        let rate = output.clamp(-self.max_rate, self.max_rate);
        self.current_angle += rate * dt;
        self.current_angle
    }

    /// Steering readiness factor based on the angle error.
    ///
    /// - error > 25° → factor 0.0 (don't move, wait for steering)
    /// - error > 10° → factor 0.3
    /// - error > 5°  → factor 0.6
    /// - error ≤ 5°  → factor 1.0 (full speed)
    #[must_use]
    pub fn readiness_factor(&self, target_angle: f64) -> f64 {
        let error_deg = (target_angle - self.current_angle).abs().to_degrees();
        if error_deg > 25.0 {
            0.0
        } else if error_deg > 10.0 {
            0.3
        } else if error_deg > 5.0 {
            0.6
        } else {
            1.0
        }
    }

    /// Reset servo state to a known angle.
    pub fn reset(&mut self, angle: f64) {
        self.current_angle = angle;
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
#[derive(Debug)]
pub struct MotorController {
    model: KinematicsModel,
    /// Wheelbase width in meters (distance between left and right wheels).
    pub wheelbase: f64,
    /// Maximum linear velocity (m/s).
    pub max_linear: f64,
    /// Maximum angular velocity (rad/s).
    pub max_angular: f64,
    /// SingleSteer eccentric offset (meters). 0.0 for ideal bicycle model.
    pub eccentric_offset: f64,
}

impl MotorController {
    #[must_use]
    pub fn new(model: KinematicsModel, wheelbase: f64) -> Self {
        Self {
            model,
            wheelbase,
            max_linear: 1.5,
            max_angular: 1.0,
            eccentric_offset: 0.0,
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
    /// With offset `e`, the IK inverts:
    ///   `ω = v · sin(δ) / (L + e · cos(δ))`
    /// to find `δ` given `(v, ω)`.
    ///
    /// For `e == 0`, simplifies to `δ = atan(ω·L/v)`.
    fn compute_single_steer(&self, cmd: &VelocityCommand) -> WheelVelocities {
        let v = cmd.linear;
        let omega = cmd.angular;
        let e = self.eccentric_offset;

        let steering_angle = if v.abs() > 1e-9 {
            if e.abs() < 1e-9 {
                // Ideal bicycle: δ = atan(ω·L/v)
                (omega * self.wheelbase / v).atan()
            } else {
                // With eccentric offset: solve ω = v·sin(δ)/(L + e·cos(δ))
                // Rearrange: ω·L + ω·e·cos(δ) = v·sin(δ)
                //            v·sin(δ) - ω·e·cos(δ) = ω·L
                // This is A·sin(δ) + B·cos(δ) = C form:
                //   A = v,  B = -ω·e,  C = ω·L
                // Solution: δ = atan2(C, √(A²+B²-C²)) + atan2(B, A)
                //   (when A²+B²≥C²)
                let a = v;
                let b = -omega * e;
                let c = omega * self.wheelbase;
                let r_sq = a * a + b * b;
                let disc = r_sq - c * c;
                if disc >= 0.0 {
                    let phi = b.atan2(a);
                    let psi = c.atan2(disc.sqrt());
                    psi - phi
                } else {
                    // No exact solution — clamp to max steering
                    omega.signum() * self.max_steer_angle()
                }
            }
        } else {
            0.0
        };

        // With eccentric offset, the drive speed accounts for the
        // additional path length: v_drive = vx / cos(δ) approximately,
        // but for the actual wheel, we use the geometric relationship.
        let drive_speed = if steering_angle.cos().abs() > 1e-9 {
            v / steering_angle.cos()
                + omega * e * steering_angle.sin() / steering_angle.cos()
        } else {
            v
        };

        WheelVelocities::SingleSteer {
            steering_angle,
            drive_speed,
        }
    }

    /// Maximum steering angle for SingleSteer.
    fn max_steer_angle(&self) -> f64 {
        45.0_f64.to_radians()
    }

    /// Double-steer (quad): ICC-based inverse kinematics for all 6 drive modes.
    ///
    /// Given `(vx, vy, ω)`, computes steering angles and drive speeds for
    /// front and rear axles. The mode is automatically determined:
    /// - `vx ≈ 0, vy ≈ 0, ω ≠ 0` → PivotTurn
    /// - `vy ≠ 0, ω ≈ 0`           → CrabSteer
    /// - `ω ≠ 0, vx ≠ 0`           → CounterSteer (general curved)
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
    /// Uses `wheelbase` (≈ lx+ly for square chassis) as the omega coefficient
    /// so that `FK(IK(cmd)) == cmd`.
    fn compute_mecanum(&self, cmd: &VelocityCommand) -> WheelVelocities {
        // Standard Mecanum inverse kinematics (45° roller angle):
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
            WheelVelocities::SingleSteer { steering_angle, drive_speed } => {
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
            WheelVelocities::SingleSteer { steering_angle, drive_speed } => {
                // δ = atan(ω·L/v) = atan(0.5)
                let expected_angle = (0.5_f64).atan();
                assert!((steering_angle - expected_angle).abs() < 1e-10);
                // drive_speed = v / cos(δ) — wheel speed, not robot vx
                let expected_speed = 1.0 / expected_angle.cos();
                assert!(
                    (drive_speed - expected_speed).abs() < 1e-10,
                    "drive_speed: {} vs {}",
                    drive_speed,
                    expected_speed,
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
                front_steering, rear_steering, front_drive, rear_drive,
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
                front_steering, rear_steering, front_drive, rear_drive,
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
                front_steering, rear_steering, ..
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
                front_steering, rear_steering, front_drive, rear_drive,
            } => {
                assert!(
                    (front_steering - std::f64::consts::FRAC_PI_2).abs() < 1e-10,
                    "front should steer +90°, got {}",
                    front_steering,
                );
                assert!(
                    (rear_steering - (-std::f64::consts::FRAC_PI_2)).abs() < 1e-10,
                    "rear should steer -90°, got {}",
                    rear_steering,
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
                front_steering, rear_steering, ..
            } => {
                // Both axles have same vy (0.5), same vx (1.0)
                let expected_angle = (0.5_f64).atan2(1.0);
                assert!(
                    (front_steering - expected_angle).abs() < 1e-10,
                    "crab front={}",
                    front_steering,
                );
                assert!(
                    (rear_steering - expected_angle).abs() < 1e-10,
                    "crab rear={} (should equal front)",
                    rear_steering,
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
            WheelVelocities::Mecanum { front_left, front_right, rear_left, rear_right } => {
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
}
