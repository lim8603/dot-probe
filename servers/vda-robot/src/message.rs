//! The VDA 5050 3.0.1 messages a robot takes and sends, as the standard's
//! section 7 lists them.
//!
//! What the robot does not do has no type here: zone sets, responses, corridor
//! requests and the visualization topic. An order's fields it cannot use are
//! still read, so that it can name them when it refuses the order.

use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The version of the standard the robot speaks.
pub const VERSION: &str = "3.0.1";

/// `at` as the standard writes a timestamp: UTC, to the millisecond, with a `Z`.
#[must_use]
pub fn timestamp(at: DateTime<Utc>) -> String {
    at.to_rfc3339_opts(SecondsFormat::Millis, true)
}

/// The fields every message starts with.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Header {
    /// Counted per topic, one up with each message sent.
    pub header_id: u32,
    pub timestamp: String,
    pub version: String,
    pub manufacturer: String,
    pub serial_number: String,
}

/// An order or an order update.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Order {
    #[serde(flatten)]
    pub header: Header,
    pub order_id: String,
    pub order_update_id: u32,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Node {
    pub node_id: String,
    pub sequence_id: u32,
    #[serde(default)]
    pub node_descriptor: Option<String>,
    pub released: bool,
    #[serde(default)]
    pub node_position: Option<NodePosition>,
    pub actions: Vec<Action>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodePosition {
    pub x: f64,
    pub y: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theta: Option<f64>,
    /// An order's alone: a node state's position has no such field.
    #[serde(default, rename = "allowedDeviationXY", skip_serializing)]
    pub allowed_deviation_xy: Option<Ellipse>,
    /// An order's alone, as [`Self::allowed_deviation_xy`].
    #[serde(default, skip_serializing)]
    pub allowed_deviation_theta: Option<f64>,
    pub map_id: String,
}

/// An ellipse around a node: semi-axes `a` and `b`, m, the first turned by
/// `theta` from the +x axis.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Ellipse {
    pub a: f64,
    pub b: f64,
    pub theta: f64,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Edge {
    pub edge_id: String,
    pub sequence_id: u32,
    #[serde(default)]
    pub edge_descriptor: Option<String>,
    pub released: bool,
    #[serde(default)]
    pub maximum_speed: Option<f64>,
    #[serde(default)]
    pub maximum_mobile_robot_height: Option<f64>,
    #[serde(default)]
    pub minimum_load_handling_device_height: Option<f64>,
    #[serde(default)]
    pub orientation: Option<f64>,
    #[serde(default)]
    pub orientation_type: Option<OrientationType>,
    #[serde(default)]
    pub direction: Option<String>,
    #[serde(default)]
    pub reach_orientation_before_entering: Option<bool>,
    #[serde(default)]
    pub maximum_rotation_speed: Option<f64>,
    #[serde(default)]
    pub trajectory: Option<Trajectory>,
    #[serde(default)]
    pub length: Option<f64>,
    #[serde(default)]
    pub corridor: Option<Value>,
    pub actions: Vec<Action>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum OrientationType {
    Global,
    Tangential,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Trajectory {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub degree: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub knot_vector: Option<Vec<f64>>,
    pub control_points: Vec<ControlPoint>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ControlPoint {
    pub x: f64,
    pub y: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Action {
    pub action_type: String,
    pub action_id: String,
    #[serde(default)]
    pub action_descriptor: Option<String>,
    pub blocking_type: BlockingType,
    #[serde(default)]
    pub action_parameters: Vec<ActionParameter>,
    #[serde(default)]
    pub retriable: bool,
}

impl Action {
    /// The value of the parameter `key`, `None` when the action has none.
    #[must_use]
    pub fn parameter(&self, key: &str) -> Option<&Value> {
        self.action_parameters
            .iter()
            .find(|p| p.key == key)
            .map(|p| &p.value)
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ActionParameter {
    pub key: String,
    pub value: Value,
}

/// Whether an action lets the robot drive, and other actions run, beside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum BlockingType {
    /// Driving and other actions.
    None,
    /// Driving, no other action.
    Single,
    /// Other actions, no driving.
    Soft,
    /// Neither.
    Hard,
}

impl BlockingType {
    #[must_use]
    pub const fn stops_driving(self) -> bool {
        matches!(self, Self::Soft | Self::Hard)
    }

    #[must_use]
    pub const fn runs_alone(self) -> bool {
        matches!(self, Self::Single | Self::Hard)
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct InstantActions {
    #[serde(flatten)]
    pub header: Header,
    pub actions: Vec<Action>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Connection {
    #[serde(flatten)]
    pub header: Header,
    pub connection_state: ConnectionState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ConnectionState {
    Online,
    Offline,
    ConnectionBroken,
}

/// A state message.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    #[serde(flatten)]
    pub header: Header,
    #[serde(flatten)]
    pub events: Events,
    pub mobile_robot_position: MobileRobotPosition,
    pub velocity: Velocity,
    /// How far the robot has driven past its last node, m.
    pub distance_since_last_node: f64,
    pub power_supply: PowerSupply,
}

/// The part of a state whose every change is itself a reason to send one. The
/// rest moves all the time and goes out with the next message. Whether the robot
/// charges is such a change too, and is held here beside the [`PowerSupply`] that
/// carries it.
#[expect(clippy::struct_excessive_bools, reason = "the message's own fields")]
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Events {
    pub maps: Vec<Map>,
    pub order_id: String,
    pub order_update_id: u32,
    pub last_node_id: String,
    pub last_node_sequence_id: u32,
    pub node_states: Vec<NodeState>,
    pub edge_states: Vec<EdgeState>,
    pub loads: Vec<Load>,
    pub driving: bool,
    pub paused: bool,
    pub new_base_request: bool,
    pub action_states: Vec<ActionState>,
    pub instant_action_states: Vec<ActionState>,
    pub operating_mode: OperatingMode,
    pub errors: Vec<Error>,
    pub safety_state: SafetyState,
    #[serde(skip)]
    pub charging: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Map {
    pub map_id: String,
    pub map_version: String,
    pub map_status: MapStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MapStatus {
    Enabled,
    Disabled,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeState {
    pub node_id: String,
    pub sequence_id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node_descriptor: Option<String>,
    pub released: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node_position: Option<NodePosition>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EdgeState {
    pub edge_id: String,
    pub sequence_id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edge_descriptor: Option<String>,
    pub released: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trajectory: Option<Trajectory>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MobileRobotPosition {
    pub x: f64,
    pub y: f64,
    pub theta: f64,
    pub map_id: String,
    pub localized: bool,
}

/// The robot's velocity in its own frame.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Velocity {
    pub vx: f64,
    pub vy: f64,
    pub omega: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Load {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub load_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub load_type: Option<String>,
    pub load_position: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionState {
    pub action_id: String,
    pub action_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action_descriptor: Option<String>,
    pub action_status: ActionStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ActionStatus {
    Waiting,
    Initializing,
    Running,
    Paused,
    Finished,
    Failed,
}

impl ActionStatus {
    #[must_use]
    pub const fn ended(self) -> bool {
        matches!(self, Self::Finished | Self::Failed)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PowerSupply {
    /// 0 to 100, %. The standard requires it; `None` is a robot that breaks the
    /// standard here on purpose.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state_of_charge: Option<f64>,
    pub charging: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum OperatingMode {
    Startup,
    Automatic,
    Semiautomatic,
    Intervened,
    Manual,
    Service,
    TeachIn,
}

impl OperatingMode {
    /// Whether the fleet control may send the robot orders.
    #[must_use]
    pub const fn takes_orders(self) -> bool {
        matches!(
            self,
            Self::Automatic | Self::Semiautomatic | Self::Intervened
        )
    }

    /// Whether the robot drives and acts by its order.
    #[must_use]
    pub const fn runs_orders(self) -> bool {
        matches!(self, Self::Automatic | Self::Semiautomatic)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Error {
    pub error_type: &'static str,
    pub error_references: Vec<ErrorReference>,
    pub error_description: String,
    pub error_level: ErrorLevel,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ErrorReference {
    pub reference_key: String,
    pub reference_value: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorLevel {
    Warning,
    Urgent,
    Critical,
    Fatal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SafetyState {
    pub active_emergency_stop: EmergencyStop,
    pub field_violation: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum EmergencyStop {
    None,
}
