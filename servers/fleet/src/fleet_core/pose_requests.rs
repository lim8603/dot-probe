//! The places people send to robots that do not know where they are, or know it wrong, and
//! what each robot said to the last one. The fleet passes the place on, shows the answer and
//! records both: whether to take it is the robot's to decide. See ADR-011.
//!
//! They are not kept through a restart. Where a person saw the robot before one says little
//! of where it stands after, so nothing is sent again.

use std::time::{Duration, Instant};

use probe_fleet_interface::{PoseAnswer, PoseOff, PoseRefusal, PoseRefused};

use super::{FleetCore, ProbeEvent, Uuid};
use crate::clock;
use crate::snapshot::PoseBlock;

/// How long a robot may take to say anything to a place it was sent.
pub const POSE_ANSWER_WITHIN: Duration = Duration::from_secs(10);
/// How long it may take, from when it was sent, once it said that it is at it.
const POSE_DONE_WITHIN: Duration = Duration::from_mins(1);

/// Where a sent place stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PoseRequestState {
    /// On its way: the robot has not said a word of it.
    Sent,
    /// The robot has it and looks for itself by it. Not every robot says so.
    Working,
    /// The robot took it. Whether it found itself, `localized` says.
    Taken,
    /// The robot did not take it.
    Refused,
    /// No answer came in time: 10 s, or 60 s where the robot was at it.
    NoAnswer,
}

impl PoseRequestState {
    /// The name it has in the frame and in the operations history.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Sent => "sent",
            Self::Working => "working",
            Self::Taken => "taken",
            Self::Refused => "refused",
            Self::NoAnswer => "no_answer",
        }
    }

    const fn is_open(self) -> bool {
        matches!(self, Self::Sent | Self::Working)
    }
}

/// Who sent a place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoseSender {
    /// User id.
    pub sub: String,
    pub role: String,
}

/// The place last sent to a robot, and what became of it.
#[derive(Debug, Clone, PartialEq)]
pub struct PoseRequest {
    pub id: Uuid,
    /// m.
    pub x: f64,
    /// m.
    pub y: f64,
    /// rad.
    pub theta: f64,
    /// User id of who sent it.
    pub by: String,
    /// Unix ms by the fleet host's clock.
    pub sent_ms: u64,
    /// When the robot took or refused it, by the same clock.
    pub answered_ms: Option<u64>,
    pub state: PoseRequestState,
    /// What the robot said as it refused; empty otherwise.
    pub refused: PoseRefused,
    sent_at: Instant,
}

impl FleetCore {
    /// Notes that `by` sends `robot` the place `(x, y, theta)`, in place of the one sent
    /// before, and returns the request's id. With the robot `blocked` it is not to be sent,
    /// and is over at once: refused where the robot takes none, without an answer where
    /// nobody hears it.
    pub fn note_pose_sent(
        &mut self,
        robot: Uuid,
        (x, y, theta): (f64, f64, f64),
        by: PoseSender,
        blocked: Option<PoseBlock>,
    ) -> Uuid {
        let id = Uuid::new_v4();
        self.append(ProbeEvent::RobotPoseSent {
            envelope: self.envelope(),
            robot_id: robot.to_string(),
            request_id: id.to_string(),
            by: by.sub.clone(),
            role: by.role,
            x,
            y,
            theta,
        });
        let request = PoseRequest {
            id,
            x,
            y,
            theta,
            by: by.sub,
            sent_ms: wall_ms(),
            answered_ms: None,
            state: PoseRequestState::Sent,
            refused: PoseRefused::default(),
            sent_at: clock::now(),
        };
        self.pose_requests.insert(robot, request);
        match blocked {
            Some(PoseBlock::NotSupported) => {
                let refused = PoseRefused::because(PoseRefusal::NotSupported);
                self.pose_answered(robot, id, PoseAnswer::Refused(refused));
            }
            Some(PoseBlock::Offline) => self.end_pose_request(robot, PoseRequestState::NoAnswer),
            None => {}
        }
        id
    }

    /// `robot` said `answer` to the request `id`. Nothing of one that is over, or that
    /// another took the place of.
    pub fn pose_answered(&mut self, robot: Uuid, id: Uuid, answer: PoseAnswer) {
        let request = self.pose_requests.get_mut(&robot);
        let Some(request) = request.filter(|r| r.id == id && r.state.is_open()) else {
            return;
        };
        let state = match answer {
            PoseAnswer::Working => {
                request.state = PoseRequestState::Working;
                return;
            }
            PoseAnswer::Taken => PoseRequestState::Taken,
            PoseAnswer::Refused(refused) => {
                request.refused = refused;
                PoseRequestState::Refused
            }
        };
        request.answered_ms = Some(wall_ms());
        self.end_pose_request(robot, state);
    }

    /// Ends the requests whose robots let the time for an answer pass.
    pub fn end_unanswered_poses(&mut self) {
        let late = |request: &PoseRequest| {
            let within = match request.state {
                PoseRequestState::Sent => POSE_ANSWER_WITHIN,
                PoseRequestState::Working => POSE_DONE_WITHIN,
                _ => return false,
            };
            clock::since(request.sent_at) >= within
        };
        let requests = self.pose_requests.iter();
        let mut over: Vec<Uuid> = requests
            .filter(|(_, r)| late(r))
            .map(|(id, _)| *id)
            .collect();
        over.sort_unstable();
        for robot in over {
            self.end_pose_request(robot, PoseRequestState::NoAnswer);
        }
    }

    /// The place last sent to `robot`; `None` where none was since the fleet started.
    #[must_use]
    pub fn pose_request_of(&self, robot: Uuid) -> Option<&PoseRequest> {
        self.pose_requests.get(&robot)
    }

    fn end_pose_request(&mut self, robot: Uuid, state: PoseRequestState) {
        let Some(request) = self.pose_requests.get_mut(&robot) else {
            return;
        };
        request.state = state;
        let PoseRefused { refusal, off, text } = request.refused.clone();
        let request_id = request.id.to_string();
        self.append(ProbeEvent::RobotPoseAnswered {
            envelope: self.envelope(),
            robot_id: robot.to_string(),
            request_id,
            state: state.name().to_owned(),
            refusal: refusal.map(|refusal| refusal.code().to_owned()),
            off_mm: off.map(|PoseOff { mm, .. }| mm),
            off_mrad: off.map(|PoseOff { mrad, .. }| mrad),
            text,
        });
    }
}

fn wall_ms() -> u64 {
    u64::try_from(clock::wall_ms()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::super::tests::core_with_world as core;
    use super::*;

    fn robot() -> Uuid {
        Uuid::from_u128(1)
    }

    fn sent(core: &mut FleetCore, blocked: Option<PoseBlock>) -> Uuid {
        let by = PoseSender {
            sub: "u-1".to_owned(),
            role: "Operator".to_owned(),
        };
        core.note_pose_sent(robot(), (1.0, 2.0, 0.5), by, blocked)
    }

    fn state(core: &FleetCore) -> PoseRequestState {
        core.pose_request_of(robot()).expect("one was sent").state
    }

    /// The state each answer in the events left was recorded with.
    fn recorded(core: &mut FleetCore) -> Vec<String> {
        let events = core.take_events().into_iter();
        let answered = events.filter_map(|event| match event {
            ProbeEvent::RobotPoseAnswered { state, .. } => Some(state),
            _ => None,
        });
        answered.collect()
    }

    #[test]
    fn a_state_is_named_alike_in_the_frame_and_in_the_history() {
        for state in [
            PoseRequestState::Sent,
            PoseRequestState::Working,
            PoseRequestState::Taken,
            PoseRequestState::Refused,
            PoseRequestState::NoAnswer,
        ] {
            assert_eq!(serde_json::to_value(state).unwrap(), state.name());
        }
    }

    #[test]
    fn a_place_is_recorded_as_sent_and_as_answered() {
        let mut core = core();
        let id = sent(&mut core, None);
        assert_eq!(state(&core), PoseRequestState::Sent);
        let refused = PoseRefused {
            off: Some(PoseOff {
                mm: 2_400,
                mrad: 100,
            }),
            ..PoseRefused::because(PoseRefusal::TooFar)
        };
        core.pose_answered(robot(), id, PoseAnswer::Refused(refused.clone()));
        let request = core.pose_request_of(robot()).unwrap();
        assert_eq!(request.state, PoseRequestState::Refused);
        assert_eq!(request.refused, refused);
        assert!(request.answered_ms >= Some(request.sent_ms));

        let events = core.take_events();
        let [sent, answered] = &events[..] else {
            panic!("{events:?}")
        };
        assert!(matches!(
            sent,
            ProbeEvent::RobotPoseSent { robot_id, request_id, by, role, x, .. }
                if *robot_id == robot().to_string() && *request_id == id.to_string()
                    && by == "u-1" && role == "Operator" && (*x - 1.0).abs() < 1e-9
        ));
        assert!(matches!(
            answered,
            ProbeEvent::RobotPoseAnswered {
                request_id, state, refusal: Some(refusal),
                off_mm: Some(2_400), off_mrad: Some(100), text: None, ..
            } if *request_id == id.to_string() && state == "refused" && refusal == "pose_too_far"
        ));
    }

    #[tokio::test(start_paused = true)]
    async fn a_robot_that_does_not_answer_in_time_has_not_answered() {
        let mut core = core();
        for (works, within) in [(false, POSE_ANSWER_WITHIN), (true, POSE_DONE_WITHIN)] {
            let id = sent(&mut core, None);
            if works {
                core.pose_answered(robot(), id, PoseAnswer::Working);
            }
            let open = state(&core);
            let last = Duration::from_millis(1);
            tokio::time::advance(within.saturating_sub(last)).await;
            core.end_unanswered_poses();
            assert_eq!(state(&core), open);
            tokio::time::advance(last).await;
            core.end_unanswered_poses();
            core.end_unanswered_poses();
            assert_eq!(state(&core), PoseRequestState::NoAnswer);
            assert_eq!(recorded(&mut core), ["no_answer"]);

            core.pose_answered(robot(), id, PoseAnswer::Taken);
            assert_eq!(state(&core), PoseRequestState::NoAnswer, "too late");
            assert_eq!(
                core.pose_request_of(robot()).unwrap().answered_ms,
                None,
                "nothing was answered"
            );
            assert_eq!(recorded(&mut core), Vec::<String>::new());
        }
    }

    #[test]
    fn an_answer_to_a_place_another_took_the_place_of_is_left() {
        let mut core = core();
        let first = sent(&mut core, None);
        let second = sent(&mut core, None);
        core.pose_answered(robot(), first, PoseAnswer::Taken);
        assert_eq!(state(&core), PoseRequestState::Sent);
        core.pose_answered(robot(), second, PoseAnswer::Working);
        core.pose_answered(robot(), second, PoseAnswer::Taken);
        assert_eq!(state(&core), PoseRequestState::Taken);
        assert_eq!(recorded(&mut core), ["taken"]);
    }

    #[test]
    fn a_place_that_cannot_be_sent_is_over_at_once() {
        let mut core = core();
        sent(&mut core, Some(PoseBlock::NotSupported));
        assert_eq!(state(&core), PoseRequestState::Refused);
        let request = core.pose_request_of(robot()).unwrap();
        let not_supported = PoseRefused::because(PoseRefusal::NotSupported);
        assert_eq!(request.refused, not_supported);
        sent(&mut core, Some(PoseBlock::Offline));
        assert_eq!(state(&core), PoseRequestState::NoAnswer);
        assert_eq!(recorded(&mut core), ["refused", "no_answer"]);
    }
}
