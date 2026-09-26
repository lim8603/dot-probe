use crate::kinematics;
use crate::motion;
use crate::types::{DriveProfile, KinematicsModel, VelocityCommand, Waypoint};

/// Path follower — waypoint-following motion controller.
///
/// This is *path following*, not path planning. It receives a
/// pre-computed waypoint list (typically from a `NavigationPort` global
/// planner such as A*) and generates velocity commands to follow them
/// sequentially.
///
/// For Mecanum robots, the follower exploits omnidirectional movement:
/// it can strafe laterally instead of always turning first.
///
/// Dynamic obstacle avoidance and local re-planning are the responsibility
/// of `NavigationPort` implementations (e.g. MPPI under
/// `plugins/strategies/navigations/`). This module only handles the kinematics-aware
/// waypoint following layer.
#[derive(Debug)]
pub struct PathFollower {
    waypoints: Vec<Waypoint>,
    current_index: usize,
    kinematics: KinematicsModel,
    /// Arrival threshold (meters). Default: 0.15.
    pub arrival_threshold: f64,
    /// Heading arrival threshold (radians). Default: 0.1 (~5.7°).
    pub heading_threshold: f64,
    /// Maximum linear velocity (m/s).
    pub max_linear: f64,
    /// Maximum angular velocity (rad/s).
    pub max_angular: f64,
    /// Angular proportional gain for non-holonomic control. Default: 2.0.
    pub angular_gain: f64,
    /// Gentle heading gain for Mecanum facing control. Default: 0.5.
    pub gentle_heading_gain: f64,
    /// Drive profile for arrival deceleration. When `Some`, the follower
    /// caps velocity using physics-based arrival deceleration.
    arrival_profile: Option<DriveProfile>,
}

impl PathFollower {
    #[must_use]
    pub fn new(kinematics: KinematicsModel, max_linear: f64, max_angular: f64) -> Self {
        Self {
            waypoints: Vec::new(),
            current_index: 0,
            kinematics,
            arrival_threshold: 0.15,
            heading_threshold: 0.1,
            max_linear,
            max_angular,
            angular_gain: 2.0,
            gentle_heading_gain: 0.5,
            arrival_profile: None,
        }
    }

    /// Set waypoints for the current navigation task.
    pub fn set_waypoints(&mut self, waypoints: Vec<Waypoint>) {
        drop(self.replace_waypoints(waypoints));
    }

    /// Sets waypoints and hands back the previous buffer instead of freeing it.
    pub fn replace_waypoints(&mut self, waypoints: Vec<Waypoint>) -> Vec<Waypoint> {
        self.current_index = 0;
        std::mem::replace(&mut self.waypoints, waypoints)
    }

    /// Enable physics-based arrival deceleration using the given profile.
    pub fn set_arrival_profile(&mut self, profile: DriveProfile) {
        self.arrival_profile = Some(profile);
    }

    /// Disable arrival deceleration (velocity is only clamped by max).
    pub fn clear_arrival_profile(&mut self) {
        self.arrival_profile = None;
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
    /// For Mecanum robots, uses omnidirectional control: decomposes the
    /// error vector into robot-frame (vx, vy) and heads directly toward
    /// the target without needing to turn first.
    ///
    /// For non-holonomic robots, uses turn-then-drive proportional control.
    ///
    /// When an arrival profile is set, the output velocity is capped using
    /// physics-based deceleration so the robot can stop smoothly at the goal.
    #[must_use]
    pub fn compute_velocity(
        &self,
        robot_x: f64,
        robot_y: f64,
        robot_theta: f64,
    ) -> VelocityCommand {
        let Some(wp) = self.current_waypoint() else {
            return VelocityCommand::ZERO;
        };

        let dx = wp.x - robot_x;
        let dy = wp.y - robot_y;
        let distance = (dx * dx + dy * dy).sqrt();

        if distance < self.arrival_threshold {
            return VelocityCommand::ZERO;
        }

        let raw = if self.kinematics == KinematicsModel::Mecanum {
            self.compute_mecanum_velocity(dx, dy, distance, robot_theta, wp)
        } else {
            self.compute_nonholonomic_velocity(dx, dy, distance, robot_theta)
        };

        // Apply arrival deceleration if a profile is configured.
        if let Some(ref profile) = self.arrival_profile {
            let remaining_angle = if let Some(target_theta) = wp.theta {
                kinematics::delta_theta(robot_theta, target_theta).abs()
            } else {
                // No heading target — don't limit angular for arrival.
                f64::INFINITY
            };
            motion::apply_arrival_limit(&raw, distance, remaining_angle, profile)
        } else {
            raw
        }
    }

    /// Advance to the next waypoint if the current one has been reached.
    ///
    /// Checks both position (`arrival_threshold`) and heading
    /// (`heading_threshold`, when the waypoint specifies a `theta`).
    ///
    /// Returns `true` if advanced (or all waypoints are done).
    pub fn advance_if_arrived(&mut self, robot_x: f64, robot_y: f64, robot_theta: f64) -> bool {
        if let Some(wp) = self.current_waypoint()
            && wp.distance_to(robot_x, robot_y) < self.arrival_threshold
        {
            // If waypoint specifies heading, also check heading arrival.
            if let Some(target_theta) = wp.theta {
                let heading_err = kinematics::delta_theta(robot_theta, target_theta).abs();
                if heading_err > self.heading_threshold {
                    return false; // position reached but heading not yet
                }
            }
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

    // ── Private ────────────────────────────────────────────────────

    /// Non-holonomic planner: turn first, then drive.
    fn compute_nonholonomic_velocity(
        &self,
        dx: f64,
        dy: f64,
        distance: f64,
        robot_theta: f64,
    ) -> VelocityCommand {
        let desired_theta = dy.atan2(dx);
        let angle_error = kinematics::delta_theta(robot_theta, desired_theta);

        // Proportional control: turn first, then drive
        let angular = (angle_error * self.angular_gain).clamp(-self.max_angular, self.max_angular);

        // Reduce linear speed when turning sharply
        let turn_factor = 1.0 - (angle_error.abs() / std::f64::consts::PI).min(1.0);
        let linear = (distance.min(self.max_linear) * turn_factor).max(0.0);

        VelocityCommand::new(linear, angular)
    }

    /// Mecanum planner: decompose world-frame error into robot-frame (vx, vy)
    /// and head directly toward target using omnidirectional movement.
    fn compute_mecanum_velocity(
        &self,
        dx: f64,
        dy: f64,
        distance: f64,
        robot_theta: f64,
        wp: &Waypoint,
    ) -> VelocityCommand {
        // Transform world-frame displacement into robot-frame
        let cos_t = robot_theta.cos();
        let sin_t = robot_theta.sin();
        let local_x = dx * cos_t + dy * sin_t; // forward component
        let local_y = -dx * sin_t + dy * cos_t; // lateral component

        // Scale to max speed, proportional to distance
        let speed = distance.min(self.max_linear);
        let scale = if distance > 1e-9 {
            speed / distance
        } else {
            0.0
        };
        let vx = local_x * scale;
        let vy = local_y * scale;

        // Heading control: align with waypoint theta if specified, else
        // gradually face the direction of travel
        let angular = if let Some(target_theta) = wp.theta {
            let angle_error = kinematics::delta_theta(robot_theta, target_theta);
            (angle_error * self.angular_gain).clamp(-self.max_angular, self.max_angular)
        } else {
            // Gently face direction of travel (but don't require it)
            let desired_theta = dy.atan2(dx);
            let angle_error = kinematics::delta_theta(robot_theta, desired_theta);
            (angle_error * self.gentle_heading_gain).clamp(-self.max_angular, self.max_angular)
        };

        VelocityCommand::new_3axis(vx, vy, angular)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::DriveMethod;

    fn planner(model: KinematicsModel) -> PathFollower {
        PathFollower::new(model, 1.5, 1.0)
    }

    #[test]
    fn empty_planner_is_complete() {
        let p = planner(KinematicsModel::Differential);
        assert!(p.is_complete());
        assert_eq!(p.remaining(), 0);
        assert!(p.compute_velocity(0.0, 0.0, 0.0).is_stopped());
    }

    #[test]
    fn set_waypoints_and_follow() {
        let mut p = planner(KinematicsModel::Differential);
        p.set_waypoints(vec![Waypoint::new(1.0, 0.0), Waypoint::new(2.0, 0.0)]);
        assert!(!p.is_complete());
        assert_eq!(p.remaining(), 2);

        // Robot at origin, facing +x → should produce forward velocity
        let cmd = p.compute_velocity(0.0, 0.0, 0.0);
        assert!(cmd.linear > 0.0);
    }

    #[test]
    fn advance_on_arrival() {
        let mut p = planner(KinematicsModel::Differential);
        p.set_waypoints(vec![Waypoint::new(1.0, 0.0), Waypoint::new(2.0, 0.0)]);

        // Robot very close to first waypoint
        assert!(p.advance_if_arrived(1.0, 0.0, 0.0));
        assert_eq!(p.remaining(), 1);
        // RATIONALE: `Waypoint::new(2.0, …)` stores `x` bit-exact.
        #[allow(clippy::float_cmp)]
        {
            assert_eq!(p.current_waypoint().unwrap().x, 2.0);
        }
    }

    #[test]
    fn all_waypoints_done() {
        let mut p = planner(KinematicsModel::Differential);
        p.set_waypoints(vec![Waypoint::new(0.0, 0.0)]);
        p.advance_if_arrived(0.0, 0.0, 0.0);
        assert!(p.is_complete());
    }

    #[test]
    fn clear_resets() {
        let mut p = planner(KinematicsModel::Differential);
        p.set_waypoints(vec![Waypoint::new(1.0, 0.0)]);
        p.clear();
        assert!(p.is_complete());
        assert_eq!(p.remaining(), 0);
    }

    #[test]
    fn turn_before_drive() {
        let mut p = planner(KinematicsModel::Differential);
        p.set_waypoints(vec![Waypoint::new(0.0, 10.0)]);
        // Robot at origin facing +x (theta=0), target is +y → needs ~90° turn
        let cmd = p.compute_velocity(0.0, 0.0, 0.0);
        // Angular should be significant, linear reduced due to sharp turn
        assert!(cmd.angular.abs() > 0.1);
    }

    #[test]
    fn stop_at_arrival_threshold() {
        let mut p = planner(KinematicsModel::Differential);
        p.set_waypoints(vec![Waypoint::new(1.0, 0.0)]);
        // Robot very close to waypoint (within threshold)
        let cmd = p.compute_velocity(1.0, 0.05, 0.0);
        assert!(cmd.is_stopped());
    }

    // ── Mecanum-specific tests ─────────────────────────────────────

    #[test]
    fn mecanum_strafe_to_lateral_target() {
        let mut p = planner(KinematicsModel::Mecanum);
        // Target is directly to the robot's left (+y in world, robot facing +x)
        p.set_waypoints(vec![Waypoint::new(0.0, 2.0)]);
        let cmd = p.compute_velocity(0.0, 0.0, 0.0);
        // Should produce significant lateral velocity
        assert!(
            cmd.lateral.abs() > 0.1,
            "Mecanum should strafe, got lateral={}",
            cmd.lateral,
        );
        // Linear should be small since target is perpendicular
        assert!(
            cmd.lateral.abs() > cmd.linear.abs(),
            "lateral ({}) should dominate linear ({})",
            cmd.lateral,
            cmd.linear,
        );
    }

    #[test]
    fn mecanum_forward_target_no_strafe() {
        let mut p = planner(KinematicsModel::Mecanum);
        // Target is directly ahead
        p.set_waypoints(vec![Waypoint::new(2.0, 0.0)]);
        let cmd = p.compute_velocity(0.0, 0.0, 0.0);
        assert!(cmd.linear > 0.5, "should drive forward");
        assert!(cmd.lateral.abs() < 0.01, "no strafing needed");
    }

    #[test]
    fn mecanum_diagonal_target() {
        let mut p = planner(KinematicsModel::Mecanum);
        // Target at 45° (forward + left)
        p.set_waypoints(vec![Waypoint::new(2.0, 2.0)]);
        let cmd = p.compute_velocity(0.0, 0.0, 0.0);
        // Both forward and lateral should be significant
        assert!(cmd.linear > 0.1, "forward component needed");
        assert!(cmd.lateral > 0.1, "lateral component needed");
    }

    #[test]
    fn differential_ignores_lateral() {
        let mut p = planner(KinematicsModel::Differential);
        // Target is to the side — differential must turn, not strafe
        p.set_waypoints(vec![Waypoint::new(0.0, 2.0)]);
        let cmd = p.compute_velocity(0.0, 0.0, 0.0);
        // RATIONALE: architectural contract — differential kinematics MUST
        //            emit literal `0.0` for the lateral axis.
        #[allow(clippy::float_cmp)]
        {
            assert_eq!(
                cmd.lateral, 0.0,
                "differential should never produce lateral"
            );
        }
    }

    // ── Arrival deceleration tests ─────────────────────────

    #[test]
    fn arrival_decel_reduces_speed_near_goal() {
        let mut p = planner(KinematicsModel::Differential);
        let profile = DriveProfile::for_method(DriveMethod::Straight);
        p.set_arrival_profile(profile);
        p.set_waypoints(vec![Waypoint::new(10.0, 0.0)]);

        // Far away — should not be limited much.
        let far_cmd = p.compute_velocity(0.0, 0.0, 0.0);

        // Close to goal — should be slower.
        let near_cmd = p.compute_velocity(9.7, 0.0, 0.0);

        assert!(
            near_cmd.linear < far_cmd.linear,
            "near goal ({}) should be slower than far ({})",
            near_cmd.linear,
            far_cmd.linear,
        );
    }

    #[test]
    fn arrival_decel_disabled_by_default() {
        let mut p = planner(KinematicsModel::Differential);
        p.set_waypoints(vec![Waypoint::new(10.0, 0.0)]);

        // Without arrival profile: close = at threshold → ZERO,
        // but 0.3m away should still produce proportional velocity.
        let cmd = p.compute_velocity(9.7, 0.0, 0.0);
        // This just runs normal proportional control, no arrival cap.
        assert!(
            cmd.linear > 0.0,
            "should produce velocity without arrival profile"
        );
    }

    #[test]
    fn arrival_decel_clear_profile() {
        let mut p = planner(KinematicsModel::Differential);
        let profile = DriveProfile::for_method(DriveMethod::Straight);
        p.set_arrival_profile(profile);
        p.set_waypoints(vec![Waypoint::new(10.0, 0.0)]);

        let with_profile = p.compute_velocity(9.7, 0.0, 0.0);

        p.clear_arrival_profile();
        let without_profile = p.compute_velocity(9.7, 0.0, 0.0);

        // After clearing, velocity should be >= with profile.
        assert!(
            without_profile.linear >= with_profile.linear - 1e-9,
            "without profile ({}) should be >= with profile ({})",
            without_profile.linear,
            with_profile.linear,
        );
    }

    #[test]
    fn arrival_decel_mecanum_lateral_capped() {
        let mut p = planner(KinematicsModel::Mecanum);
        let profile = DriveProfile::for_method(DriveMethod::Straight);
        let decel = profile.linear_decel;
        let min_speed = profile.min_linear_speed;
        p.set_arrival_profile(profile);
        // Target is directly to the side, close.
        p.set_waypoints(vec![Waypoint::new(0.0, 0.3)]);

        let cmd = p.compute_velocity(0.0, 0.0, 0.0);
        // Lateral should be capped by arrival deceleration.
        let limit = crate::motion::arrival_speed_limit(0.3, decel, min_speed);
        assert!(
            cmd.lateral.abs() <= limit + 1e-6,
            "lateral ({}) should be <= limit ({})",
            cmd.lateral.abs(),
            limit,
        );
    }
}
