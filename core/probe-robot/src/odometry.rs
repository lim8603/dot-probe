use crate::kinematics::{self, ForwardKinematics};
use crate::types::{KinematicsModel, Pose, RobotVelocity, WheelVelocities};

/// Wheel-odometry pose integrator.
///
/// Integrates pose from wheel velocities using the configured
/// [`ForwardKinematics`] model. This is the simulation-first odometry path:
/// the same physics model runs in simulation and on real hardware.
///
/// Sensor-fusion localization (LiDAR/IMU/encoder fusion, SLAM, reflector
/// triangulation, etc.) is the responsibility of `LocalizationPort`
/// implementations under `plugins/strategies/localizations/` (ADR-013, ADR-011).
/// This engine produces only the *odometry* estimate that those algorithms
/// take as input.
#[derive(Debug)]
pub struct OdometryEngine {
    pose: Pose,
    fk: Box<dyn ForwardKinematics + Send + Sync>,
}

impl OdometryEngine {
    #[must_use]
    pub fn new(kinematics: KinematicsModel, wheelbase: f64, x: f64, y: f64, theta: f64) -> Self {
        Self {
            pose: Pose::new(x, y, theta),
            fk: kinematics::create_forward_kinematics(kinematics, wheelbase),
        }
    }

    /// Create with a custom FK instance (e.g. `SingleSteer` with eccentric offset).
    #[must_use]
    pub fn with_fk(
        fk: Box<dyn ForwardKinematics + Send + Sync>,
        x: f64,
        y: f64,
        theta: f64,
    ) -> Self {
        Self {
            pose: Pose::new(x, y, theta),
            fk,
        }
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
    // Lossless: `delta_ms` is a tick interval (control loop period in ms),
    // typically ≤ 10^4; `f64` mantissa (2^52 ≈ 4.5×10^15) loses no precision.
    #[allow(clippy::cast_precision_loss)]
    pub fn update_from_wheels(&mut self, wheels: &WheelVelocities, delta_ms: u64) {
        if delta_ms == 0 {
            return;
        }
        let dt = delta_ms as f64 / 1000.0;
        self.pose = self.fk.integrate_odometry(&self.pose, wheels, dt);
    }

    /// Where `wheels` take a robot at `pose` in `dt` seconds, as
    /// [`update_from_wheels`](Self::update_from_wheels) integrates them.
    #[must_use]
    pub fn driven_from(&self, pose: &Pose, wheels: &WheelVelocities, dt: f64) -> Pose {
        self.fk.integrate_odometry(pose, wheels, dt)
    }

    /// The robot-frame velocity `wheels` drive the robot at, as
    /// [`update_from_wheels`](Self::update_from_wheels) integrates them.
    #[must_use]
    pub fn velocity_of(&self, wheels: &WheelVelocities) -> RobotVelocity {
        self.fk.forward(wheels)
    }

    /// Reset position (e.g. after re-localization).
    pub fn reset_position(&mut self, x: f64, y: f64, theta: f64) {
        self.pose = Pose::new(x, y, theta);
    }

    /// Delegate wheel speed saturation to the internal FK instance.
    ///
    /// This avoids the need for a second FK allocation in the runtime.
    #[must_use]
    pub fn compensate_saturation(
        &self,
        wheels: &WheelVelocities,
        max_speed: f64,
    ) -> WheelVelocities {
        self.fk.compensate_saturation(wheels, max_speed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_engine() -> OdometryEngine {
        OdometryEngine::new(KinematicsModel::Differential, 0.5, 0.0, 0.0, 0.0)
    }

    // RATIONALE: constructor stores x/y/theta bit-exact — getters must
    //            return the stored literal sentinels.
    #[allow(clippy::float_cmp)]
    #[test]
    fn initial_position() {
        let engine = OdometryEngine::new(KinematicsModel::Differential, 0.5, 1.0, 2.0, 0.5);
        assert_eq!(engine.x(), 1.0);
        assert_eq!(engine.y(), 2.0);
        assert_eq!(engine.theta(), 0.5);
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

    // RATIONALE: `reset_position` assigns bit-exact — getters must
    //            return the stored literal sentinels.
    #[allow(clippy::float_cmp)]
    #[test]
    fn reset_position() {
        let mut engine = make_engine();
        engine.reset_position(3.0, 4.0, 1.0);
        assert_eq!(engine.x(), 3.0);
        assert_eq!(engine.y(), 4.0);
        assert_eq!(engine.theta(), 1.0);
    }

    #[test]
    fn curved_path_exact_integration() {
        let mut engine = make_engine();
        // v=1 m/s, ω=1 rad/s → R=1m. After π/2 s should be at ~(1,1)
        let wv = WheelVelocities::Differential {
            left: 0.75,
            right: 1.25,
        };
        // In range: FRAC_PI_2 * 1000 ≈ 1570.8, positive and well within u64.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let dt_ms = (std::f64::consts::FRAC_PI_2 * 1000.0) as u64;
        engine.update_from_wheels(&wv, dt_ms);
        assert!((engine.x() - 1.0).abs() < 0.01);
        assert!((engine.y() - 1.0).abs() < 0.01);
    }
}
