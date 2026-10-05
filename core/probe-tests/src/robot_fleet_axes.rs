//! The robot-layer to Fleet-axis **translation lives in one place**.
//!
//! # Why two enums
//!
//! The words are the same: both sides take them from ISO 3691-4 and
//! IEC 60204-1. But **each side owns its enum**: if `probe-robot` pulled in
//! `probe-fleet-interface`, the robot domain would be tied to the control
//! port and the layer direction would invert.
//!
//! What must not happen is the values drifting apart. Drift is silent and
//! shows up only when **a real robot is reported wrongly**. So the
//! translation sits **here, in one place**, guarded by exhaustive tests,
//! because this is the only crate that sees both.
//!
//! ⚠ **No production code calls this translation today.** The robot layer
//! does not report to Fleet directly yet; the first real adapter will. For
//! now this module checks on every build that **the two vocabularies can
//! still be joined**.

// RATIONALE(`match_same_arms`): the `_ =>` arms in the three functions below
// guard **values added later** (both axes are `#[non_exhaustive]`). Their
// bodies match an existing arm because **only one side is safe**, not by
// accident; merging them would put *"unknown value"* and *"known value"* on
// one line and hide where to edit when a value is added.
#![allow(clippy::match_same_arms)]

use probe_fleet_interface::state as fleet;
use probe_robot as robot;

/// Run axis, robot to Fleet.
///
/// ⚠ **`Avoiding` is folded.** The Fleet axis has no such value: to the
/// control plane an avoiding robot is simply driving, and VDA5050 also says
/// just `driving`. Folding loses information, but **the control plane makes
/// no decision on it**: if "cannot make progress" is ever needed, it is a
/// graded condition and belongs on the alarm axis.
#[must_use]
pub fn run_state_to_fleet(run: robot::RobotRunState) -> fleet::RobotRunState {
    match run {
        robot::RobotRunState::Initializing => fleet::RobotRunState::Initializing,
        robot::RobotRunState::Idle => fleet::RobotRunState::Idle,
        // Avoiding is a phase of driving.
        robot::RobotRunState::Navigating | robot::RobotRunState::Avoiding => {
            fleet::RobotRunState::Navigating
        }
        robot::RobotRunState::Working => fleet::RobotRunState::Working,
        // `#[non_exhaustive]`: a newly added value lands here.
        _ => fleet::RobotRunState::Idle,
    }
}

/// Mode axis, robot to Fleet. **Values map 1:1.**
#[must_use]
pub fn mode_to_fleet(mode: robot::RobotModeState) -> fleet::RobotModeState {
    match mode {
        robot::RobotModeState::Automatic => fleet::RobotModeState::Automatic,
        robot::RobotModeState::SemiAutomatic => fleet::RobotModeState::SemiAutomatic,
        robot::RobotModeState::Manual => fleet::RobotModeState::Manual,
        robot::RobotModeState::Maintenance => fleet::RobotModeState::Maintenance,
        robot::RobotModeState::Unknown => fleet::RobotModeState::Unknown,
        _ => fleet::RobotModeState::Unknown,
    }
}

/// Fault axis, robot to Fleet. **Values map 1:1.**
#[must_use]
pub fn fault_to_fleet(fault: robot::RobotFaultState) -> fleet::RobotFaultState {
    match fault {
        robot::RobotFaultState::None => fleet::RobotFaultState::None,
        robot::RobotFaultState::Fault => fleet::RobotFaultState::Fault,
        robot::RobotFaultState::EmergencyStop => fleet::RobotFaultState::EmergencyStop,
        _ => fleet::RobotFaultState::Fault,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **Every** run value of the robot layer translates to a Fleet value.
    #[test]
    fn every_run_value_translates() {
        let cases = [
            (
                robot::RobotRunState::Initializing,
                fleet::RobotRunState::Initializing,
            ),
            (robot::RobotRunState::Idle, fleet::RobotRunState::Idle),
            (
                robot::RobotRunState::Navigating,
                fleet::RobotRunState::Navigating,
            ),
            (
                robot::RobotRunState::Avoiding,
                fleet::RobotRunState::Navigating,
            ),
            (robot::RobotRunState::Working, fleet::RobotRunState::Working),
        ];
        for (from, want) in cases {
            assert_eq!(run_state_to_fleet(from), want, "{from} → {want:?}");
        }
    }

    /// **No mode is folded into another.** Folding would split verdicts: folding
    /// `SemiAutomatic` into `Automatic`, for example, would make a robot that
    /// runs with human confirmation read as fully automatic in the control
    /// plane.
    #[test]
    fn no_mode_is_folded_into_another() {
        let all = [
            robot::RobotModeState::Automatic,
            robot::RobotModeState::SemiAutomatic,
            robot::RobotModeState::Manual,
            robot::RobotModeState::Maintenance,
            robot::RobotModeState::Unknown,
        ];
        let translated: Vec<_> = all.iter().map(|m| mode_to_fleet(*m)).collect();
        for (i, a) in translated.iter().enumerate() {
            for b in translated.iter().skip(i + 1) {
                assert_ne!(a, b, "two modes folded into the same value: {a:?}");
            }
        }
    }

    /// **The work-assignment verdict is the same on both sides.** That is what
    /// keeping two vocabularies must buy; if they diverge, the robot refuses
    /// while the control plane assigns (or the reverse).
    #[test]
    fn the_work_assignment_verdict_survives_translation() {
        let modes = [
            robot::RobotModeState::Automatic,
            robot::RobotModeState::SemiAutomatic,
            robot::RobotModeState::Manual,
            robot::RobotModeState::Maintenance,
            robot::RobotModeState::Unknown,
        ];
        for m in modes {
            assert_eq!(
                m.is_automatic(),
                mode_to_fleet(m).is_automatic(),
                "automatic verdict for {m} diverged in translation"
            );
        }

        let faults = [
            robot::RobotFaultState::None,
            robot::RobotFaultState::Fault,
            robot::RobotFaultState::EmergencyStop,
        ];
        for f in faults {
            assert_eq!(
                f.is_clear(),
                fault_to_fleet(f).is_clear(),
                "fault verdict for {f} diverged in translation"
            );
        }
    }

    /// A robot stopped in manual mode cannot take work **even after
    /// translation**.
    #[test]
    fn a_manual_robot_stays_unassignable_after_translation() {
        use probe_fleet_interface::types::{Capabilities, capability};
        use probe_robot::{RobotRuntime, RobotRuntimeConfig};

        let mut caps = Capabilities::new();
        caps.add(capability::NAVIGATION);
        let mut rt = RobotRuntime::new(RobotRuntimeConfig::new(uuid::Uuid::new_v4(), caps));
        rt.initialize().unwrap();
        rt.set_mode(probe_robot::RobotModeState::Manual);

        assert!(!rt.can_dispatch());
        assert!(!mode_to_fleet(rt.mode()).is_automatic());
    }
}
