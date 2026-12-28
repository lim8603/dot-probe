use thiserror::Error;

use crate::state::{RobotFaultState, RobotModeState, RobotRunState};

/// Errors produced by the robot domain logic.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum RobotError {
    #[error("invalid state transition: {from} → {to}")]
    InvalidTransition {
        from: RobotRunState,
        to: RobotRunState,
    },

    /// Cannot accept work. Carries all three axes.
    ///
    /// Carrying only the run state would make "manual, turn the key" and "busy, wait" read
    /// the same, though the operator must do opposite things. `Self::dispatch_blocker`
    /// names the axis that blocked.
    #[error("cannot accept work — blocked by {}", Self::dispatch_blocker(*mode, *fault, *run))]
    NotDispatchable {
        /// Operating mode at the time.
        mode: RobotModeState,
        /// Fault state at the time.
        fault: RobotFaultState,
        /// Run state at the time.
        run: RobotRunState,
    },

    #[error("no waypoints set")]
    NoWaypoints,

    /// A leg of the path cannot be driven; refused before anything moved.
    #[error("path cannot be driven: {0}")]
    PathNotDrivable(crate::path_follower::PathFault),

    #[error("safety alarm: {0}")]
    SafetyAlarm(crate::types::AlarmGrade),

    #[error("robot error: {0}")]
    Other(String),
}

impl RobotError {
    /// Names in one phrase which of the three axes blocked.
    ///
    /// The order matches the Fleet roster: mode, then fault, then run. A robot in human
    /// hands is what people must know first (personnel detection may be muted in manual
    /// mode), then a fault, and last "just busy". Unlike the Fleet there is no connectivity
    /// axis: the runtime is the robot and cannot lose contact with itself.
    fn dispatch_blocker(
        mode: RobotModeState,
        fault: RobotFaultState,
        run: RobotRunState,
    ) -> String {
        if !mode.is_automatic() {
            format!("operating mode ({mode})")
        } else if !fault.is_clear() {
            format!("fault ({fault})")
        } else {
            format!("run state ({run})")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_all_variants() {
        let cases: Vec<(RobotError, &str)> = vec![
            (
                RobotError::InvalidTransition {
                    from: RobotRunState::Idle,
                    to: RobotRunState::Avoiding,
                },
                "invalid state transition: Idle → Avoiding",
            ),
            (RobotError::NoWaypoints, "no waypoints set"),
            (RobotError::Other("test".into()), "robot error: test"),
            (
                RobotError::SafetyAlarm(crate::types::AlarmGrade::Emergency),
                "safety alarm: Emergency",
            ),
        ];
        for (err, expected) in cases {
            assert_eq!(err.to_string(), expected);
        }
    }

    /// The refusal names the axis that blocked: "manual" and "busy" call for opposite
    /// operator actions (turn the key or wait).
    #[test]
    fn the_refusal_names_the_axis_that_blocked() {
        let cases = [
            (
                RobotModeState::Manual,
                RobotFaultState::None,
                RobotRunState::Idle,
                "cannot accept work — blocked by operating mode (Manual)",
            ),
            (
                RobotModeState::Automatic,
                RobotFaultState::EmergencyStop,
                RobotRunState::Idle,
                "cannot accept work — blocked by fault (EmergencyStop)",
            ),
            (
                RobotModeState::Automatic,
                RobotFaultState::None,
                RobotRunState::Navigating,
                "cannot accept work — blocked by run state (Navigating)",
            ),
        ];
        for (mode, fault, run, expected) in cases {
            let err = RobotError::NotDispatchable { mode, fault, run };
            assert_eq!(err.to_string(), expected);
        }
    }

    /// When several axes block, the order is mode, fault, run: a robot in human hands
    /// comes first (personnel detection may be muted in that mode).
    #[test]
    fn the_mode_is_named_first_when_several_block() {
        let err = RobotError::NotDispatchable {
            mode: RobotModeState::Maintenance,
            fault: RobotFaultState::Fault,
            run: RobotRunState::Navigating,
        };
        assert_eq!(
            err.to_string(),
            "cannot accept work — blocked by operating mode (Maintenance)"
        );
    }
}
