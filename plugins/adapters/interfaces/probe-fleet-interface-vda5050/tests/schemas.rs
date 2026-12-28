//! Every message this crate sends passes the standard's own schema, and one that
//! holds only what the schema requires can be read.

#![allow(clippy::unwrap_used, reason = "a test's helpers fail the test")]

use probe_fleet_interface_vda5050::messages::{Action, Order};
use probe_fleet_interface_vda5050::messages::{
    ActionParameter, BlockingType, Connection, ConnectionState, ControlPoint, Factsheet, Header,
    InstantActions, State,
};
use probe_fleet_interface_vda5050::order::{
    Heading, OrderBook, Route, RouteLink, RouteNode, trajectory,
};
use probe_fleet_interface_vda5050::pose::initialize_position;
use probe_fleet_interface_vda5050::work::instant;
use serde_json::{Value, json};
use uuid::Uuid;

fn schema(name: &str) -> jsonschema::Validator {
    let path = format!(
        "{}/../../../../data/vda5050/3.0.1/{name}.schema",
        env!("CARGO_MANIFEST_DIR")
    );
    let schema: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    jsonschema::options()
        .should_validate_formats(true)
        .build(&schema)
        .unwrap()
}

fn assert_passes(name: &str, message: &Value) {
    let faults: Vec<String> = schema(name)
        .iter_errors(message)
        .map(|e| format!("{}: {e}", e.instance_path()))
        .collect();
    assert!(faults.is_empty(), "{name}: {faults:#?}");
}

fn header() -> Header {
    Header::new(3, "2026-12-24T12:00:00.000Z", "Probe", "VR-001")
}

fn order() -> Order {
    let node = |id: &str, x: f64, theta| RouteNode {
        id: id.into(),
        x,
        y: 0.0,
        theta,
    };
    let point = |x, y, weight| ControlPoint { x, y, weight };
    let curve = trajectory(
        2,
        &[0.0, 0.0, 0.0, 4.0, 4.0, 4.0],
        vec![
            point(0.0, 0.0, 1.0),
            point(2.0, 0.0, 0.7),
            point(2.0, 2.0, 1.0),
        ],
    );
    let route = Route {
        map_id: "floor-1".into(),
        lead_in: false,
        nodes: vec![
            node("a", 0.0, None),
            node("b", 2.0, Some(4.0)),
            node("c", 4.0, None),
        ],
        links: vec![
            RouteLink {
                id: "ab".into(),
                max_speed: Some(0.8),
                heading: Some(Heading::Path(0.0)),
                curve,
            },
            RouteLink {
                id: "bc".into(),
                heading: Some(Heading::Map(-5.0)),
                ..RouteLink::default()
            },
        ],
    };
    let action = Action {
        action_type: "pick".into(),
        action_id: String::new(),
        blocking_type: BlockingType::Hard,
        action_parameters: vec![ActionParameter {
            key: "stationName".into(),
            value: json!("P-1"),
        }],
    };
    OrderBook::new(Uuid::from_u128(1), 1, route, vec![action], 1)
        .unwrap()
        .message(header())
}

#[test]
fn an_order_passes_its_schema() {
    let message = serde_json::to_value(order()).unwrap();
    assert_passes("order", &message);
    assert_eq!(message["version"], "3.0.1");
    assert!(message["edges"][0]["trajectory"].is_object());
    assert!(message["edges"][1].get("trajectory").is_none());
}

#[test]
fn instant_actions_pass_their_schema() {
    let mut book_cancel = {
        let route = Route {
            map_id: "floor-1".into(),
            lead_in: false,
            nodes: vec![RouteNode {
                id: "a".into(),
                x: 0.0,
                y: 0.0,
                theta: None,
            }],
            links: Vec::new(),
        };
        OrderBook::new(Uuid::from_u128(1), 1, route, Vec::new(), 0).unwrap()
    };
    let given = probe_fleet_interface::PoseGiven {
        x: 1.0,
        y: 2.0,
        theta: 0.5,
        map: "floor-1".into(),
    };
    let message = InstantActions {
        header: header(),
        actions: vec![
            initialize_position(&given, "", "i-1".into()),
            instant("startPause", "p-1".into()),
            instant("stateRequest", "s-1".into()),
            book_cancel.cancel(true),
            book_cancel.cancel(false),
        ],
    };
    assert_passes("instantActions", &serde_json::to_value(message).unwrap());
}

/// The checker itself: a message the schema forbids does not pass.
#[test]
fn a_message_the_schema_forbids_is_caught() {
    let mut message = serde_json::to_value(order()).unwrap();
    message["nodes"][0]["nodePosition"]["theta"] = json!(4.0);
    assert!(!schema("order").is_valid(&message));
    let mut message = serde_json::to_value(order()).unwrap();
    message["nodes"][0]
        .as_object_mut()
        .unwrap()
        .remove("actions");
    assert!(!schema("order").is_valid(&message));
}

#[test]
fn a_state_of_only_what_is_required_can_be_read() {
    let least: Value = serde_json::from_str(include_str!("least_state.json")).unwrap();
    assert_passes("state", &least);
    let state: State = serde_json::from_value(least).unwrap();
    // And what is read back out is still the standard's.
    assert_passes("state", &serde_json::to_value(state).unwrap());
}

#[test]
fn a_connection_can_be_read() {
    let message = json!({
        "headerId": 0, "timestamp": "2026-12-24T12:00:00.000Z", "version": "3.0.1",
        "manufacturer": "Maker", "serialNumber": "VR-001", "connectionState": "CONNECTION_BROKEN"
    });
    assert_passes("connection", &message);
    let connection: Connection = serde_json::from_value(message).unwrap();
    assert_eq!(
        connection.connection_state,
        ConnectionState::ConnectionBroken
    );
}

#[test]
fn a_factsheet_of_only_what_is_required_can_be_read() {
    let message = json!({
        "headerId": 0, "timestamp": "2026-12-24T12:00:00.000Z", "version": "3.0.1",
        "manufacturer": "Maker", "serialNumber": "VR-001",
        "typeSpecification": {
            "seriesName": "S", "mobileRobotKinematics": "DIFFERENTIAL",
            "mobileRobotClass": "CARRIER", "maximumLoadMass": 800.0,
            "localizationTypes": ["NATURAL"], "navigationTypes": ["VIRTUAL_LINE_GUIDED"]
        },
        "physicalParameters": {
            "minimumSpeed": 0.0, "maximumSpeed": 1.5, "maximumAcceleration": 0.5,
            "maximumDeceleration": 0.5, "minimumHeight": 0.3, "maximumHeight": 0.4,
            "width": 0.8, "length": 1.2
        },
        "protocolLimits": {
            "maximumStringLengths": {}, "maximumArrayLengths": {},
            "timing": { "minimumOrderInterval": 1.0, "minimumStateInterval": 0.5 }
        },
        "protocolFeatures": { "optionalParameters": [], "mobileRobotActions": [] },
        "mobileRobotGeometry": {}, "loadSpecification": {}
    });
    assert_passes("factsheet", &message);
    let sheet: Factsheet = serde_json::from_value(message).unwrap();
    assert!((sheet.protocol_limits.timing.minimum_state_interval - 0.5).abs() < f64::EPSILON);
}
