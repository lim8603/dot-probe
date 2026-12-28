//! State axes of the robot layer: three of them, independent of each other.
//!
//! # Why three axes
//!
//! Run state, operating mode and fault are different questions. A value that can be
//! entered "from any state" is not a transition but a separate axis, so emergency stop
//! and fault live on [`RobotFaultState`] and manual control on [`RobotModeState`];
//! the run-state transition table has no "from anywhere" row.
//!
//! # Standard vocabulary, our own enums
//!
//! The words match `ports/probe-fleet-interface` (ISO 3691-4, IEC 60204-1 §9.2.3.5; see
//! `docs/safety/machine_safety_requirements.md`), but each layer owns its enums: the
//! robot domain depending on the fleet port would invert the layer direction. The
//! words travel through the fleet link's wire contract: the robot server writes them
//! and the conduit adapter reads them, and a test in the robot server's fleet link
//! checks that every mode and run word reaches the fleet as the same word.
//!
//! # This layer is the source, not the receiver
//!
//! The Fleet's `RobotModeState` defaults to `Unknown`: it waits for the robot to
//! report, and silence must not read as automatic. Here it is the other way round. This
//! runtime is the robot, and nobody having turned the mode key means the machine is
//! running its own program. The default is therefore [`RobotModeState::Automatic`];
//! the difference comes from the position in the stack, not an exception to the rule.

use serde::{Deserialize, Serialize};

use crate::error::RobotError;

// ── RobotRunState ───────────────────────────────────────────────────

/// What the robot is doing right now.
///
/// Every value is an ongoing activity; that is the test for belonging to this axis.
/// Conditions the robot is in (`Paused`, `Stopped`) are not activities and do not
/// belong here.
///
/// `Avoiding` exists here but not on the Fleet axis. To the Fleet an avoiding robot is
/// simply driving (VDA5050 also says `driving`), but local obstacle avoidance lives in
/// this layer, so the robot itself tracks it separately.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub enum RobotRunState {
    /// Starting up; cannot accept work yet.
    #[default]
    Initializing,
    /// Resting. The only run state that can accept work.
    Idle,
    /// Driving along a path.
    Navigating,
    /// Driving around an obstacle. A phase of navigating, but entered by the robot itself.
    Avoiding,
    /// Executing a work step (pick, drop, and so on).
    ///
    /// Nothing enters this state yet: work reaches the runtime as waypoints only. It is kept
    /// because ADR-021 already fixes the step kinds.
    Working,
}

impl RobotRunState {
    /// Returns whether the robot is carrying out work.
    #[must_use]
    pub const fn is_active(self) -> bool {
        matches!(self, Self::Navigating | Self::Working | Self::Avoiding)
    }

    /// Returns whether the run axis is in a position to accept work.
    ///
    /// This alone does not admit work: [`admission`](crate::admission) decides, from
    /// the mode and fault axes and the raised alarms as well.
    #[must_use]
    pub const fn is_idle(self) -> bool {
        matches!(self, Self::Idle)
    }

    /// Attempts a transition.
    ///
    /// # Errors
    ///
    /// [`RobotError::InvalidTransition`] when the transition is not allowed.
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

    /// Returns whether this transition is allowed.
    ///
    /// There are no "from any state" exceptions; the table below is the whole rule.
    #[must_use]
    pub const fn can_transition_to(self, target: Self) -> bool {
        matches!(
            (self, target),
            (Self::Initializing | Self::Working, Self::Idle)
                | (Self::Idle, Self::Navigating | Self::Working)
                | (Self::Navigating, Self::Avoiding | Self::Idle)
                | (Self::Avoiding, Self::Navigating | Self::Idle)
        )
    }
}

impl std::fmt::Display for RobotRunState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            Self::Initializing => "Initializing",
            Self::Idle => "Idle",
            Self::Navigating => "Navigating",
            Self::Avoiding => "Avoiding",
            Self::Working => "Working",
        };
        f.write_str(s)
    }
}

// ── RobotModeState ──────────────────────────────────────────────────

/// Operating mode: set by a person, only read by software.
///
/// ISO 3691-4 defines `automatic`, `manual` and `maintenance`; IEC 60204-1 §9.2.3.5
/// requires the mode selector to be lockable in each position and to select exactly one
/// mode per position. The axis is therefore exclusive, and a feature such as "revert to
/// automatic" cannot exist.
///
/// The mode is an input, not a transition. A transition could be refused, which would
/// mean software overriding a key a person turned; as a plain field there is no way to
/// express a refusal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub enum RobotModeState {
    /// Automatic. The only value that opens work assignment.
    ///
    /// It is the default in this layer for the reason given in the module docs; the Fleet
    /// enum of the same name defaults the other way on purpose.
    #[default]
    Automatic,
    /// Semi-automatic: moves on its own but waits for human confirmation.
    SemiAutomatic,
    /// Manual: "all operations under the control of the operator" (ISO 3691-4). Personnel
    /// detection may be muted in this mode, so a person can be next to the machine without
    /// protective devices.
    Manual,
    /// Maintenance: "manual operation for maintenance purposes" (ISO 3691-4). Not a fault;
    /// reporting it as one would send people to a machine already being serviced.
    Maintenance,
    /// Not known: the mode-key reader has not been read yet, gives no position, or has
    /// fallen silent.
    Unknown,
}

impl RobotModeState {
    /// Returns whether the robot is under automatic control.
    ///
    /// An allow-list of one value, not a deny-list: a value added to the
    /// `#[non_exhaustive]` enum falls on the safe side without anyone updating a filter.
    #[must_use]
    pub const fn is_automatic(self) -> bool {
        matches!(self, Self::Automatic)
    }

    /// Returns whether people have taken the robot out of automatic: the switch reads a
    /// mode of theirs. An unknown mode says nobody did, only that it cannot be read, so
    /// what waits for people, or ends because of them, goes by this and not by
    /// [`is_automatic`](Self::is_automatic).
    #[must_use]
    pub const fn is_taken_over(self) -> bool {
        matches!(self, Self::SemiAutomatic | Self::Manual | Self::Maintenance)
    }

    /// The mode an operating switch selects; `Unknown` when it gives no position.
    #[must_use]
    pub const fn from_switch(position: Option<probe_device::SwitchPosition>) -> Self {
        match position {
            Some(probe_device::SwitchPosition::Automatic) => Self::Automatic,
            Some(probe_device::SwitchPosition::Manual) => Self::Manual,
            Some(probe_device::SwitchPosition::Maintenance) => Self::Maintenance,
            None => Self::Unknown,
        }
    }
}

impl std::fmt::Display for RobotModeState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            Self::Automatic => "Automatic",
            Self::SemiAutomatic => "SemiAutomatic",
            Self::Manual => "Manual",
            Self::Maintenance => "Maintenance",
            Self::Unknown => "Unknown",
        };
        f.write_str(s)
    }
}

// ── RobotFaultState ─────────────────────────────────────────────────

/// Abnormal condition reported by the robot.
///
/// Separate from [`RobotModeState`] because a maintenance key is not a fault and an
/// emergency stop is not a mode.
///
/// A single value, not a set. A robot can have several problems at once (which is why
/// VDA5050 carries `errors[]`), but this axis answers only "may this robot be used",
/// and that is one bit. What went wrong is the alarm axis (`AlarmGrade`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub enum RobotFaultState {
    /// No fault.
    #[default]
    None,
    /// Fault.
    Fault,
    /// Emergency stop. Wins over `Fault`: if both apply, this is what people must know first.
    EmergencyStop,
}

impl RobotFaultState {
    /// Returns whether there is no fault.
    #[must_use]
    pub const fn is_clear(self) -> bool {
        matches!(self, Self::None)
    }
}

impl std::fmt::Display for RobotFaultState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            Self::None => "None",
            Self::Fault => "Fault",
            Self::EmergencyStop => "EmergencyStop",
        };
        f.write_str(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── Run axis ─────────────────────────────────────────────────────

    #[test]
    fn init_to_idle() {
        assert_eq!(
            RobotRunState::Initializing
                .transition_to(RobotRunState::Idle)
                .unwrap(),
            RobotRunState::Idle
        );
    }

    #[test]
    fn idle_opens_navigating_and_working() {
        let s = RobotRunState::Idle;
        assert!(s.is_idle());
        assert_eq!(
            s.transition_to(RobotRunState::Navigating).unwrap(),
            RobotRunState::Navigating
        );
        assert_eq!(
            s.transition_to(RobotRunState::Working).unwrap(),
            RobotRunState::Working
        );
    }

    #[test]
    fn navigating_and_avoiding_swap_both_ways() {
        assert_eq!(
            RobotRunState::Navigating
                .transition_to(RobotRunState::Avoiding)
                .unwrap(),
            RobotRunState::Avoiding
        );
        assert_eq!(
            RobotRunState::Avoiding
                .transition_to(RobotRunState::Navigating)
                .unwrap(),
            RobotRunState::Navigating
        );
    }

    #[test]
    fn every_active_state_returns_to_idle() {
        for s in [
            RobotRunState::Navigating,
            RobotRunState::Working,
            RobotRunState::Avoiding,
        ] {
            assert!(s.is_active(), "{s} should be active");
            assert_eq!(
                s.transition_to(RobotRunState::Idle).unwrap(),
                RobotRunState::Idle,
                "{s} → Idle"
            );
        }
    }

    #[test]
    fn invalid_transitions_are_rejected() {
        // No jump from navigating straight to working.
        assert!(
            RobotRunState::Navigating
                .transition_to(RobotRunState::Working)
                .is_err()
        );
        // Nothing to avoid while idle; avoiding is a phase of navigating.
        assert!(
            RobotRunState::Idle
                .transition_to(RobotRunState::Avoiding)
                .is_err()
        );
    }

    /// No run state is reachable from every state. An "any state" row would belong to
    /// another axis; this test fails if one is added.
    #[test]
    fn no_state_is_reachable_from_everywhere() {
        let all = [
            RobotRunState::Initializing,
            RobotRunState::Idle,
            RobotRunState::Navigating,
            RobotRunState::Avoiding,
            RobotRunState::Working,
        ];
        for target in all {
            let from_all = all.iter().all(|s| s.can_transition_to(target));
            assert!(
                !from_all,
                "{target} is reachable from every state — that makes it a different axis, not a transition"
            );
        }
    }

    // ── Mode axis ────────────────────────────────────────────────────

    /// Only `Automatic` opens work assignment; the mode is a field, so there is no transition to refuse.
    #[test]
    fn only_automatic_opens_work_assignment() {
        assert!(RobotModeState::Automatic.is_automatic());
        for m in [
            RobotModeState::SemiAutomatic,
            RobotModeState::Manual,
            RobotModeState::Maintenance,
            RobotModeState::Unknown,
        ] {
            assert!(!m.is_automatic(), "{m} must not open work assignment");
        }
    }

    /// A mode nobody can read is neither automatic nor people taking the robot over.
    #[test]
    fn people_take_the_robot_over_by_a_mode_the_switch_reads() {
        for m in [
            RobotModeState::SemiAutomatic,
            RobotModeState::Manual,
            RobotModeState::Maintenance,
        ] {
            assert!(m.is_taken_over(), "{m}");
        }
        assert!(!RobotModeState::Automatic.is_taken_over());
        assert!(!RobotModeState::Unknown.is_taken_over());
    }

    /// This layer is the source, so its default is the opposite of the Fleet's (see the module docs).
    #[test]
    fn this_layer_defaults_to_automatic_because_it_is_the_source() {
        assert_eq!(RobotModeState::default(), RobotModeState::Automatic);
    }

    // ── Fault axis ───────────────────────────────────────────────────

    #[test]
    fn only_none_is_clear() {
        assert!(RobotFaultState::None.is_clear());
        assert!(!RobotFaultState::Fault.is_clear());
        assert!(!RobotFaultState::EmergencyStop.is_clear());
        assert_eq!(RobotFaultState::default(), RobotFaultState::None);
    }

    #[test]
    fn display() {
        assert_eq!(RobotRunState::Navigating.to_string(), "Navigating");
        assert_eq!(RobotModeState::Manual.to_string(), "Manual");
        assert_eq!(RobotFaultState::EmergencyStop.to_string(), "EmergencyStop");
    }
}
