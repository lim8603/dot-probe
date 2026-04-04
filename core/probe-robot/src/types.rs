use serde::{Deserialize, Serialize};

// ── KinematicsModel ─────────────────────────────────────────────────────

/// Motor kinematics model variant (`domain_model` §3.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum KinematicsModel {
    /// Tractor-style: front steering + rear drive.
    SingleSteer,
    /// Tank/wheelbase: independent left/right drive.
    Differential,
    /// Omnidirectional: 4 mecanum wheels.
    Mecanum,
    /// Quad-steer: front + rear steering, front + rear drive.
    /// Enables tight turning and crab (lateral) movement.
    DoubleSteer,
}

// ── LocalizationStrategy ────────────────────────────────────────────────

/// Localization strategy variant (`domain_model` §3.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LocalizationStrategy {
    /// Retroreflector triangulation (AGV).
    Reflector,
    /// 2D `LiDAR` + IMU + encoder fusion (AMR).
    Slam2d,
    /// Hybrid: reflector-priority with SLAM fallback (AGV/AMR).
    ReflectorSlamFusion,
    /// 3D `LiDAR` for unstructured terrain (Humanoid/Quadruped).
    Slam3d,
    /// Camera-based SLAM (Humanoid/Quadruped).
    VisualSlam,
}

// ── AlarmGrade ──────────────────────────────────────────────────────────

/// Safety alarm severity (`domain_model` §3.5).
///
/// - `Critical` → immediate motor stop, transition to `EmergencyStop`.
/// - `Warning` → decelerate smoothly.
/// - `Info` → log only, remain operational.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AlarmGrade {
    Critical,
    Warning,
    Info,
}

// ── VelocityCommand ─────────────────────────────────────────────────────

/// Velocity command: linear (m/s) + angular (rad/s).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VelocityCommand {
    /// Forward linear velocity in m/s.
    pub linear: f64,
    /// Angular velocity in rad/s (positive = counter-clockwise).
    pub angular: f64,
}

impl VelocityCommand {
    pub const ZERO: Self = Self {
        linear: 0.0,
        angular: 0.0,
    };

    #[must_use]
    pub const fn new(linear: f64, angular: f64) -> Self {
        Self { linear, angular }
    }

    #[must_use]
    pub fn speed(&self) -> f64 {
        self.linear.abs()
    }

    #[must_use]
    pub fn is_stopped(&self) -> bool {
        self.linear.abs() < 1e-9 && self.angular.abs() < 1e-9
    }
}

// ── WheelVelocities ─────────────────────────────────────────────────────

/// Output of kinematics computation — wheel-level velocities.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum WheelVelocities {
    /// Differential drive output.
    Differential {
        left: f64,
        right: f64,
    },
    /// Single-steer drive output.
    SingleSteer {
        steering_angle: f64,
        drive_speed: f64,
    },
    /// Mecanum 4-wheel output.
    Mecanum {
        front_left: f64,
        front_right: f64,
        rear_left: f64,
        rear_right: f64,
    },
    /// Double-steer (quad) output: front/rear steering angles + front/rear drive speeds.
    DoubleSteer {
        front_steering: f64,
        rear_steering: f64,
        front_drive: f64,
        rear_drive: f64,
    },
}

// ── Waypoint ────────────────────────────────────────────────────────────

/// A navigation waypoint in 2D space.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Waypoint {
    pub x: f64,
    pub y: f64,
    /// Optional desired orientation at this waypoint.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theta: Option<f64>,
}

impl Waypoint {
    #[must_use]
    pub fn new(x: f64, y: f64) -> Self {
        Self { x, y, theta: None }
    }

    #[must_use]
    pub fn distance_to(&self, other_x: f64, other_y: f64) -> f64 {
        ((self.x - other_x).powi(2) + (self.y - other_y).powi(2)).sqrt()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn velocity_command_zero() {
        assert!(VelocityCommand::ZERO.is_stopped());
        assert_eq!(VelocityCommand::ZERO.speed(), 0.0);
    }

    #[test]
    fn velocity_command_speed() {
        let cmd = VelocityCommand::new(1.5, 0.3);
        assert!((cmd.speed() - 1.5).abs() < 1e-10);
        assert!(!cmd.is_stopped());
    }

    #[test]
    fn kinematics_model_serde() {
        for model in [KinematicsModel::SingleSteer, KinematicsModel::Differential, KinematicsModel::Mecanum, KinematicsModel::DoubleSteer] {
            let json = serde_json::to_string(&model).unwrap();
            let parsed: KinematicsModel = serde_json::from_str(&json).unwrap();
            assert_eq!(parsed, model);
        }
    }

    #[test]
    fn localization_strategy_serde() {
        for s in [
            LocalizationStrategy::Reflector,
            LocalizationStrategy::Slam2d,
            LocalizationStrategy::ReflectorSlamFusion,
            LocalizationStrategy::Slam3d,
            LocalizationStrategy::VisualSlam,
        ] {
            let json = serde_json::to_string(&s).unwrap();
            let parsed: LocalizationStrategy = serde_json::from_str(&json).unwrap();
            assert_eq!(parsed, s);
        }
    }

    #[test]
    fn alarm_grade_serde() {
        for g in [AlarmGrade::Critical, AlarmGrade::Warning, AlarmGrade::Info] {
            let json = serde_json::to_string(&g).unwrap();
            let parsed: AlarmGrade = serde_json::from_str(&json).unwrap();
            assert_eq!(parsed, g);
        }
    }

    #[test]
    fn wheel_velocities_differential_serde() {
        let wv = WheelVelocities::Differential { left: 1.0, right: 1.2 };
        let json = serde_json::to_string(&wv).unwrap();
        let parsed: WheelVelocities = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, wv);
    }

    #[test]
    fn waypoint_distance() {
        let wp = Waypoint::new(3.0, 4.0);
        assert!((wp.distance_to(0.0, 0.0) - 5.0).abs() < 1e-10);
    }
}
