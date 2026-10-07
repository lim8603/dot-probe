//! The body of a direct-communication protocol: the equipment↔robot handshake a
//! port runs.
//!
//! The body is authored and versioned as Solution master data, pinned at
//! promotion, carried to the Fleet in the world pack and handed to the robot
//! with each task. Every hop parses this one shape, so an author's protocol
//! means the same thing wherever it runs. See ADR-063 and ADR-085.

use serde::{Deserialize, Serialize};

/// Signal behaviour classes. There is no pulse/edge class: every progress
/// signal of the handshakes modelled here is level-held.
pub const BEHAVIORS: [&str; 5] = ["LEVEL_HOLD", "REQ", "STATE_MIRROR", "FAULT", "DONT_CARE"];

/// One signal line: its bit in the direction's byte and how it behaves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Signal {
    /// Bit position `0..=7` within the direction's byte.
    pub bit: u8,
    pub name: String,
    /// One of [`BEHAVIORS`].
    pub behavior: String,
}

/// The two directions' signal maps — bit layouts differ per direction.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct SignalMap {
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(required))]
    pub robot_to_equipment: Vec<Signal>,
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(required))]
    pub equipment_to_robot: Vec<Signal>,
}

/// One handshake stage: what the robot expects from the equipment, what it
/// outputs, and how long it waits before `PIO_TIMEOUT`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Stage {
    pub name: String,
    /// Equipment→robot signals expected on (names from the signal map).
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(required))]
    pub expect: Vec<String>,
    /// Robot→equipment signals driven on (names from the signal map).
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(required))]
    pub output: Vec<String>,
    /// Seconds before the stage times out.
    pub timeout_s: u32,
}

/// One fork of a bidirectional handshake (ADR-063).
///
/// The robot speaks first (the shared `stages` raise `VALID`); which way the
/// exchange then goes is the equipment's answer. `when` names the
/// equipment→robot signals that pick this branch, and `stages` carries the
/// sequence from there — the same eleven-stage shape the one-way protocols
/// use, minus the opening the branches share.
///
/// The stages are **copied in, not referenced**: a pin is one protocol, so
/// borrowing another protocol's body would spread a pin across three rows and
/// let an edit to one change the other.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Branch {
    /// Stable key — `load` · `transfer` on the seeded template.
    pub key: String,
    /// What the operator reads on the stage grid.
    pub name: String,
    /// Equipment→robot signals that send the exchange down this branch.
    /// Must not be empty, and no two branches may name the same set.
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(required))]
    pub when: Vec<String>,
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(required))]
    pub stages: Vec<Stage>,
}

/// The protocol body — the part a version snapshots.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ProtocolBody {
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(required))]
    pub signals: SignalMap,
    /// Stages every run passes through. On a one-way protocol this is the
    /// whole handshake; on a bidirectional one it is the shared opening.
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(required))]
    pub stages: Vec<Stage>,
    /// Forks that follow `stages`. Empty on a one-way protocol.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub branches: Vec<Branch>,
}
