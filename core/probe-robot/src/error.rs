use thiserror::Error;

use crate::state::RobotInternalState;

/// Errors produced by the robot domain logic.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum RobotError {
    #[error("invalid state transition: {from} → {to}")]
    InvalidTransition {
        from: RobotInternalState,
        to: RobotInternalState,
    },

    #[error("robot not idle, cannot dispatch (current state: {0})")]
    NotIdle(RobotInternalState),

    #[error("no waypoints set")]
    NoWaypoints,

    #[error("safety alarm: {0}")]
    SafetyAlarm(crate::types::AlarmGrade),

    #[error("robot error: {0}")]
    Other(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_all_variants() {
        let cases: Vec<(RobotError, &str)> = vec![
            (
                RobotError::InvalidTransition {
                    from: RobotInternalState::Idle,
                    to: RobotInternalState::Avoiding,
                },
                "invalid state transition: Idle → Avoiding",
            ),
            (
                RobotError::NotIdle(RobotInternalState::Navigating),
                "robot not idle, cannot dispatch (current state: Navigating)",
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
}
