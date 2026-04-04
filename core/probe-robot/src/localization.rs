use crate::types::LocalizationStrategy;

/// Position estimation engine.
///
/// In simulation, position is updated directly from the kinematics model.
/// In production, this would fuse sensor data (`LiDAR`, IMU, encoders).
/// The strategy variant is stored for future sensor fusion dispatch.
#[derive(Debug)]
pub struct LocalizationEngine {
    strategy: LocalizationStrategy,
    /// Estimated position x (meters).
    pub x: f64,
    /// Estimated position y (meters).
    pub y: f64,
    /// Estimated orientation (radians).
    pub theta: f64,
    /// Position uncertainty radius (meters). 0.0 = fully certain.
    pub uncertainty: f64,
}

impl LocalizationEngine {
    #[must_use]
    pub fn new(strategy: LocalizationStrategy, x: f64, y: f64, theta: f64) -> Self {
        Self {
            strategy,
            x,
            y,
            theta,
            uncertainty: 0.0,
        }
    }

    /// Current localization strategy.
    #[must_use]
    pub fn strategy(&self) -> LocalizationStrategy {
        self.strategy
    }

    /// Update position from kinematics output (simulation mode).
    ///
    /// In production, this would be replaced by sensor fusion.
    #[allow(clippy::cast_precision_loss)]
    pub fn update_from_kinematics(&mut self, linear_vel: f64, angular_vel: f64, delta_ms: u64) {
        let dt = delta_ms as f64 / 1000.0;
        self.theta += angular_vel * dt;
        // Normalize theta to [-pi, pi]
        self.theta = normalize_angle(self.theta);
        self.x += linear_vel * self.theta.cos() * dt;
        self.y += linear_vel * self.theta.sin() * dt;
    }

    /// Reset position (e.g. after re-localization).
    pub fn reset_position(&mut self, x: f64, y: f64, theta: f64) {
        self.x = x;
        self.y = y;
        self.theta = theta;
        self.uncertainty = 0.0;
    }
}

/// Normalize angle to [-pi, pi].
fn normalize_angle(angle: f64) -> f64 {
    let mut a = angle % (2.0 * std::f64::consts::PI);
    if a > std::f64::consts::PI {
        a -= 2.0 * std::f64::consts::PI;
    } else if a < -std::f64::consts::PI {
        a += 2.0 * std::f64::consts::PI;
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_position() {
        let engine = LocalizationEngine::new(LocalizationStrategy::Slam2d, 1.0, 2.0, 0.5);
        assert_eq!(engine.x, 1.0);
        assert_eq!(engine.y, 2.0);
        assert_eq!(engine.theta, 0.5);
        assert_eq!(engine.strategy(), LocalizationStrategy::Slam2d);
    }

    #[test]
    fn straight_line_movement() {
        let mut engine = LocalizationEngine::new(LocalizationStrategy::Slam2d, 0.0, 0.0, 0.0);
        // Move forward at 1 m/s for 1000ms along theta=0 (positive x)
        engine.update_from_kinematics(1.0, 0.0, 1000);
        assert!((engine.x - 1.0).abs() < 1e-10);
        assert!(engine.y.abs() < 1e-10);
    }

    #[test]
    fn rotation_only() {
        let mut engine = LocalizationEngine::new(LocalizationStrategy::Reflector, 0.0, 0.0, 0.0);
        // Rotate at 1 rad/s for 1000ms → theta ≈ 1.0 rad
        engine.update_from_kinematics(0.0, 1.0, 1000);
        assert!((engine.theta - 1.0).abs() < 1e-10);
        assert!(engine.x.abs() < 1e-10);
        assert!(engine.y.abs() < 1e-10);
    }

    #[test]
    fn reset_position() {
        let mut engine = LocalizationEngine::new(LocalizationStrategy::Slam2d, 5.0, 5.0, 1.0);
        engine.uncertainty = 0.5;
        engine.reset_position(0.0, 0.0, 0.0);
        assert_eq!(engine.x, 0.0);
        assert_eq!(engine.y, 0.0);
        assert_eq!(engine.theta, 0.0);
        assert_eq!(engine.uncertainty, 0.0);
    }

    #[test]
    fn normalize_angle_wraps() {
        assert!((normalize_angle(4.0) - (4.0 - 2.0 * std::f64::consts::PI)).abs() < 1e-10);
        assert!((normalize_angle(-4.0) - (-4.0 + 2.0 * std::f64::consts::PI)).abs() < 1e-10);
    }
}
