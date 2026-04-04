use crate::types::{KinematicsModel, VelocityCommand, WheelVelocities};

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
}

impl MotorController {
    #[must_use]
    pub fn new(model: KinematicsModel, wheelbase: f64) -> Self {
        Self {
            model,
            wheelbase,
            max_linear: 1.5,
            max_angular: 1.0,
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
        let clamped = VelocityCommand::new(
            cmd.linear.clamp(-self.max_linear, self.max_linear),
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

    /// Single-steer (bicycle model): steering angle from angular/linear ratio.
    fn compute_single_steer(&self, cmd: &VelocityCommand) -> WheelVelocities {
        let steering_angle = if cmd.linear.abs() > 1e-9 {
            (cmd.angular * self.wheelbase / cmd.linear).atan()
        } else {
            0.0
        };
        WheelVelocities::SingleSteer {
            steering_angle,
            drive_speed: cmd.linear,
        }
    }

    /// Double-steer (quad): front and rear axles steer in opposite directions
    /// for tight turning. Both axles drive at the same speed.
    ///
    /// Each axle steers by half the total turning angle (split equally).
    /// `front_steering = +δ/2`, `rear_steering = -δ/2` where `δ = atan(ω·L/v)`.
    fn compute_double_steer(&self, cmd: &VelocityCommand) -> WheelVelocities {
        let half_angle = if cmd.linear.abs() > 1e-9 {
            (cmd.angular * self.wheelbase / cmd.linear).atan() / 2.0
        } else {
            0.0
        };
        WheelVelocities::DoubleSteer {
            front_steering: half_angle,
            rear_steering: -half_angle,
            front_drive: cmd.linear,
            rear_drive: cmd.linear,
        }
    }

    /// Mecanum (simplified omnidirectional): all 4 wheels at equal speed for forward,
    /// differential for rotation. Full strafing deferred to MS-005.
    fn compute_mecanum(&self, cmd: &VelocityCommand) -> WheelVelocities {
        let half_wb = self.wheelbase / 2.0;
        WheelVelocities::Mecanum {
            front_left: cmd.linear - cmd.angular * half_wb,
            front_right: cmd.linear + cmd.angular * half_wb,
            rear_left: cmd.linear - cmd.angular * half_wb,
            rear_right: cmd.linear + cmd.angular * half_wb,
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
                // atan(0.5 * 1.0 / 1.0) = atan(0.5)
                assert!((steering_angle - (0.5_f64).atan()).abs() < 1e-10);
                assert!((drive_speed - 1.0).abs() < 1e-10);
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
        let mc = MotorController::new(KinematicsModel::DoubleSteer, 1.0);
        let wv = mc.compute(&VelocityCommand::new(1.0, 0.5));
        match wv {
            WheelVelocities::DoubleSteer {
                front_steering, rear_steering, front_drive, rear_drive,
            } => {
                // half_angle = atan(0.5 * 1.0 / 1.0) / 2 = atan(0.5) / 2
                let expected = (0.5_f64).atan() / 2.0;
                assert!((front_steering - expected).abs() < 1e-10);
                assert!((rear_steering - (-expected)).abs() < 1e-10);
                assert!((front_drive - 1.0).abs() < 1e-10);
                assert!((rear_drive - 1.0).abs() < 1e-10);
            }
            _ => panic!("expected DoubleSteer"),
        }
    }

    #[test]
    fn double_steer_opposite_steering() {
        // Front and rear always steer in opposite directions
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
                    "front and rear should be equal magnitude",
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
