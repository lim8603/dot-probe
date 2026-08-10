use serde::{Deserialize, Serialize};

// ── Header ──────────────────────────────────────────────────────────────

/// Common header present in every VDA5050 3.0 message.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Vda5050Header {
    pub header_id: u32,
    /// ISO 8601 UTC timestamp.
    pub timestamp: String,
    pub version: String,
    pub manufacturer: String,
    pub serial_number: String,
}

impl Vda5050Header {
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
            version: "3.0.0".into(),
            manufacturer: manufacturer.into(),
            serial_number: serial_number.into(),
        }
    }
}

// ── Node / Edge / Action (Order building blocks) ────────────────────────

/// Position within a node or AGV state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodePosition {
    pub x: f64,
    pub y: f64,
    pub theta: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map_id: Option<String>,
}

/// Blocking type for a VDA5050 action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum BlockingType {
    None,
    Soft,
    Hard,
}

/// A key-value parameter attached to an action.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionParameter {
    pub key: String,
    pub value: serde_json::Value,
}

/// An action to be executed at a node or along an edge.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Vda5050Action {
    pub action_type: String,
    pub action_id: String,
    pub blocking_type: BlockingType,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub action_parameters: Vec<ActionParameter>,
}

/// A node in a VDA5050 order.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Vda5050Node {
    pub node_id: String,
    pub sequence_id: u32,
    pub released: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node_position: Option<NodePosition>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<Vda5050Action>,
}

/// An edge in a VDA5050 order.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Vda5050Edge {
    pub edge_id: String,
    pub sequence_id: u32,
    pub start_node_id: String,
    pub end_node_id: String,
    pub released: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_speed: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<Vda5050Action>,
}

// ── Order ───────────────────────────────────────────────────────────────

/// VDA5050 order message — forward task assignment.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Vda5050Order {
    #[serde(flatten)]
    pub header: Vda5050Header,
    pub order_id: String,
    pub order_update_id: u32,
    pub nodes: Vec<Vda5050Node>,
    pub edges: Vec<Vda5050Edge>,
}

// ── Instant Actions ─────────────────────────────────────────────────────

/// VDA5050 instant action message — immediate commands outside of orders.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Vda5050InstantActions {
    #[serde(flatten)]
    pub header: Vda5050Header,
    pub instant_actions: Vec<Vda5050Action>,
}

// ── State ───────────────────────────────────────────────────────────────

/// VDA5050 AGV position within the state message.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgvPosition {
    pub x: f64,
    pub y: f64,
    pub theta: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map_id: Option<String>,
    pub localized: bool,
}

/// VDA5050 velocity state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Velocity {
    pub vx: f64,
    pub vy: f64,
    pub omega: f64,
}

/// VDA5050 battery state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatteryState {
    /// State of charge (0.0 – 100.0 percent).
    pub state_of_charge: f64,
    pub charging: bool,
}

/// VDA5050 operating mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum OperatingMode {
    Automatic,
    #[serde(rename = "SEMIAUTOMATIC")]
    SemiAutomatic,
    Manual,
    Service,
    #[serde(rename = "TEACHIN")]
    TeachIn,
}

/// VDA5050 action status (reported in state message).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ActionStatus {
    Waiting,
    Initializing,
    Running,
    Paused,
    Finished,
    Failed,
}

/// Status of an action reported in the state message.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionState {
    pub action_id: String,
    pub action_type: String,
    pub action_status: ActionStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result_description: Option<String>,
}

/// An error reported in the state message.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Vda5050Error {
    pub error_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_description: Option<String>,
    pub error_level: ErrorLevel,
}

/// VDA5050 error severity level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorLevel {
    Warning,
    Fatal,
}

/// Which emergency stop is active, and therefore **who has to release it**
/// (VDA5050 §7.8 `safetyState.activeEmergencyStop`).
///
/// The release authority is the operationally useful half: a stop pressed on the
/// vehicle is cleared by walking to it, a remote one from the installation side.
/// That is a different next action for the operator, so the distinction is worth
/// carrying even though the fault axis itself answers only one bit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ActiveEmergencyStop {
    /// Released by a person at the vehicle.
    Manual,
    /// Installation-side stop, released remotely.
    Remote,
    /// No emergency stop active.
    None,
}

/// VDA5050 safety state (§7.8).
///
/// **This is where an AGV says it is emergency-stopped** — not in `errors`. Until
/// TASK-166 ③ the field was missing from [`Vda5050State`] entirely, so
/// `RobotFaultState::EmergencyStop` could only ever be produced by the simulator's
/// interrupt path: a real vehicle's emergency stop **could not reach the ledger**,
/// and with no accompanying error the fleet read it as healthy and idle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SafetyState {
    /// Active emergency stop and its release authority.
    pub active_emergency_stop: ActiveEmergencyStop,
    /// A protective field (laser scanner, bumper) is violated.
    ///
    /// **Not an abnormality.** A vehicle stops this way because a person is in
    /// front of it, which happens constantly in normal operation; grading it as a
    /// fault would record every pedestrian as a broken robot.
    pub field_violation: bool,
}

/// VDA5050 state message — robot status snapshot.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Vda5050State {
    #[serde(flatten)]
    pub header: Vda5050Header,
    pub order_id: String,
    pub order_update_id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_node_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_node_sequence_id: Option<u32>,
    pub driving: bool,
    pub paused: bool,
    pub operating_mode: OperatingMode,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agv_position: Option<AgvPosition>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub velocity: Option<Velocity>,
    pub battery_state: BatteryState,
    /// Emergency stop and protective-field state (§7.8).
    ///
    /// `Option` although the specification makes it mandatory, because **we are
    /// the receiver**: a vendor frame without it must still yield a pose and a
    /// battery level. Rejecting the whole message would be worse than missing one
    /// field — a dropped frame leaves the ledger holding the *previous* report,
    /// which may well say "automatic and fine", so strictness here fails open.
    /// Absent means *"this vehicle did not say"*, never *"no emergency stop"*.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub safety_state: Option<SafetyState>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub action_states: Vec<ActionState>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub errors: Vec<Vda5050Error>,
}

// ── Connection ──────────────────────────────────────────────────────────

/// VDA5050 connection state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ConnectionState {
    Online,
    Offline,
    ConnectionBroken,
}

/// VDA5050 connection message (Last Will & Testament).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Vda5050Connection {
    #[serde(flatten)]
    pub header: Vda5050Header,
    pub connection_state: ConnectionState,
}

// ── Topic ───────────────────────────────────────────────────────────────

/// Build a VDA5050 MQTT topic path.
///
/// Format: `probe/v3/{fleet_id}/{serial_number}/{topic}`
#[must_use]
pub fn build_topic(fleet_id: &str, serial_number: &str, topic: &str) -> String {
    format!("probe/v3/{fleet_id}/{serial_number}/{topic}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_header() -> Vda5050Header {
        Vda5050Header::new(1, "2026-04-04T12:00:00.000Z", "ProbeTest", "SR-001")
    }

    #[test]
    fn header_serde_roundtrip() {
        let h = sample_header();
        let json = serde_json::to_string(&h).unwrap();
        assert!(json.contains("\"headerId\":1"));
        assert!(json.contains("\"serialNumber\":\"SR-001\""));
        let parsed: Vda5050Header = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.header_id, 1);
        assert_eq!(parsed.version, "3.0.0");
    }

    #[test]
    fn order_serde_roundtrip() {
        let order = Vda5050Order {
            header: sample_header(),
            order_id: "ORD-001".into(),
            order_update_id: 0,
            nodes: vec![Vda5050Node {
                node_id: "N1".into(),
                sequence_id: 0,
                released: true,
                node_position: Some(NodePosition {
                    x: 1.0,
                    y: 2.0,
                    theta: 0.0,
                    map_id: None,
                }),
                actions: vec![],
            }],
            edges: vec![],
        };
        let json = serde_json::to_string(&order).unwrap();
        let parsed: Vda5050Order = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.order_id, "ORD-001");
        assert_eq!(parsed.nodes.len(), 1);
        assert_eq!(parsed.nodes[0].node_id, "N1");
    }

    // RATIONALE: bit-exact sentinel — JSON serde roundtrip of the literal
    // 85.0 through serialize → deserialize preserves f64 bit pattern exactly.
    // Strict equality is the lossless-roundtrip invariant.
    #[allow(clippy::float_cmp)]
    #[test]
    fn state_serde_roundtrip() {
        let state = Vda5050State {
            header: sample_header(),
            order_id: "ORD-001".into(),
            order_update_id: 0,
            last_node_id: Some("N1".into()),
            last_node_sequence_id: Some(0),
            driving: true,
            paused: false,
            operating_mode: OperatingMode::Automatic,
            agv_position: Some(AgvPosition {
                x: 1.0,
                y: 2.0,
                theta: 0.5,
                map_id: Some("floor-1".into()),
                localized: true,
            }),
            velocity: Some(Velocity {
                vx: 0.5,
                vy: 0.0,
                omega: 0.0,
            }),
            battery_state: BatteryState {
                state_of_charge: 85.0,
                charging: false,
            },
            safety_state: Some(SafetyState {
                active_emergency_stop: ActiveEmergencyStop::None,
                field_violation: false,
            }),
            action_states: vec![],
            errors: vec![],
        };
        let json = serde_json::to_string(&state).unwrap();
        let parsed: Vda5050State = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.operating_mode, OperatingMode::Automatic);
        assert!(parsed.driving);
        assert_eq!(parsed.battery_state.state_of_charge, 85.0);
        assert_eq!(
            parsed.safety_state.unwrap().active_emergency_stop,
            ActiveEmergencyStop::None
        );
    }

    #[test]
    fn safety_state_serde() {
        let json = r#"{"activeEmergencyStop":"MANUAL","fieldViolation":true}"#;
        let parsed: SafetyState = serde_json::from_str(json).unwrap();
        assert_eq!(
            parsed.active_emergency_stop,
            ActiveEmergencyStop::Manual,
            "the spelling is the vendor's, not ours"
        );
        assert!(parsed.field_violation);
        assert_eq!(serde_json::to_string(&parsed).unwrap(), json);
    }

    /// A vendor frame that omits `safetyState` still parses — the pose and the
    /// battery are worth more than strictness, and dropping the frame would leave
    /// the ledger holding an older report that may claim the robot is fine.
    #[test]
    fn state_without_safety_state_still_parses() {
        let json = r#"{
            "headerId":1,"timestamp":"2026-04-04T12:00:00.000Z","version":"3.0.0",
            "manufacturer":"ProbeTest","serialNumber":"SR-001",
            "orderId":"ORD-001","orderUpdateId":0,
            "driving":false,"paused":false,"operatingMode":"AUTOMATIC",
            "batteryState":{"stateOfCharge":50.0,"charging":false}
        }"#;
        let parsed: Vda5050State = serde_json::from_str(json).unwrap();
        assert!(
            parsed.safety_state.is_none(),
            "absent means the vehicle did not say, and that must stay distinguishable"
        );
    }

    #[test]
    fn instant_actions_serde() {
        let ia = Vda5050InstantActions {
            header: sample_header(),
            instant_actions: vec![Vda5050Action {
                action_type: "cancelOrder".into(),
                action_id: "A-001".into(),
                blocking_type: BlockingType::Hard,
                action_parameters: vec![],
            }],
        };
        let json = serde_json::to_string(&ia).unwrap();
        let parsed: Vda5050InstantActions = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.instant_actions.len(), 1);
        assert_eq!(parsed.instant_actions[0].action_type, "cancelOrder");
    }

    #[test]
    fn connection_serde() {
        let conn = Vda5050Connection {
            header: sample_header(),
            connection_state: ConnectionState::Online,
        };
        let json = serde_json::to_string(&conn).unwrap();
        assert!(json.contains("\"connectionState\":\"ONLINE\""));
        let parsed: Vda5050Connection = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.connection_state, ConnectionState::Online);
    }

    #[test]
    fn operating_mode_serde() {
        for (mode, expected) in [
            (OperatingMode::Automatic, "\"AUTOMATIC\""),
            (OperatingMode::Manual, "\"MANUAL\""),
            (OperatingMode::Service, "\"SERVICE\""),
            (OperatingMode::SemiAutomatic, "\"SEMIAUTOMATIC\""),
            (OperatingMode::TeachIn, "\"TEACHIN\""),
        ] {
            let json = serde_json::to_string(&mode).unwrap();
            assert_eq!(json, expected);
            let parsed: OperatingMode = serde_json::from_str(&json).unwrap();
            assert_eq!(parsed, mode);
        }
    }

    #[test]
    fn blocking_type_serde() {
        for (bt, expected) in [
            (BlockingType::None, "\"NONE\""),
            (BlockingType::Soft, "\"SOFT\""),
            (BlockingType::Hard, "\"HARD\""),
        ] {
            let json = serde_json::to_string(&bt).unwrap();
            assert_eq!(json, expected);
        }
    }

    #[test]
    fn error_level_serde() {
        let err = Vda5050Error {
            error_type: "battery_low".into(),
            error_description: Some("Battery below 5%".into()),
            error_level: ErrorLevel::Fatal,
        };
        let json = serde_json::to_string(&err).unwrap();
        assert!(json.contains("\"errorLevel\":\"FATAL\""));
    }

    #[test]
    fn build_topic_format() {
        let topic = build_topic("fleet-a", "SR-001", "order");
        assert_eq!(topic, "probe/v3/fleet-a/SR-001/order");
    }

    #[test]
    fn node_with_actions() {
        let node = Vda5050Node {
            node_id: "N1".into(),
            sequence_id: 0,
            released: true,
            node_position: Some(NodePosition {
                x: 1.0,
                y: 2.0,
                theta: 0.0,
                map_id: None,
            }),
            actions: vec![Vda5050Action {
                action_type: "pick".into(),
                action_id: "A-001".into(),
                blocking_type: BlockingType::Hard,
                action_parameters: vec![ActionParameter {
                    key: "station_id".into(),
                    value: serde_json::json!("PICK-01"),
                }],
            }],
        };
        let json = serde_json::to_string(&node).unwrap();
        let parsed: Vda5050Node = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.actions.len(), 1);
        assert_eq!(parsed.actions[0].action_parameters[0].key, "station_id");
    }

    #[test]
    fn edge_with_speed() {
        let edge = Vda5050Edge {
            edge_id: "E1".into(),
            sequence_id: 0,
            start_node_id: "N1".into(),
            end_node_id: "N2".into(),
            released: true,
            max_speed: Some(1.5),
            actions: vec![],
        };
        let json = serde_json::to_string(&edge).unwrap();
        let parsed: Vda5050Edge = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.max_speed, Some(1.5));
    }
}
