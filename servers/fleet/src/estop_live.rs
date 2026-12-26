//! The fleet's emergency stops as the console reads them, and what it asks of them.
//! See ADR-088.
//!
//! Times are Unix ms by the clock of the frame's `wall_time_ms`.

use probe_fleet_interface::StopKeeps;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::estop_latch::{LatchState, Stop, StopActorKind};

/// Where the fleet's emergency stops stand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum EstopPhase {
    /// No stop, or everyone who goes on by themselves after the last one has.
    #[default]
    None,
    /// A stop of the whole fleet is in force, or stops of single robots alone.
    Engaged,
    /// A stop is released, and none of the whole fleet is in force. Its robots stand until the
    /// resume, which is taken in this phase and no other.
    Released,
    /// Resumed, and a robot that goes on by itself still stands.
    Resuming,
}

/// Why a robot of a released stop still stands, or one of a stop in force may not.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum StandReason {
    /// Its key is not on automatic: a person has it.
    NotAutomatic,
    /// It stands in a pause a person set at it, or may have.
    PausedAtRobot,
    /// A wired emergency stop keeps it, also one let go of and not reset at the robot.
    EstopInput,
    /// Its hardware's protective stop keeps it.
    HwProtective,
    /// It has a fault, or anything else only a person at it can clear.
    Fault,
    /// It did not let go of the stop, or did not go on when told to: one that does not know
    /// the request, or does not answer.
    ReleaseRefused,
    /// Something is in its protective field. It goes on once that is clear.
    FieldOccupied,
    /// It waits for the fleet's word: traffic or an update holds it, or the word is on its
    /// way.
    Traffic,
    /// It warns before it sets off.
    StartWarning,
    /// The fleet does not hear it. It is judged again once it does.
    Offline,
    /// A stop is in force on it, and it goes on reporting without saying that it stopped: it
    /// may be driving. Someone has to stop it at the robot.
    StopNotTaken,
    /// A stop is in force on it, and the fleet has not heard it say that it stopped: it does
    /// not hear the robot, which may be driving to the end of what it was let drive.
    StopUnconfirmed,
}

impl StandReason {
    /// Whether the robot goes on without a person going to it, and without being heard again
    /// first.
    #[must_use]
    pub const fn passes(self) -> bool {
        matches!(
            self,
            Self::FieldOccupied | Self::Traffic | Self::StartWarning
        )
    }
}

impl From<StopKeeps> for StandReason {
    fn from(keeps: StopKeeps) -> Self {
        match keeps {
            StopKeeps::EstopInput => Self::EstopInput,
            StopKeeps::HwProtective => Self::HwProtective,
            StopKeeps::Fault => Self::Fault,
        }
    }
}

/// Who set a stop.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, ToSchema)]
pub struct EstopActor {
    pub kind: StopActorKind,
    /// User id of a person.
    pub sub: Option<String>,
    pub role: Option<String>,
}

/// One emergency stop in force.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, ToSchema)]
pub struct EstopStop {
    /// What `POST /estop/release` names it by.
    pub id: Uuid,
    /// `fleet`, or `robot` with `robot_id`.
    pub scope: String,
    pub robot_id: Option<Uuid>,
    pub by: EstopActor,
    /// `immediate_stop` (a solution stopped the fleet), `robot_stopped_by_person`,
    /// `robot_emergency_stop` (kept by an earlier build) or `unknown`.
    pub cause: String,
    pub since_ms: u64,
}

impl From<&Stop> for EstopStop {
    fn from(stop: &Stop) -> Self {
        Self {
            id: stop.id,
            scope: stop.scope.name().to_owned(),
            robot_id: stop.scope.robot(),
            by: EstopActor {
                kind: stop.by.kind,
                sub: stop.by.sub.clone(),
                role: stop.by.role.clone(),
            },
            cause: stop.cause.code().to_owned(),
            since_ms: stop.since_ms,
        }
    }
}

/// A robot that still stands, or may not have stopped, and why.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, ToSchema)]
pub struct EstopStanding {
    pub robot_id: Uuid,
    pub reason: StandReason,
}

/// The fleet's emergency stops.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, ToSchema)]
pub struct EstopLive {
    pub phase: EstopPhase,
    /// The stops in force, oldest first, in any phase: a robot's own stop outlasts the release
    /// and the resume of the others.
    pub stops: Vec<EstopStop>,
    /// User id of who made the last release.
    pub released_by: Option<String>,
    pub released_ms: Option<u64>,
    /// User id of who made the last resume.
    pub resumed_by: Option<String>,
    pub resumed_ms: Option<u64>,
    /// The robots of released stops that do not stand for the resume alone, or after it have
    /// not gone on, and those of stops in force not known to have stopped (`stop_not_taken`,
    /// `stop_unconfirmed`). Empty in the phase `none`, though a robot a person has to go to
    /// may still stand: its own alarm says so.
    pub standing: Vec<EstopStanding>,
}

impl EstopLive {
    /// `state` with the robots that stand; `resuming` while one of them goes on by itself.
    #[must_use]
    pub fn of(state: &LatchState, standing: Vec<EstopStanding>, resuming: bool) -> Self {
        let stops: Vec<EstopStop> = state.in_force().map(Into::into).collect();
        let phase = if state.fleet_stopped() {
            EstopPhase::Engaged
        } else if state.awaits_resume() {
            EstopPhase::Released
        } else if resuming {
            EstopPhase::Resuming
        } else if !stops.is_empty() {
            EstopPhase::Engaged
        } else {
            EstopPhase::None
        };
        let (released, resumed) = (state.released.as_ref(), state.resumed.as_ref());
        Self {
            phase,
            stops,
            released_by: released.map(|deed| deed.by.sub.clone()),
            released_ms: released.map(|deed| deed.at_ms),
            resumed_by: resumed.map(|deed| deed.by.sub.clone()),
            resumed_ms: resumed.map(|deed| deed.at_ms),
            standing: if phase == EstopPhase::None {
                Vec::new()
            } else {
                standing
            },
        }
    }
}

/// `POST /estop/release` body. An empty body releases every stop.
#[derive(Clone, Copy, Debug, Default, serde::Deserialize, ToSchema)]
pub struct ReleaseEstop {
    /// The stop to release; every one in force where it is left out.
    #[serde(default)]
    pub stop_id: Option<Uuid>,
}

/// Answer to `POST /robots/{id}/estop`: the stop in force on the robot from now on.
#[derive(Clone, Copy, Debug, serde::Serialize, ToSchema)]
pub struct RobotStopped {
    pub stop_id: Uuid,
}
