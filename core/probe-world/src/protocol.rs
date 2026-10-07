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
    /// What the executor must know this signal as, whatever the author named it.
    /// A name cannot carry this: a site renames `MAT` and the handshake would
    /// lose its payload sensor. Absent = an ordinary handshake signal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<SignalRole>,
}

/// A signal the executor treats by meaning rather than by stage. See ADR-085.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum SignalRole {
    /// The equipment's payload sensor (`STATE_MIRROR`). A retry is allowed only
    /// while it still reads as it did before the transfer began.
    Material,
    /// The equipment holds the handshake (`FAULT`): a stage's clock stops while
    /// it is on.
    Pause,
    /// The side's own fault (`FAULT`): the equipment's fails the handshake at
    /// once; the robot raises its own while it is in an emergency stop.
    Error,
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
///
/// The robot enters a stage by driving `output`, then waits until the
/// equipment's signals match. A match means: every signal in `expect` is on;
/// every `REQ` or `LEVEL_HOLD` signal not in `expect` is off; a `STATE_MIRROR`
/// signal is looked at only when the stage names it, in `expect` (on) or
/// `expect_off` (off); `DONT_CARE` is ignored and `FAULT` is handled apart from
/// matching. Signals that already match the next stage count as this stage's
/// answer, since fast equipment answers before the robot looks again. Where the
/// shared stages end, the equipment's answer is what picks the branch: the one
/// branch whose `when` signals are all on and whose first stage matches is
/// taken, and that answer counts for the last shared stage. A stage with an
/// `action` also waits for that action. See ADR-085.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Stage {
    pub name: String,
    /// Equipment→robot signals expected on (names from the signal map).
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(required))]
    pub expect: Vec<String>,
    /// Equipment→robot signals expected off that matching would otherwise not
    /// look at: a `STATE_MIRROR` signal such as the equipment's payload sensor.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub expect_off: Vec<String>,
    /// Robot→equipment signals driven on (names from the signal map).
    #[serde(default)]
    #[cfg_attr(feature = "openapi", schema(required))]
    pub output: Vec<String>,
    /// Seconds before the stage times out.
    pub timeout_s: u32,
    /// What the robot does in this stage besides signalling. Absent = the stage
    /// only exchanges signals.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<StageAction>,
}

/// What the robot does in a stage. A run passes each at most once, in this
/// order. See ADR-085.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum StageAction {
    /// Drive from the contact node into the port pose and check the docking
    /// tolerance; the stage ends when the robot has arrived within it.
    Dock,
    /// Start the transfer device. The stage does not wait for it: the device
    /// stops by itself when the robot's load sensor reads its goal.
    Transfer,
    /// No motion: the stage's outputs wait until the transfer device has
    /// stopped with the robot's load sensor at its goal.
    TransferDone,
    /// Drive from the port pose back to the contact node.
    Undock,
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
