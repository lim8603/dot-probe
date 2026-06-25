//! Consistent-tick robot health snapshot (RSK-011).

use serde::{Deserialize, Serialize};

/// Fleet-level readiness grade for a robot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum HealthGrade {
    /// Fully operational.
    #[default]
    Nominal,
    /// Operational but impaired (e.g. low battery) — still allocatable.
    Degraded,
    /// Not safe to dispatch work to (e.g. fault, emergency stop).
    Critical,
    /// Not communicating / circuit-breaker tripped.
    Offline,
}

/// A robot's health as a single value the Fleet tick reads atomically.
///
/// RSK-011: the robot's safety signals were previously spread across three
/// separate locks (`SharedSafetyState` + `SharedHealthState::envelope` +
/// `::demand`), so a sequential read during a tick could observe an
/// inconsistent mix. Bundling them into one snapshot that is replaced as a
/// whole (atomic swap) gives the tick a coherent view. The MVP carries the
/// signals available through `FleetInterfacePort` today (grade + battery);
/// `MotionEnvelope` / `HealthDemand` join this struct once the port exposes
/// them.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RobotHealthSnapshot {
    /// Overall readiness grade.
    pub grade: HealthGrade,
    /// Battery level (0.0 – 1.0).
    pub battery: f64,
}

impl RobotHealthSnapshot {
    /// A fully-healthy snapshot at full battery.
    #[must_use]
    pub fn nominal() -> Self {
        Self {
            grade: HealthGrade::Nominal,
            battery: 1.0,
        }
    }

    /// An offline snapshot (unknown state / not communicating).
    #[must_use]
    pub fn offline() -> Self {
        Self {
            grade: HealthGrade::Offline,
            battery: 0.0,
        }
    }

    /// Whether the robot may be allocated new work based on health alone.
    #[must_use]
    pub fn can_accept_work(&self) -> bool {
        matches!(self.grade, HealthGrade::Nominal | HealthGrade::Degraded)
    }
}

impl Default for RobotHealthSnapshot {
    fn default() -> Self {
        Self::offline()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nominal_can_accept_work() {
        assert!(RobotHealthSnapshot::nominal().can_accept_work());
    }

    #[test]
    fn offline_default_cannot_accept_work() {
        assert!(!RobotHealthSnapshot::default().can_accept_work());
        assert_eq!(RobotHealthSnapshot::default().grade, HealthGrade::Offline);
    }

    #[test]
    fn critical_cannot_accept_work() {
        let snap = RobotHealthSnapshot {
            grade: HealthGrade::Critical,
            battery: 0.9,
        };
        assert!(!snap.can_accept_work());
    }
}
