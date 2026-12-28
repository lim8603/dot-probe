//! Robot health as one value the Fleet tick reads atomically.

use serde::{Deserialize, Serialize};

/// Fleet-level health grade for a robot.
///
/// # ⚠ No longer a judgement
///
/// A grade that carried an abnormality (`Critical`), a battery level (`Degraded`),
/// and whether the robot was reporting at all (`Offline`) answered *"may we use
/// this robot"* with three axes at once, and left no room for the operating mode.
///
/// Nothing judges with it now. Work assignment is
/// [`RobotSnapshot::is_available`](crate::snapshot::RobotSnapshot::is_available),
/// the roster derives from the axes directly ([`crate::wire`]), and whether the
/// robot has reported is
/// [`RobotSnapshot::reported`](crate::snapshot::RobotSnapshot::reported).
///
/// The **name** is reserved for a part-life KPI (battery `SoH`, motor hours,
/// consumable counters) whose first input already exists in the `probe-device`
/// port. Build that meaning only after nothing reads the old one, so no period has
/// one name carrying both.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum HealthGrade {
    /// Fully operational.
    #[default]
    Nominal,
    /// Operational but impaired (e.g. low battery) — still allocatable.
    Degraded,
    /// The robot reports an abnormality.
    Critical,
    /// Never reported.
    Offline,
}

/// A robot's health as a single value the Fleet tick reads atomically.
///
/// The whole snapshot is replaced at once, so a tick never observes a mix of two
/// reports. It carries what `FleetInterfacePort` reports today: the grade and the
/// battery.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RobotHealthSnapshot {
    /// Overall readiness grade.
    pub grade: HealthGrade,
    /// Battery state of charge (0.0 – 1.0). `None` = not known.
    pub battery: Option<f64>,
}

impl RobotHealthSnapshot {
    /// A fully-healthy snapshot at full battery.
    #[must_use]
    pub fn nominal() -> Self {
        Self {
            grade: HealthGrade::Nominal,
            battery: Some(1.0),
        }
    }

    /// An offline snapshot (unknown state / not communicating).
    #[must_use]
    pub fn offline() -> Self {
        Self {
            grade: HealthGrade::Offline,
            battery: None,
        }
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
    fn nominal_is_a_full_battery() {
        let snap = RobotHealthSnapshot::nominal();
        assert_eq!(snap.grade, HealthGrade::Nominal);
        assert_eq!(snap.battery, Some(1.0));
    }

    /// A robot we have never heard from defaults to `Offline` rather than to the
    /// enum's own `Nominal` default — silence must not read as health.
    #[test]
    fn default_is_offline_not_nominal() {
        assert_eq!(RobotHealthSnapshot::default().grade, HealthGrade::Offline);
    }
}
