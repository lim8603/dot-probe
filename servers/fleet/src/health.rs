//! Consistent-tick robot health snapshot (RSK-011).

use serde::{Deserialize, Serialize};

/// Fleet-level readiness grade for a robot.
///
/// # ⚠ Retired as a judgement (TASK-166 ③ ⓓ)
///
/// This enum used to answer *"may we use this robot"*, and it answered it by
/// carrying three different axes at once: an abnormality (`Critical`), a battery
/// level (`Degraded`), and **whether we were hearing from the robot at all**
/// (`Offline`). The roster read its verdict, which is how the operating mode
/// never reached the screen — there was no room for it in a grade.
///
/// Nothing judges with it any more. Work assignment is
/// [`RobotSnapshot::is_available`](crate::snapshot::RobotSnapshot::is_available)
/// and the roster derives from the axes directly ([`crate::wire`]); the
/// communication fact went back to a field of its own
/// (`RobotSnapshot::reported`). The value still rides the wire for one release so
/// old rewind segments keep replaying, and slice ④ takes that field out with the
/// screen.
///
/// The **name** is not being retired — it is booked for a part-life KPI (battery
/// `SoH`, motor hours, consumable counters) whose first input already exists in
/// `probe-device`. Two steps, in that order: retire the meaning, then build the
/// new one, so no period has one name carrying both.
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
        assert!((snap.battery - 1.0).abs() < f64::EPSILON);
    }

    /// A robot we have never heard from defaults to `Offline` rather than to the
    /// enum's own `Nominal` default — silence must not read as health.
    #[test]
    fn default_is_offline_not_nominal() {
        assert_eq!(RobotHealthSnapshot::default().grade, HealthGrade::Offline);
    }
}
