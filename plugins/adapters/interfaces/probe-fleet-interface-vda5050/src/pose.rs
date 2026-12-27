//! Telling a robot where it stands, as the standard has it: the instant action
//! `initializePosition`, and what became of it. See ADR-011.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use probe_fleet_interface::{PoseAnswer, PoseGiven, PoseReceipt, PoseRefused};

use crate::link::{AGAIN_AFTER, ANSWER_WITHIN};
use crate::messages::{Action, ActionParameter, ActionStatus, State};
use crate::work::instant;

/// How long the robot may be at a place given to it, from when that was sent: the fleet waits
/// no longer for its answer.
const DONE_WITHIN: Duration = Duration::from_mins(1);

/// The name of the action, in a factsheet and in a request.
pub const INITIALIZE_POSITION: &str = "initializePosition";

/// `given` as the action of this id. `last_node` is the node the place lies at, or empty: the
/// standard has the robot take it for the last one it traversed.
#[must_use]
pub fn initialize_position(given: &PoseGiven, last_node: &str, action_id: String) -> Action {
    let parameter = |key: &str, value: serde_json::Value| ActionParameter {
        key: key.to_owned(),
        value,
    };
    let theta = given.theta.sin().atan2(given.theta.cos());
    Action {
        action_parameters: vec![
            parameter("x", given.x.into()),
            parameter("y", given.y.into()),
            parameter("theta", theta.into()),
            parameter("mapId", given.map.as_str().into()),
            parameter("lastNodeId", last_node.into()),
        ],
        ..instant(INITIALIZE_POSITION, action_id)
    }
}

/// A place the robot was given, until it answers.
pub(crate) struct Given {
    action: Action,
    since: Instant,
    sent_at: Instant,
    /// The robot listed it: it got there.
    listed: bool,
    answer: mpsc::Sender<PoseAnswer>,
}

impl Given {
    /// One sent at `now` as `action`, and where its answers will come.
    pub(crate) fn sent(action: Action, now: Instant) -> (Self, PoseReceipt) {
        let (answer, answers) = mpsc::channel();
        let given = Self {
            action,
            since: now,
            sent_at: now,
            listed: false,
            answer,
        };
        (given, PoseReceipt::due(answers))
    }

    /// Reads what `state` says of it, and says whether that is the last there is to say.
    pub(crate) fn read(&mut self, state: &State) -> bool {
        let id = &self.action.action_id;
        let mut listed = state.instant_action_states.iter();
        let Some(listed) = listed.find(|a| a.action_id == *id) else {
            return false;
        };
        let answer = match listed.action_status {
            ActionStatus::Finished => PoseAnswer::Taken,
            ActionStatus::Failed => PoseAnswer::Refused(PoseRefused {
                text: why_failed(state, id),
                ..PoseRefused::default()
            }),
            _ if self.listed => return false,
            _ => PoseAnswer::Working,
        };
        self.listed = true;
        let last = answer != PoseAnswer::Working;
        // Nobody waits for it any more where the send fails.
        let _ = self.answer.send(answer);
        last
    }

    /// The action once more, where the robot has not listed it for a while.
    pub(crate) fn once_more(&mut self, now: Instant) -> Option<Action> {
        let due = now.saturating_duration_since(self.sent_at) >= AGAIN_AFTER;
        (due && !self.listed).then(|| {
            self.sent_at = now;
            self.action.clone()
        })
    }

    /// Whether it never got to the robot, or the robot never came to the end of it, and is let
    /// go: where the robot stood by then is no word on where it stands now.
    pub(crate) fn is_lost(&self, now: Instant) -> bool {
        let within = if self.listed {
            DONE_WITHIN
        } else {
            ANSWER_WITHIN
        };
        now.saturating_duration_since(self.since) >= within
    }
}

/// Why the action failed, in the robot's words. The standard has an action's state say no
/// reason: an error that names the action does.
fn why_failed(state: &State, action_id: &str) -> Option<String> {
    let mut errors = state.errors.iter();
    let error = errors.find(|error| {
        let mut named = error.error_references.iter();
        named.any(|r| r.reference_key == "actionId" && r.reference_value == action_id)
    })?;
    let words = error.error_description.clone();
    let words = words.filter(|words| !words.is_empty());
    Some(words.unwrap_or_else(|| error.error_type.clone()))
}
