use crate::kinematics::{self, ForwardKinematics};
use crate::types::{KinematicsModel, LocalizationStrategy, Pose, WheelVelocities};

/// Position estimation engine.
///
/// In simulation, position is updated via exact odometry integration from
/// wheel velocities. In production, this would fuse sensor data (`LiDAR`,
/// IMU, encoders). The strategy variant is stored for future sensor fusion
/// dispatch.
#[derive(Debug)]
pub struct LocalizationEngine {
    strategy: LocalizationStrategy,
    pose: Pose,
    /// Position uncertainty radius (meters). 0.0 = fully certain.
    pub uncertainty: f64,
    fk: Box<dyn ForwardKinematics + Send + Sync>,
}

impl LocalizationEngine {
    #[must_use]
    pub fn new(
        strategy: LocalizationStrategy,
        kinematics: KinematicsModel,
        wheelbase: f64,
        x: f64,
        y: f64,
        theta: f64,
    ) -> Self {
        Self {
            strategy,
            pose: Pose::new(x, y, theta),
            uncertainty: 0.0,
            fk: kinematics::create_forward_kinematics(kinematics, wheelbase),
        }
    }

    /// Current localization strategy.
    #[must_use]
    pub fn strategy(&self) -> LocalizationStrategy {
        self.strategy
    }

    /// Current estimated pose.
    #[must_use]
    pub fn pose(&self) -> &Pose {
        &self.pose
    }

    /// Estimated position x (meters).
    #[must_use]
    pub fn x(&self) -> f64 {
        self.pose.x
    }

    /// Estimated position y (meters).
    #[must_use]
    pub fn y(&self) -> f64 {
        self.pose.y
    }

    /// Estimated orientation (radians).
    #[must_use]
    pub fn theta(&self) -> f64 {
        self.pose.theta
    }

    /// Update position from wheel velocities using exact arc integration.
    ///
    /// This is the Simulation-First path: the same physics model runs in
    /// simulation and on real hardware.
    #[allow(clippy::cast_precision_loss)]
    pub fn update_from_wheels(&mut self, wheels: &WheelVelocities, delta_ms: u64) {
        let dt = delta_ms as f64 / 1000.0;
        self.pose = self.fk.integrate_odometry(&self.pose, wheels, dt);
    }

    /// Reset position (e.g. after re-localization).
    pub fn reset_position(&mut self, x: f64, y: f64, theta: f64) {
        self.pose = Pose::new(x, y, theta);
        self.uncertainty = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_engine() -> LocalizationEngine {
        LocalizationEngine::new(
            LocalizationStrategy::Slam2d,
            KinematicsModel::Differential,
            0.5,
            0.0,
            0.0,
            0.0,
        )
    }

    #[test]
    fn initial_position() {
        let engine = LocalizationEngine::new(
            LocalizationStrategy::Slam2d,
            KinematicsModel::Differential,
            0.5,
            1.0,
            2.0,
            0.5,
        );
        assert_eq!(engine.x(), 1.0);
        assert_eq!(engine.y(), 2.0);
        assert_eq!(engine.theta(), 0.5);
        assert_eq!(engine.strategy(), LocalizationStrategy::Slam2d);
    }

    #[test]
    fn straight_line_movement() {
        let mut engine = make_engine();
        // Both wheels at 1 m/s for 1000ms → forward 1m along x
        let wv = WheelVelocities::Differential {
            left: 1.0,
            right: 1.0,
        };
        engine.update_from_wheels(&wv, 1000);
        assert!((engine.x() - 1.0).abs() < 1e-9);
        assert!(engine.y().abs() < 1e-9);
    }

    #[test]
    fn rotation_only() {
        let mut engine = make_engine();
        // Spin in place: left=-0.25, right=0.25 → ω = 0.5/0.5 = 1 rad/s
        let wv = WheelVelocities::Differential {
            left: -0.25,
            right: 0.25,
        };
        engine.update_from_wheels(&wv, 1000);
        assert!((engine.theta() - 1.0).abs() < 1e-9);
        assert!(engine.x().abs() < 1e-9);
        assert!(engine.y().abs() < 1e-9);
    }

    #[test]
    fn reset_position() {
        let mut engine = make_engine();
        engine.uncertainty = 0.5;
        engine.reset_position(3.0, 4.0, 1.0);
        assert_eq!(engine.x(), 3.0);
        assert_eq!(engine.y(), 4.0);
        assert_eq!(engine.theta(), 1.0);
        assert_eq!(engine.uncertainty, 0.0);
    }

    #[test]
    fn curved_path_exact_integration() {
        let mut engine = make_engine();
        // v=1 m/s, ω=1 rad/s → R=1m. After π/2 s should be at ~(1,1)
        let wv = WheelVelocities::Differential {
            left: 0.75,
            right: 1.25,
        };
        let dt_ms = (std::f64::consts::FRAC_PI_2 * 1000.0) as u64;
        engine.update_from_wheels(&wv, dt_ms);
        assert!((engine.x() - 1.0).abs() < 0.01);
        assert!((engine.y() - 1.0).abs() < 0.01);
    }
}
