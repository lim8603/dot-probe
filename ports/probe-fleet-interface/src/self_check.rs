//! What a robot checks of itself and how far it has got: its start-up self test
//! and the behaviour checks it runs at set times.
//!
//! Shown, never judged. Work is kept from a robot under check by its run state
//! (start-up) and by the task end it holds back (after a charge), and what a
//! failed or unconfirmed step means is its alarm's, which the robot raises
//! beside it. Judging it here as well would give mixed versions two answers.
//! See ADR-090.

use serde::{Deserialize, Serialize};

/// The check a robot is running, or the last one it finished, which stays until
/// the next one starts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelfCheck {
    /// When the robot runs it.
    pub occasion: CheckOccasion,
    /// `false` while it runs.
    pub finished: bool,
    /// In the order the robot runs them. A step its model does not run is not
    /// listed, so a missing step is never a skipped one.
    #[serde(default)]
    pub steps: Vec<CheckStep>,
}

/// When a robot checks itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum CheckOccasion {
    /// As it starts up, before it takes work.
    Boot,
    /// After a charge, before it leaves the charger.
    AfterCharge,
    /// A value this build does not know.
    Unknown,
}

/// One step of a check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckStep {
    /// What the step checks.
    pub item: CheckItem,
    /// How far it has got.
    pub state: CheckStepState,
    /// The alarm code the step raised, when it failed or was not confirmed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// The devices that have not answered yet, by their names in the robot's
    /// model, while the robot waits for every fitted device's first answer.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waiting_for: Vec<String>,
    /// How long the running step has run, ms. A length on the robot's own clock,
    /// not an instant, so it needs no agreement between the two clocks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub elapsed_ms: Option<u32>,
    /// How long the running step waits before it ends unanswered, ms.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit_ms: Option<u32>,
}

/// What a step checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum CheckItem {
    /// Every fitted device's first answer.
    DevicesAnswer,
    /// The protective-stop device's own test.
    SafetySelfTest,
    /// The main contactor opens when asked.
    MainContactorOpen,
    /// The brake holds.
    BrakeHold,
    /// The brake releases and engages again.
    BrakeReleaseTest,
    /// The robot finds where it is.
    FirstPose,
    /// The charge contactor opens when asked, after a charge.
    ChargeContactorOpen,
    /// Each steering wheel turns either way and back as asked, after a charge.
    SteerDirection,
    /// A value this build does not know.
    Unknown,
}

/// How far a step has got.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum CheckStepState {
    /// Not started: it waits for the steps before it.
    Waiting,
    Running,
    Passed,
    /// It could not be done, or its answer was not seen.
    Unconfirmed,
    Failed,
    /// A value this build does not know.
    Unknown,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A check reads back the same, and the fields a step leaves out stay off
    /// the wire.
    #[test]
    fn a_check_round_trips_and_leaves_unsaid_fields_out() {
        let check = SelfCheck {
            occasion: CheckOccasion::AfterCharge,
            finished: false,
            steps: vec![
                CheckStep {
                    item: CheckItem::DevicesAnswer,
                    state: CheckStepState::Running,
                    code: None,
                    waiting_for: vec!["scanner-front".into()],
                    elapsed_ms: Some(4_000),
                    limit_ms: Some(10_000),
                },
                CheckStep {
                    item: CheckItem::ChargeContactorOpen,
                    state: CheckStepState::Waiting,
                    code: None,
                    waiting_for: Vec::new(),
                    elapsed_ms: None,
                    limit_ms: None,
                },
            ],
        };
        let json = serde_json::to_value(&check).unwrap();
        assert_eq!(
            json["steps"][1],
            serde_json::json!({"item": "ChargeContactorOpen", "state": "Waiting"})
        );
        let back: SelfCheck = serde_json::from_value(json).unwrap();
        assert_eq!(back, check);
    }
}
