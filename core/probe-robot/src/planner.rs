use crate::types::{VelocityCommand, Waypoint};

/// Path planner — waypoint-following controller.
///
/// In MS-002, the planner receives a pre-computed waypoint list
/// (from `RouteGraph` A* in the server layer) and generates velocity
/// commands to follow them sequentially.
///
/// Dynamic obstacle avoidance and local re-planning are deferred to MS-005.
#[derive(Debug)]
pub struct PathPlanner {
    waypoints: Vec<Waypoint>,
    current_index: usize,
    /// Arrival threshold (meters). Default: 0.15.
    pub arrival_threshold: f64,
    /// Maximum linear velocity (m/s).
    pub max_linear: f64,
    /// Maximum angular velocity (rad/s).
    pub max_angular: f64,
}

impl PathPlanner {
    #[must_use]
    pub fn new(max_linear: f64, max_angular: f64) -> Self {
        Self {
            waypoints: Vec::new(),
            current_index: 0,
            arrival_threshold: 0.15,
            max_linear,
            max_angular,
        }
    }

    /// Set waypoints for the current navigation task.
    pub fn set_waypoints(&mut self, waypoints: Vec<Waypoint>) {
        self.waypoints = waypoints;
        self.current_index = 0;
    }

    /// Clear all waypoints (task cancelled or completed).
    pub fn clear(&mut self) {
        self.waypoints.clear();
        self.current_index = 0;
    }

    /// Whether all waypoints have been reached.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.waypoints.is_empty() || self.current_index >= self.waypoints.len()
    }

    /// Current target waypoint, if any.
    #[must_use]
    pub fn current_waypoint(&self) -> Option<&Waypoint> {
        self.waypoints.get(self.current_index)
    }

    /// Compute velocity command to reach the current waypoint.
    ///
    /// Returns `VelocityCommand::ZERO` if all waypoints are reached.
    #[must_use]
    pub fn compute_velocity(&self, robot_x: f64, robot_y: f64, robot_theta: f64) -> VelocityCommand {
        let Some(wp) = self.current_waypoint() else {
            return VelocityCommand::ZERO;
        };

        let dx = wp.x - robot_x;
        let dy = wp.y - robot_y;
        let distance = (dx * dx + dy * dy).sqrt();

        if distance < self.arrival_threshold {
            return VelocityCommand::ZERO;
        }

        // Desired heading towards waypoint
        let desired_theta = dy.atan2(dx);
        let angle_error = normalize_angle(desired_theta - robot_theta);

        // Proportional control: turn first, then drive
        let angular = (angle_error * 2.0).clamp(-self.max_angular, self.max_angular);

        // Reduce linear speed when turning sharply
        let turn_factor = 1.0 - (angle_error.abs() / std::f64::consts::PI).min(1.0);
        let linear = (distance.min(self.max_linear) * turn_factor).max(0.0);

        VelocityCommand::new(linear, angular)
    }

    /// Advance to the next waypoint if the current one has been reached.
    ///
    /// Returns `true` if advanced (or all waypoints are done).
    pub fn advance_if_arrived(&mut self, robot_x: f64, robot_y: f64) -> bool {
        if let Some(wp) = self.current_waypoint()
            && wp.distance_to(robot_x, robot_y) < self.arrival_threshold
        {
            self.current_index += 1;
            return true;
        }
        self.is_complete()
    }

    /// Remaining waypoint count.
    #[must_use]
    pub fn remaining(&self) -> usize {
        self.waypoints.len().saturating_sub(self.current_index)
    }
}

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
    fn empty_planner_is_complete() {
        let planner = PathPlanner::new(1.5, 1.0);
        assert!(planner.is_complete());
        assert_eq!(planner.remaining(), 0);
        assert!(planner.compute_velocity(0.0, 0.0, 0.0).is_stopped());
    }

    #[test]
    fn set_waypoints_and_follow() {
        let mut planner = PathPlanner::new(1.5, 1.0);
        planner.set_waypoints(vec![Waypoint::new(1.0, 0.0), Waypoint::new(2.0, 0.0)]);
        assert!(!planner.is_complete());
        assert_eq!(planner.remaining(), 2);

        // Robot at origin, facing +x → should produce forward velocity
        let cmd = planner.compute_velocity(0.0, 0.0, 0.0);
        assert!(cmd.linear > 0.0);
    }

    #[test]
    fn advance_on_arrival() {
        let mut planner = PathPlanner::new(1.5, 1.0);
        planner.set_waypoints(vec![Waypoint::new(1.0, 0.0), Waypoint::new(2.0, 0.0)]);

        // Robot very close to first waypoint
        assert!(planner.advance_if_arrived(1.0, 0.0));
        assert_eq!(planner.remaining(), 1);
        assert_eq!(planner.current_waypoint().unwrap().x, 2.0);
    }

    #[test]
    fn all_waypoints_done() {
        let mut planner = PathPlanner::new(1.5, 1.0);
        planner.set_waypoints(vec![Waypoint::new(0.0, 0.0)]);
        planner.advance_if_arrived(0.0, 0.0);
        assert!(planner.is_complete());
    }

    #[test]
    fn clear_resets() {
        let mut planner = PathPlanner::new(1.5, 1.0);
        planner.set_waypoints(vec![Waypoint::new(1.0, 0.0)]);
        planner.clear();
        assert!(planner.is_complete());
        assert_eq!(planner.remaining(), 0);
    }

    #[test]
    fn turn_before_drive() {
        let mut planner = PathPlanner::new(1.5, 1.0);
        planner.set_waypoints(vec![Waypoint::new(0.0, 10.0)]);
        // Robot at origin facing +x (theta=0), target is +y → needs ~90° turn
        let cmd = planner.compute_velocity(0.0, 0.0, 0.0);
        // Angular should be significant, linear reduced due to sharp turn
        assert!(cmd.angular.abs() > 0.1);
    }

    #[test]
    fn stop_at_arrival_threshold() {
        let mut planner = PathPlanner::new(1.5, 1.0);
        planner.set_waypoints(vec![Waypoint::new(1.0, 0.0)]);
        // Robot very close to waypoint (within threshold)
        let cmd = planner.compute_velocity(1.0, 0.05, 0.0);
        assert!(cmd.is_stopped());
    }
}
