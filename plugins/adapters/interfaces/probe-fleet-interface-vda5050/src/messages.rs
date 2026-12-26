//! The VDA 5050 3.0.1 messages the fleet and a robot exchange, as JSON types.
//!
//! What the fleet sends is written to pass the standard's schemas. What it
//! reads is read leniently: an optional field may be absent, a field this module
//! does not name is ignored, and a value the standard may add later reads as
//! `Unknown`, so one new word does not make a whole report unreadable.

use serde::{Deserialize, Serialize};

/// The version every message this crate sends names.
pub const VERSION: &str = "3.0.1";

/// The header fields every message starts with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Header {
    /// Counts the messages sent on one topic.
    pub header_id: u32,
    /// UTC, ISO 8601.
    pub timestamp: String,
    pub version: String,
    pub manufacturer: String,
    pub serial_number: String,
}

impl Header {
    #[must_use]
    pub fn new(
        header_id: u32,
        timestamp: impl Into<String>,
        manufacturer: impl Into<String>,
        serial_number: impl Into<String>,
    ) -> Self {
        Self {
            header_id,
            timestamp: timestamp.into(),
            version: VERSION.to_owned(),
            manufacturer: manufacturer.into(),
            serial_number: serial_number.into(),
        }
    }
}

// --- order and instant actions: the fleet sends them ---------------------------

/// Which part of its work the robot may do beside an action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum BlockingType {
    /// Driving and other actions.
    None,
    /// Other actions, no driving.
    Soft,
    /// Driving, no other action.
    Single,
    /// Nothing.
    Hard,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActionParameter {
    pub key: String,
    pub value: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Action {
    pub action_type: String,
    /// Unique among every action sent to the robot: it reports by this id.
    pub action_id: String,
    pub blocking_type: BlockingType,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub action_parameters: Vec<ActionParameter>,
}

/// Where a node is, on the map named: metres and radians.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodePosition {
    pub x: f64,
    pub y: f64,
    /// The heading the robot takes on the node. `None` leaves it to the robot,
    /// which then does not turn for the node to count as traversed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theta: Option<f64>,
    pub map_id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Node {
    pub node_id: String,
    /// Even: nodes and edges share one count, and an order starts at a node.
    pub sequence_id: u32,
    /// Whether the robot may drive here: in the base, or still in the horizon.
    pub released: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node_position: Option<NodePosition>,
    pub actions: Vec<Action>,
}

/// What [`Edge::orientation`] is measured from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum OrientationType {
    /// The map's axes: for a robot that moves in any direction.
    Global,
    /// The path: 0 drives forward, pi backward.
    Tangential,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ControlPoint {
    pub x: f64,
    pub y: f64,
    #[serde(default = "one")]
    pub weight: f64,
}

const fn one() -> f64 {
    1.0
}

/// A clamped NURBS curve. Its knots lie in `[0, 1]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Trajectory {
    pub degree: u32,
    pub knot_vector: Vec<f64>,
    pub control_points: Vec<ControlPoint>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Edge {
    pub edge_id: String,
    /// Odd: one past the node it starts from.
    pub sequence_id: u32,
    pub released: bool,
    /// m/s.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub maximum_speed: Option<f64>,
    /// rad, measured as [`orientation_type`](Self::orientation_type) says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orientation: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orientation_type: Option<OrientationType>,
    /// `None` on a straight edge.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trajectory: Option<Trajectory>,
    pub actions: Vec<Action>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Order {
    #[serde(flatten)]
    pub header: Header,
    pub order_id: String,
    pub order_update_id: u32,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
}

/// Actions the robot does at once, outside its order. The standard allows them
/// only [`BlockingType::None`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InstantActions {
    #[serde(flatten)]
    pub header: Header,
    pub actions: Vec<Action>,
}

// --- state: the robot sends it --------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MapStatus {
    Enabled,
    Disabled,
    #[serde(other)]
    Unknown,
}

/// A map the robot holds. Of one `map_id`, one version at most is enabled.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RobotMap {
    pub map_id: String,
    pub map_version: String,
    pub map_status: MapStatus,
}

/// A node the robot has yet to traverse.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeState {
    pub node_id: String,
    pub sequence_id: u32,
    pub released: bool,
}

/// An edge the robot has yet to leave.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EdgeState {
    pub edge_id: String,
    pub sequence_id: u32,
    pub released: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MobileRobotPosition {
    pub x: f64,
    pub y: f64,
    pub theta: f64,
    pub map_id: String,
    pub localized: bool,
}

/// m/s and rad/s, in the robot's own axes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Velocity {
    pub vx: f64,
    pub vy: f64,
    pub omega: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PowerSupply {
    /// Percent, 0 to 100. The standard requires it; a robot that leaves it out is heard
    /// all the same.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state_of_charge: Option<f64>,
    pub charging: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum OperatingMode {
    Startup,
    Automatic,
    #[serde(rename = "SEMIAUTOMATIC")]
    SemiAutomatic,
    Intervened,
    Manual,
    Service,
    TeachIn,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ActionStatus {
    Waiting,
    Initializing,
    Running,
    Paused,
    /// Failed, and waits to be told to try again or to give up.
    Retriable,
    Finished,
    Failed,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionState {
    pub action_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action_type: Option<String>,
    pub action_status: ActionStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action_result: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorLevel {
    /// Goes on, and takes new orders.
    Warning,
    /// Goes on and takes new orders, but somebody must see to it.
    Urgent,
    /// Cannot go on with its order, but takes new ones.
    Critical,
    /// Can do neither until a person sees to it.
    Fatal,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ErrorReference {
    pub reference_key: String,
    pub reference_value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RobotError {
    pub error_type: String,
    pub error_level: ErrorLevel,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub error_references: Vec<ErrorReference>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_hint: Option<String>,
}

/// Who may release the emergency stop that stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ActiveEmergencyStop {
    /// A person at the robot.
    Manual,
    /// The place the stop was asked from.
    Remote,
    None,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SafetyState {
    pub active_emergency_stop: ActiveEmergencyStop,
    /// Something is in the robot's protective field.
    pub field_violation: bool,
}

/// One load aboard. The standard lets a robot leave every field out.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Load {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub load_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub load_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub load_position: Option<String>,
}

/// What the robot is doing and how it is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    #[serde(flatten)]
    pub header: Header,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub maps: Option<Vec<RobotMap>>,
    /// The order it holds or held last; empty before its first.
    pub order_id: String,
    pub order_update_id: u32,
    /// The last node traversed; empty before the first.
    pub last_node_id: String,
    pub last_node_sequence_id: u32,
    pub node_states: Vec<NodeState>,
    pub edge_states: Vec<EdgeState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mobile_robot_position: Option<MobileRobotPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub velocity: Option<Velocity>,
    /// `None`: the robot does not say what it carries. An empty list: nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loads: Option<Vec<Load>>,
    pub driving: bool,
    /// The standard leaves it to the robot whether it says this. Read through
    /// [`is_paused`](Self::is_paused).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paused: Option<bool>,
    pub action_states: Vec<ActionState>,
    #[serde(default)]
    pub instant_action_states: Vec<ActionState>,
    /// The standard requires it. A robot that leaves it out is read all the same,
    /// as one whose charge is not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub power_supply: Option<PowerSupply>,
    pub operating_mode: OperatingMode,
    pub errors: Vec<RobotError>,
    pub safety_state: SafetyState,
}

impl State {
    /// Whether the robot says that it is paused. One that leaves it out does not.
    #[must_use]
    pub fn is_paused(&self) -> bool {
        self.paused.unwrap_or(false)
    }
}

// --- connection: the robot, or the broker as its last will, sends it ------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ConnectionState {
    Online,
    /// Left in good order.
    Offline,
    Hibernating,
    /// The broker's word: the link dropped.
    ConnectionBroken,
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Connection {
    #[serde(flatten)]
    pub header: Header,
    pub connection_state: ConnectionState,
}

// --- factsheet: the robot sends it ----------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TypeSpecification {
    pub series_name: String,
    /// `DIFFERENTIAL`, `OMNIDIRECTIONAL`, `THREE_WHEEL`, or the maker's own word.
    pub mobile_robot_kinematics: String,
    /// kg.
    pub maximum_load_mass: f64,
}

/// m, m/s and m/s².
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhysicalParameters {
    pub maximum_speed: f64,
    pub maximum_acceleration: f64,
    pub maximum_deceleration: f64,
    pub width: f64,
    pub length: f64,
}

/// Seconds.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Timing {
    /// The shortest time the fleet may leave between two orders.
    pub minimum_order_interval: f64,
    /// The shortest time the robot leaves between two states.
    pub minimum_state_interval: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_state_interval: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProtocolLimits {
    /// The longest arrays the robot takes, by the array's path. 0 is no limit.
    #[serde(
        rename = "maximumArrayLengths",
        skip_serializing_if = "std::collections::BTreeMap::is_empty"
    )]
    pub maximum_array_lengths: std::collections::BTreeMap<String, serde_json::Value>,
    pub timing: Timing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Support {
    Supported,
    /// The robot refuses an order that leaves it out.
    Required,
    #[serde(other)]
    Unknown,
}

/// An optional field of a message the robot reads, named by its path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OptionalParameter {
    pub parameter: String,
    pub support: Support,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RobotAction {
    pub action_type: String,
    /// Where it may be asked for: `INSTANT`, `NODE`, `EDGE`, `ZONE`.
    pub action_scopes: Vec<String>,
    /// The parameters it takes; one that lists none has none.
    #[serde(
        default,
        deserialize_with = "or_default",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub action_parameters: Vec<TakenParameter>,
}

/// A parameter of an action, as the factsheet describes it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TakenParameter {
    pub key: String,
}

/// A load the robot handles.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LoadSet {
    /// What the `loadType` of a `pick` or a `drop` names it by.
    pub load_type: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LoadSpecification {
    /// Empty where the robot does not say which loads it handles.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub load_sets: Vec<LoadSet>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ProtocolFeatures {
    /// One not listed is one the robot does not read.
    pub optional_parameters: Vec<OptionalParameter>,
    pub mobile_robot_actions: Vec<RobotAction>,
}

/// What the robot is and what of the standard it carries out.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Factsheet {
    #[serde(flatten)]
    pub header: Header,
    pub type_specification: TypeSpecification,
    pub physical_parameters: PhysicalParameters,
    #[serde(default)]
    pub protocol_limits: ProtocolLimits,
    #[serde(default)]
    pub protocol_features: ProtocolFeatures,
    #[serde(default, deserialize_with = "or_default")]
    pub load_specification: LoadSpecification,
}

/// Reads a value the fleet can do without: one of another shape reads as none, not as a
/// factsheet that cannot be read, which would leave the robot with no work at all.
fn or_default<'de, D, T>(from: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned + Default,
{
    let value = serde_json::Value::deserialize(from)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A value the standard adds after this version reads as `Unknown`, not as a
    /// report that cannot be read.
    #[test]
    fn a_word_this_version_does_not_know_does_not_spoil_the_message() {
        let level: ErrorLevel = serde_json::from_str("\"SEVERE\"").unwrap();
        assert_eq!(level, ErrorLevel::Unknown);
        let mode: OperatingMode = serde_json::from_str("\"TEACH_IN\"").unwrap();
        assert_eq!(mode, OperatingMode::TeachIn);
        let state: ConnectionState = serde_json::from_str("\"CONNECTION_BROKEN\"").unwrap();
        assert_eq!(state, ConnectionState::ConnectionBroken);
    }
}
