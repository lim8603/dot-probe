use serde::{Deserialize, Serialize};

use crate::error::RobotError;

/// Robot internal state machine (`domain_model` §3.5).
///
/// State transitions are guarded — invalid transitions return [`RobotError::InvalidTransition`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RobotInternalState {
    Initializing,
    Idle,
    Navigating,
    Working,
    Avoiding,
    ManualControl,
    EmergencyStop,
    Fault,
}

impl RobotInternalState {
    /// Check if the robot can accept a new task dispatch.
    #[must_use]
    pub fn can_dispatch(&self) -> bool {
        *self == Self::Idle
    }

    /// Check if the robot is currently executing a task.
    #[must_use]
    pub fn is_active(&self) -> bool {
        matches!(self, Self::Navigating | Self::Working | Self::Avoiding)
    }

    /// Attempt a state transition. Returns `Ok(new_state)` or an error.
    ///
    /// # Errors
    ///
    /// Returns [`RobotError::InvalidTransition`] if the transition is not allowed.
    pub fn transition_to(self, target: Self) -> Result<Self, RobotError> {
        if self.can_transition_to(target) {
            Ok(target)
        } else {
            Err(RobotError::InvalidTransition {
                from: self,
                to: target,
            })
        }
    }

    /// Check if a transition from `self` to `target` is valid.
    #[must_use]
    pub fn can_transition_to(self, target: Self) -> bool {
        // Emergency stop and fault are reachable from any state.
        if target == Self::EmergencyStop || target == Self::Fault {
            return true;
        }
        // Manual control is reachable from any active or idle state.
        if target == Self::ManualControl {
            return matches!(
                self,
                Self::Idle | Self::Navigating | Self::Working | Self::Avoiding
            );
        }

        matches!(
            (self, target),
            (
                Self::Initializing
                    | Self::Navigating
                    | Self::Working
                    | Self::Avoiding
                    | Self::EmergencyStop
                    | Self::Fault
                    | Self::ManualControl,
                Self::Idle,
            ) | (Self::Idle | Self::Avoiding, Self::Navigating)
                | (Self::Idle, Self::Working)
                | (Self::Navigating, Self::Avoiding)
        )
    }
}

impl std::fmt::Display for RobotInternalState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Initializing => write!(f, "Initializing"),
            Self::Idle => write!(f, "Idle"),
            Self::Navigating => write!(f, "Navigating"),
            Self::Working => write!(f, "Working"),
            Self::Avoiding => write!(f, "Avoiding"),
            Self::ManualControl => write!(f, "ManualControl"),
            Self::EmergencyStop => write!(f, "EmergencyStop"),
            Self::Fault => write!(f, "Fault"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn init_to_idle() {
        let s = RobotInternalState::Initializing;
        assert_eq!(
            s.transition_to(RobotInternalState::Idle).unwrap(),
            RobotInternalState::Idle
        );
    }

    #[test]
    fn idle_to_navigating() {
        let s = RobotInternalState::Idle;
        assert!(s.can_dispatch());
        assert_eq!(
            s.transition_to(RobotInternalState::Navigating).unwrap(),
            RobotInternalState::Navigating,
        );
    }

    #[test]
    fn idle_to_working() {
        let s = RobotInternalState::Idle;
        assert_eq!(
            s.transition_to(RobotInternalState::Working).unwrap(),
            RobotInternalState::Working,
        );
    }

    #[test]
    fn navigating_to_idle() {
        let s = RobotInternalState::Navigating;
        assert!(!s.can_dispatch());
        assert!(s.is_active());
        assert_eq!(
            s.transition_to(RobotInternalState::Idle).unwrap(),
            RobotInternalState::Idle
        );
    }

    #[test]
    fn navigating_to_avoiding() {
        let s = RobotInternalState::Navigating;
        assert_eq!(
            s.transition_to(RobotInternalState::Avoiding).unwrap(),
            RobotInternalState::Avoiding,
        );
    }

    #[test]
    fn avoiding_to_navigating() {
        let s = RobotInternalState::Avoiding;
        assert!(s.is_active());
        assert_eq!(
            s.transition_to(RobotInternalState::Navigating).unwrap(),
            RobotInternalState::Navigating,
        );
    }

    #[test]
    fn working_to_idle() {
        let s = RobotInternalState::Working;
        assert!(s.is_active());
        assert_eq!(
            s.transition_to(RobotInternalState::Idle).unwrap(),
            RobotInternalState::Idle
        );
    }

    #[test]
    fn emergency_stop_from_any() {
        let states = [
            RobotInternalState::Initializing,
            RobotInternalState::Idle,
            RobotInternalState::Navigating,
            RobotInternalState::Working,
            RobotInternalState::Avoiding,
            RobotInternalState::ManualControl,
            RobotInternalState::Fault,
        ];
        for s in states {
            assert!(
                s.can_transition_to(RobotInternalState::EmergencyStop),
                "{s} should transition to EmergencyStop",
            );
        }
    }

    #[test]
    fn fault_from_any() {
        let states = [
            RobotInternalState::Idle,
            RobotInternalState::Navigating,
            RobotInternalState::EmergencyStop,
        ];
        for s in states {
            assert!(s.can_transition_to(RobotInternalState::Fault));
        }
    }

    #[test]
    fn emergency_stop_to_idle() {
        let s = RobotInternalState::EmergencyStop;
        assert!(!s.can_dispatch());
        assert!(!s.is_active());
        assert_eq!(
            s.transition_to(RobotInternalState::Idle).unwrap(),
            RobotInternalState::Idle
        );
    }

    #[test]
    fn fault_to_idle() {
        let s = RobotInternalState::Fault;
        assert_eq!(
            s.transition_to(RobotInternalState::Idle).unwrap(),
            RobotInternalState::Idle
        );
    }

    #[test]
    fn manual_control_reachable_from_active_states() {
        for s in [
            RobotInternalState::Idle,
            RobotInternalState::Navigating,
            RobotInternalState::Working,
            RobotInternalState::Avoiding,
        ] {
            assert!(s.can_transition_to(RobotInternalState::ManualControl));
        }
    }

    #[test]
    fn manual_control_to_idle() {
        let s = RobotInternalState::ManualControl;
        assert_eq!(
            s.transition_to(RobotInternalState::Idle).unwrap(),
            RobotInternalState::Idle
        );
    }

    #[test]
    fn invalid_transition_rejected() {
        // Navigating → Working is not allowed
        let result = RobotInternalState::Navigating.transition_to(RobotInternalState::Working);
        assert!(result.is_err());
    }

    #[test]
    fn avoiding_to_idle() {
        let s = RobotInternalState::Avoiding;
        assert_eq!(
            s.transition_to(RobotInternalState::Idle).unwrap(),
            RobotInternalState::Idle,
        );
    }

    #[test]
    fn idle_cannot_go_to_avoiding() {
        let result = RobotInternalState::Idle.transition_to(RobotInternalState::Avoiding);
        assert!(result.is_err());
    }

    #[test]
    fn display() {
        assert_eq!(RobotInternalState::Navigating.to_string(), "Navigating");
        assert_eq!(
            RobotInternalState::EmergencyStop.to_string(),
            "EmergencyStop"
        );
    }
}
