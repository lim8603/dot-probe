//! Whether the robot takes new work: its state axes and its raised alarms decide, at
//! the moment the work arrives (ADR-079 Amendment 8).
//!
//! The fleet filters by the same rule from the robot's reports, but a report is a copy
//! of a moment that has passed: an alarm raised while the work was on its way reaches
//! the robot first. The robot's own answer is the final one.
//!
//! Two decisions, one built on the other:
//!
//! - [`axes`] — the run, mode and fault axes alone. The runtime checks this before it
//!   starts any path, including the next leg of work it has already taken.
//! - [`admit_work`] — the axes and the raised alarms. Checked once, when a new task is
//!   offered. An alarm raised after that is the grade-to-behaviour table's to handle (a
//!   pause holds the task, a stop ends it), so it does not refuse the legs of work
//!   already taken.
//!
//! Safety commands (emergency stop, pause, resume, cancel) and the handover are taken
//! whatever this says; nothing here is asked about them.

use std::fmt;

use crate::alarm::{ActiveAlarms, AlarmCode, AlarmTable};
use crate::state::{RobotFaultState, RobotModeState, RobotRunState};

/// Why the robot refuses new work. The variants are in the order they are checked: what
/// people must know first comes first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// Still starting up: the first pose has not been found (ADR-011).
    Initializing,
    /// Not under automatic control; a person holds the mode key elsewhere.
    NotAutomatic(RobotModeState),
    /// The fault axis is set: an emergency stop or a fault.
    Fault(RobotFaultState),
    /// Already carrying out work.
    Busy(RobotRunState),
    /// A raised alarm refuses new work: the worst of those that do.
    Alarm(AlarmCode),
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Initializing => f.write_str("starting up"),
            Self::NotAutomatic(mode) => write!(f, "not automatic ({mode})"),
            Self::Fault(fault) => write!(f, "fault axis set ({fault:?})"),
            Self::Busy(run) => write!(f, "busy ({run})"),
            Self::Alarm(code) => write!(f, "alarm {code:?} raised"),
        }
    }
}

/// Whether the state axes let the robot start work: automatic, no fault, idle.
///
/// # Errors
/// The first [`Refusal`] that applies, in the enum's order.
pub fn axes(
    run: RobotRunState,
    mode: RobotModeState,
    fault: RobotFaultState,
) -> Result<(), Refusal> {
    if run == RobotRunState::Initializing {
        return Err(Refusal::Initializing);
    }
    if !mode.is_automatic() {
        return Err(Refusal::NotAutomatic(mode));
    }
    if !fault.is_clear() {
        return Err(Refusal::Fault(fault));
    }
    if !run.is_idle() {
        return Err(Refusal::Busy(run));
    }
    Ok(())
}

/// Whether the robot takes a new task: [`axes`], then no raised alarm that refuses work
/// under `table` ([`AlarmTable::blocks_work`]).
///
/// # Errors
/// The first [`Refusal`] that applies, in the enum's order.
pub fn admit_work(
    run: RobotRunState,
    mode: RobotModeState,
    fault: RobotFaultState,
    alarms: &ActiveAlarms,
    table: &AlarmTable,
) -> Result<(), Refusal> {
    axes(run, mode, fault)?;
    match table.blocking(alarms) {
        Some(code) => Err(Refusal::Alarm(code)),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alarm::codes;

    const RUNS: [RobotRunState; 5] = [
        RobotRunState::Initializing,
        RobotRunState::Idle,
        RobotRunState::Navigating,
        RobotRunState::Avoiding,
        RobotRunState::Working,
    ];
    const MODES: [RobotModeState; 5] = [
        RobotModeState::Automatic,
        RobotModeState::SemiAutomatic,
        RobotModeState::Manual,
        RobotModeState::Maintenance,
        RobotModeState::Unknown,
    ];
    const FAULTS: [RobotFaultState; 3] = [
        RobotFaultState::None,
        RobotFaultState::Fault,
        RobotFaultState::EmergencyStop,
    ];

    #[test]
    fn only_an_idle_automatic_robot_with_no_fault_passes_the_axes() {
        for run in RUNS {
            for mode in MODES {
                for fault in FAULTS {
                    let open = run == RobotRunState::Idle
                        && mode == RobotModeState::Automatic
                        && fault == RobotFaultState::None;
                    assert_eq!(
                        axes(run, mode, fault).is_ok(),
                        open,
                        "{run} {mode} {fault:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_first_refusal_is_the_one_people_must_know_first() {
        assert_eq!(
            axes(
                RobotRunState::Initializing,
                RobotModeState::Manual,
                RobotFaultState::EmergencyStop
            ),
            Err(Refusal::Initializing)
        );
        assert_eq!(
            axes(
                RobotRunState::Navigating,
                RobotModeState::Manual,
                RobotFaultState::EmergencyStop
            ),
            Err(Refusal::NotAutomatic(RobotModeState::Manual))
        );
        assert_eq!(
            axes(
                RobotRunState::Navigating,
                RobotModeState::Automatic,
                RobotFaultState::EmergencyStop
            ),
            Err(Refusal::Fault(RobotFaultState::EmergencyStop))
        );
        assert_eq!(
            axes(
                RobotRunState::Navigating,
                RobotModeState::Automatic,
                RobotFaultState::None
            ),
            Err(Refusal::Busy(RobotRunState::Navigating))
        );
    }

    #[test]
    fn new_work_waits_for_alarms_that_refuse_it_and_not_for_the_rest() {
        let table = AlarmTable::catalog();
        let admit = |alarms: &ActiveAlarms| {
            admit_work(
                RobotRunState::Idle,
                RobotModeState::Automatic,
                RobotFaultState::None,
                alarms,
                &table,
            )
        };
        let mut alarms = ActiveAlarms::NONE;
        assert_eq!(admit(&alarms), Ok(()));
        alarms.raise(codes::LOCALIZATION_DEGRADED);
        alarms.raise(codes::BATTERY_SOC_WARNING);
        assert_eq!(admit(&alarms), Ok(()), "caution and warning let work in");
        alarms.raise(codes::LOCALIZATION_LOST);
        assert_eq!(
            admit(&alarms),
            Err(Refusal::Alarm(codes::LOCALIZATION_LOST))
        );
    }

    #[test]
    fn the_axes_are_judged_before_the_alarms() {
        let mut alarms = ActiveAlarms::NONE;
        alarms.raise(codes::LOCALIZATION_LOST);
        assert_eq!(
            admit_work(
                RobotRunState::Initializing,
                RobotModeState::Automatic,
                RobotFaultState::None,
                &alarms,
                &AlarmTable::catalog(),
            ),
            Err(Refusal::Initializing)
        );
    }
}
