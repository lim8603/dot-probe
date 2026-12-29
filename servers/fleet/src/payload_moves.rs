//! Where a payload whose identity is known came to be: the lines the fleet keeps
//! for the Solution's record of each payload instance. See ADR-115.
//!
//! What makes a line is read off the mission that did it, so an order's ledger
//! row and the lines of its work are written together, and a restart that reads
//! the order back tells the same lines again under the same ids.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// What came of a payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MoveKind {
    /// A pick ended with it aboard the robot.
    Loaded,
    /// A drop ended with it where the drop goes.
    PutDown,
    /// A person settled the work and said where it is.
    Settled,
    /// Another payload was found where the order said that this one is.
    Missing,
}

impl MoveKind {
    /// As the ledger and the Solution keep it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Loaded => "loaded",
            Self::PutDown => "put_down",
            Self::Settled => "settled",
            Self::Missing => "missing",
        }
    }

    /// The id of the line of this kind that `source`, a step of a mission or a
    /// mission as a whole, makes: the same however often it is told. Steps and
    /// missions have random ids, so an id that differs from one of them by the
    /// kind alone belongs to no other line.
    #[must_use]
    pub const fn line_of(self, source: Uuid) -> Uuid {
        let kind: u128 = match self {
            Self::Loaded => 1,
            Self::PutDown => 2,
            Self::Settled => 3,
            Self::Missing => 4,
        };
        Uuid::from_u128(source.as_u128() ^ kind)
    }
}

/// Where a payload is, by what the fleet knows places as.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum MovePlace {
    /// At a port of the site.
    Port(String),
    /// At a node of the route network.
    Node(String),
    /// Aboard a robot.
    Robot(Uuid),
    /// Not known to the fleet: nobody said, or a person's own words for a place
    /// the site does not have.
    Unknown(Option<String>),
}

impl MovePlace {
    /// Its kind, as the ledger and the Solution keep it.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Port(_) => "port",
            Self::Node(_) => "node",
            Self::Robot(_) => "robot",
            Self::Unknown(_) => "unknown",
        }
    }

    /// Its id, or the words a person gave for it.
    #[must_use]
    pub fn id(&self) -> Option<String> {
        match self {
            Self::Port(id) | Self::Node(id) => Some(id.clone()),
            Self::Robot(robot) => Some(robot.to_string()),
            Self::Unknown(said) => said.clone(),
        }
    }
}

/// One line: a payload came to be at a place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayloadMove {
    /// The line's own id, the same however often the fleet tells it.
    pub id: Uuid,
    /// The payload's identifier.
    pub payload_id: String,
    /// The payload type the order names. The payload may be of another, where it is
    /// not the one the order asked for.
    pub payload_type: Option<String>,
    /// What came of it.
    pub kind: MoveKind,
    /// Where it is since.
    pub place: MovePlace,
    /// The robot that did it, or had it.
    pub robot_id: Option<Uuid>,
    /// The solution the fleet served; `None` where it served none since it started.
    pub solution_id: Option<String>,
    /// Wall clock, Unix ms, the fleet learned it: later than that of every line of the
    /// same mission before it.
    pub at_ms: u64,
    /// Whether it is a use of the payload: a robot carried it and put it down.
    pub counts: bool,
}
