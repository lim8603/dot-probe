//! The Fleet's digital-twin view of a robot (ADR-015 §2).

use probe_fleet_interface::{RobotOperatingMode, RobotStateUpdated};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::health::{HealthGrade, RobotHealthSnapshot};

/// The latest server-side view of a robot, updated each tick during Reconcile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RobotSnapshot {
    /// Robot identifier (boundary `Uuid`).
    pub robot_id: Uuid,
    /// 2D position x (meters).
    pub x: f64,
    /// 2D position y (meters).
    pub y: f64,
    /// Orientation (radians).
    pub theta: f64,
    /// Linear velocity (m/s).
    pub velocity: f64,
    /// Reported operating mode.
    pub mode: RobotOperatingMode,
    /// Health, read atomically (RSK-011).
    pub health: RobotHealthSnapshot,
    /// The task this robot is currently executing, if any.
    pub current_task: Option<Uuid>,
}

impl RobotSnapshot {
    /// An initial snapshot for a freshly-registered robot (offline until its
    /// first state report).
    #[must_use]
    pub fn initial(robot_id: Uuid) -> Self {
        Self {
            robot_id,
            x: 0.0,
            y: 0.0,
            theta: 0.0,
            velocity: 0.0,
            mode: RobotOperatingMode::Initializing,
            health: RobotHealthSnapshot::offline(),
            current_task: None,
        }
    }

    /// Fold a reported state update into the snapshot, recomputing health.
    pub fn apply_state(&mut self, state: &RobotStateUpdated) {
        self.x = state.x;
        self.y = state.y;
        self.theta = state.theta;
        self.velocity = state.velocity;
        self.mode = state.mode;
        self.health = RobotHealthSnapshot {
            grade: grade_for(state.mode, state.battery),
            battery: state.battery,
        };
    }

    /// Whether this robot can be allocated new work right now: healthy and not
    /// already executing a task.
    #[must_use]
    pub fn is_available(&self) -> bool {
        self.health.can_accept_work() && self.current_task.is_none()
    }
}

/// Map a robot's operating mode and battery to a Fleet health grade.
fn grade_for(mode: RobotOperatingMode, battery: f64) -> HealthGrade {
    match mode {
        RobotOperatingMode::EmergencyStop | RobotOperatingMode::Fault => HealthGrade::Critical,
        _ if battery < 0.1 => HealthGrade::Degraded,
        _ => HealthGrade::Nominal,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(mode: RobotOperatingMode, battery: f64) -> RobotStateUpdated {
        let mut s = RobotStateUpdated::new(Uuid::new_v4(), 1.0, 2.0, 0.5, mode);
        s.set_battery(battery);
        s
    }

    #[test]
    fn initial_is_offline_and_unavailable() {
        let snap = RobotSnapshot::initial(Uuid::new_v4());
        assert_eq!(snap.health.grade, HealthGrade::Offline);
        assert!(!snap.is_available());
    }

    #[test]
    fn idle_healthy_robot_is_available() {
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        snap.apply_state(&state(RobotOperatingMode::Idle, 0.9));
        assert_eq!(snap.health.grade, HealthGrade::Nominal);
        assert!(snap.is_available());
    }

    #[test]
    fn busy_robot_is_unavailable() {
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        snap.apply_state(&state(RobotOperatingMode::Idle, 0.9));
        snap.current_task = Some(Uuid::new_v4());
        assert!(!snap.is_available());
    }

    #[test]
    fn fault_robot_is_critical() {
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        snap.apply_state(&state(RobotOperatingMode::Fault, 0.9));
        assert_eq!(snap.health.grade, HealthGrade::Critical);
        assert!(!snap.is_available());
    }

    #[test]
    fn low_battery_is_degraded_but_available() {
        let mut snap = RobotSnapshot::initial(Uuid::new_v4());
        snap.apply_state(&state(RobotOperatingMode::Idle, 0.05));
        assert_eq!(snap.health.grade, HealthGrade::Degraded);
        assert!(snap.is_available());
    }
}
