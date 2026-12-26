use super::*;
use crate::message::VERSION;
use serde_json::json;
use std::f64::consts::{FRAC_1_SQRT_2, FRAC_PI_2, PI};
use std::path::Path;

#[path = "../../tests/support/schema.rs"]
mod schema;

mod hands;

const DT: f64 = 0.05;

/// A robot at the origin facing +x on map `m`, with `more` keys in its roster.
fn robot(more: &str) -> Robot {
    let roster = crate::roster::Roster::parse(
        &format!(
            r#"
[fleet]
broker = "127.0.0.1:1"
[[robots]]
id = "11111111-1111-1111-1111-111111111111"
serial_number = "V1"
start = {{ x = 0.0, y = 0.0, map = "m" }}
maps = [{{ id = "m", version = "1" }}, {{ id = "other", version = "1" }}, {{ id = "old", version = "1", enabled = false }}]
{more}
"#
        ),
        Path::new("."),
    )
    .unwrap();
    Robot::new(roster.robots.into_iter().next().unwrap())
}

fn header() -> Header {
    Header {
        header_id: 0,
        timestamp: "2026-01-01T00:00:00.000Z".to_owned(),
        version: VERSION.to_owned(),
        manufacturer: "Probe".to_owned(),
        serial_number: "V1".to_owned(),
    }
}

/// What the robot would send now, which must be a state message by the standard's
/// schema.
fn state(robot: &Robot) -> Value {
    let state = serde_json::to_value(robot.state(header(), robot.events())).unwrap();
    let mut held = state.clone();
    if robot.config.hide_charge {
        // The one field such a robot leaves out against the standard.
        held["powerSupply"]["stateOfCharge"] = json!(0.0);
    }
    schema::check("state", &held);
    state
}

fn node(sequence: u32, id: &str, x: f64, y: f64) -> Value {
    json!({
        "nodeId": id, "sequenceId": sequence, "released": true,
        "nodePosition": { "x": x, "y": y, "mapId": "m" }, "actions": [],
    })
}

fn edge(sequence: u32) -> Value {
    json!({ "edgeId": format!("e{sequence}"), "sequenceId": sequence, "released": true, "actions": [] })
}

fn action(id: &str, kind: &str, blocking: &str) -> Value {
    json!({ "actionId": id, "actionType": kind, "blockingType": blocking })
}

/// An order over `nodes` with a plain edge between each two; an edge to a node of
/// the horizon is of the horizon.
fn order(id: &str, update: u32, nodes: &[Value]) -> Value {
    let edges: Vec<Value> = nodes[1..]
        .iter()
        .map(|n| {
            let mut e = edge(u32::try_from(n["sequenceId"].as_u64().unwrap()).unwrap() - 1);
            e["released"] = n["released"].clone();
            e
        })
        .collect();
    let mut order = serde_json::to_value(header()).unwrap();
    order["orderId"] = json!(id);
    order["orderUpdateId"] = json!(update);
    order["nodes"] = json!(nodes);
    order["edges"] = json!(edges);
    schema::check("order", &order);
    order
}

/// A (0, 0), B (4, 0), C (4, 4).
fn three() -> Vec<Value> {
    vec![
        node(0, "A", 0.0, 0.0),
        node(2, "B", 4.0, 0.0),
        node(4, "C", 4.0, 4.0),
    ]
}

fn horizon(mut node: Value) -> Value {
    node["released"] = json!(false);
    node
}

fn send(robot: &mut Robot, order: &Value) {
    robot.on_order(order.to_string().as_bytes());
}

fn instant(robot: &mut Robot, action: &Value) {
    let mut message = serde_json::to_value(header()).unwrap();
    message["actions"] = json!([action]);
    robot.on_instant_actions(message.to_string().as_bytes());
}

/// Ticks until `done`, which must come within 120 s of the robot's time.
fn until(robot: &mut Robot, what: &str, done: impl Fn(&Robot) -> bool) {
    for _ in 0..2400 {
        if done(robot) {
            return;
        }
        robot.tick(DT);
    }
    panic!("never {what}: {}", state(robot));
}

fn ids(states: &Value, key: &str) -> Vec<String> {
    states
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s[key].as_str().unwrap().to_owned())
        .collect()
}

fn status_of(robot: &Robot, id: &str) -> String {
    let state = state(robot);
    ["actionStates", "instantActionStates"]
        .iter()
        .flat_map(|key| state[key].as_array().unwrap())
        .find(|s| s["actionId"] == id)
        .map_or_else(
            || "none".to_owned(),
            |s| s["actionStatus"].as_str().unwrap().to_owned(),
        )
}

/// The type, level and references of every error the robot reports.
fn errors(robot: &Robot) -> Vec<(String, String, String)> {
    let state = state(robot);
    state["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            let references: Vec<String> = e["errorReferences"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| {
                    format!(
                        "{}={}",
                        r["referenceKey"].as_str().unwrap(),
                        r["referenceValue"].as_str().unwrap()
                    )
                })
                .collect();
            (
                e["errorType"].as_str().unwrap().to_owned(),
                e["errorLevel"].as_str().unwrap().to_owned(),
                references.join(" "),
            )
        })
        .collect()
}

fn near(robot: &Robot, x: f64, y: f64) -> bool {
    (robot.x - x).hypot(robot.y - y) < 1e-6
}

#[test]
fn a_robot_drives_its_order_and_reports_only_what_is_ahead() {
    let mut r = robot("");
    send(&mut r, &order("o1", 0, &three()));
    let s = state(&r);
    // The first node is where the robot is: reached, never ahead.
    assert_eq!(ids(&s["nodeStates"], "nodeId"), ["B", "C"]);
    assert_eq!(ids(&s["edgeStates"], "edgeId"), ["e1", "e3"]);
    assert_eq!(
        (&s["lastNodeId"], &s["lastNodeSequenceId"]),
        (&json!("A"), &json!(0))
    );
    assert!(errors(&r).is_empty() && r.take_state_wanted());

    until(&mut r, "at B", |r| r.last_node_id == "B");
    let s = state(&r);
    assert!(near(&r, 4.0, 0.0));
    assert_eq!(ids(&s["nodeStates"], "nodeId"), ["C"]);
    assert_eq!(ids(&s["edgeStates"], "edgeId"), ["e3"]);
    assert_eq!(s["lastNodeSequenceId"], 2);

    until(&mut r, "done", Robot::idle);
    r.tick(DT);
    let s = state(&r);
    assert!(near(&r, 4.0, 4.0));
    assert_eq!(
        (&s["orderId"], &s["driving"]),
        (&json!("o1"), &json!(false))
    );
    assert_eq!(s["edgeStates"], json!([]));
}

#[test]
fn a_robot_speeds_up_and_slows_down_within_its_limits() {
    let mut r = robot("");
    let mut o = order(
        "o1",
        0,
        &[
            node(0, "A", 0.0, 0.0),
            node(2, "B", 20.0, 0.0),
            node(4, "C", 30.0, 0.0),
        ],
    );
    o["edges"][1]["maximumSpeed"] = json!(0.6);
    send(&mut r, &o);
    let (mut fastest, mut before) = (0.0_f64, 0.0);
    while !r.idle() {
        r.tick(DT);
        fastest = fastest.max(r.v);
        assert!(r.v - before < 0.5 * DT + 1e-9, "sped up too hard");
        assert!(
            before - r.v < 0.5 * DT + CREEP_MPS + 1e-9,
            "braked too hard: {before} to {}",
            r.v
        );
        if r.last_node_id == "B" {
            assert!(r.v <= 0.6 + 1e-9, "{} on the slow edge", r.v);
        }
        before = r.v;
    }
    assert!((fastest - 1.5).abs() < 1e-9);
}

#[test]
#[expect(
    clippy::many_single_char_names,
    reason = "nodes by their names in the order"
)]
fn a_robot_stops_at_the_end_of_its_base_until_an_update_extends_it() {
    let mut r = robot("");
    let [a, b, c] = <[Value; 3]>::try_from(three()).unwrap();
    send(&mut r, &order("o1", 0, &[a, b.clone(), horizon(c.clone())]));
    assert_eq!(state(&r)["nodeStates"][1]["released"], false);
    until(&mut r, "at B", |r| r.last_node_id == "B");
    for _ in 0..200 {
        r.tick(DT);
    }
    assert!(near(&r, 4.0, 0.0), "it stays at the end of its base");
    assert_eq!(state(&r)["newBaseRequest"], true);
    assert!(!r.idle(), "with a horizon it waits, and is not idle");

    send(&mut r, &order("o1", 1, &[b, c]));
    let s = state(&r);
    assert_eq!(
        (&s["orderUpdateId"], &s["newBaseRequest"]),
        (&json!(1), &json!(false))
    );
    assert_eq!(s["nodeStates"].as_array().unwrap().len(), 1);
    until(&mut r, "at C", |r| r.last_node_id == "C");
    assert!(near(&r, 4.0, 4.0));
}

#[test]
fn an_update_in_time_keeps_the_robot_moving() {
    let mut r = robot("");
    let far = |s: u32, id: &str, x: f64| node(s, id, x, 0.0);
    send(
        &mut r,
        &order(
            "o1",
            0,
            &[
                far(0, "A", 0.0),
                far(2, "B", 10.0),
                horizon(far(4, "C", 20.0)),
            ],
        ),
    );
    until(&mut r, "asking for base", |r| r.events().new_base_request);
    assert!(r.last_node_id == "A" && r.v > 1.0);
    send(
        &mut r,
        &order("o1", 1, &[far(2, "B", 10.0), far(4, "C", 20.0)]),
    );
    let mut slowest = f64::INFINITY;
    while r.x < 15.0 {
        r.tick(DT);
        slowest = slowest.min(r.v);
    }
    assert!(slowest > 1.0, "it slowed to {slowest}");
}

#[test]
#[expect(
    clippy::many_single_char_names,
    reason = "nodes by their names in the order"
)]
fn an_update_replaces_the_horizon_with_its_actions() {
    let mut r = robot("");
    let [a, mut b, mut c] = <[Value; 3]>::try_from(three()).unwrap();
    b["actions"] = json!([action("base", "pick", "HARD")]);
    c["actions"] = json!([action("gone", "drop", "HARD")]);
    send(&mut r, &order("o1", 0, &[a, b.clone(), horizon(c)]));
    assert_eq!(
        ids(&state(&r)["actionStates"], "actionId"),
        ["base", "gone"]
    );
    let mut d = node(4, "D", 8.0, 0.0);
    d["actions"] = json!([action("new", "drop", "HARD")]);
    send(&mut r, &order("o1", 1, &[b, d]));
    let s = state(&r);
    assert_eq!(ids(&s["actionStates"], "actionId"), ["base", "new"]);
    assert_eq!(ids(&s["nodeStates"], "nodeId"), ["B", "D"]);
    until(&mut r, "done", Robot::idle);
    assert!(near(&r, 8.0, 0.0));
}

#[test]
fn a_done_order_goes_on_with_an_update_from_its_last_node() {
    let mut r = robot("");
    send(&mut r, &order("o1", 0, &three()));
    until(&mut r, "done", Robot::idle);
    // The decision node again, then new actions on the same spot.
    let mut again = node(6, "C", 4.0, 4.0);
    again["actions"] = json!([action("p", "pick", "HARD")]);
    send(&mut r, &order("o1", 1, &[node(4, "C", 4.0, 4.0), again]));
    assert!(errors(&r).is_empty());
    until(&mut r, "picked", |r| status_of(r, "p") == "FINISHED");
    assert_eq!(r.last_node_sequence_id, 6);
}

/// Every refusal of section 6.1.4 before the robot has an order, by what it reports.
#[test]
#[expect(clippy::too_many_lines, reason = "one table of refusals")]
fn an_order_the_robot_cannot_take_is_refused_by_its_error() {
    let edit = |change: &dyn Fn(&mut Value)| {
        let mut o = order("o1", 0, &three());
        change(&mut o);
        o
    };
    let id = "orderId=o1 orderUpdateId=0";
    let warning = "WARNING";
    let cases = [
        (
            edit(&|o| o["nodes"] = json!([])),
            "VALIDATION_FAILURE",
            warning,
            String::new(),
        ),
        (
            edit(&|o| o["edges"][1]["sequenceId"] = json!(5)),
            "VALIDATION_FAILURE",
            warning,
            String::new(),
        ),
        (
            edit(&|o| o["nodes"][1]["released"] = json!(false)),
            "VALIDATION_FAILURE",
            warning,
            String::new(),
        ),
        (
            edit(&|o| o["nodes"][0]["released"] = json!("yes")),
            "VALIDATION_FAILURE",
            warning,
            String::new(),
        ),
        (
            edit(&|o| o["edges"][0]["maximumSpeed"] = Value::Null),
            "VALIDATION_FAILURE",
            warning,
            String::new(),
        ),
        (
            edit(&|o| o["serialNumber"] = json!("V2")),
            "VALIDATION_FAILURE",
            warning,
            String::new(),
        ),
        (
            edit(&|o| {
                o["nodes"][1]["actions"] =
                    json!([action("a", "pick", "HARD"), action("a", "drop", "HARD")]);
            }),
            "VALIDATION_FAILURE",
            warning,
            String::new(),
        ),
        (
            edit(&|o| {
                o["edges"][0]["trajectory"] =
                    json!({ "controlPoints": [{ "x": 0.0, "y": 0.0 }, { "x": 9.0, "y": 0.0 }] });
            }),
            "VALIDATION_FAILURE",
            warning,
            " edgeId=e1 nodeId=B".to_owned(),
        ),
        (
            edit(&|o| o["edges"][0]["corridor"] = json!({ "leftWidth": 1.0, "rightWidth": 1.0 })),
            "UNSUPPORTED_PARAMETER",
            "CRITICAL",
            " parameter=order.edges.corridor".to_owned(),
        ),
        (
            edit(&|o| o["nodes"][1]["actions"] = json!([action("a", "dance", "NONE")])),
            "INVALID_ORDER_ACTION",
            warning,
            " actionId=a".to_owned(),
        ),
        (
            edit(&|o| {
                let mut a = action("a", "pick", "HARD");
                a["actionParameters"] = json!([{ "key": "height", "value": 9.5 }]);
                o["nodes"][1]["actions"] = json!([a]);
            }),
            "INVALID_ORDER_ACTION",
            warning,
            " actionId=a".to_owned(),
        ),
        (
            edit(&|o| o["edges"][0]["actions"] = json!([action("a", "pick", "HARD")])),
            "INVALID_ORDER_ACTION",
            warning,
            " actionId=a".to_owned(),
        ),
        (
            edit(&|o| o["nodes"][0]["nodePosition"]["x"] = json!(1.0)),
            "START_NODE_OUT_OF_RANGE",
            warning,
            " nodeId=A".to_owned(),
        ),
        (
            edit(&|o| o["nodes"][2]["nodeId"] = json!("island")),
            "NO_ROUTE_TO_TARGET",
            warning,
            " nodeId=island".to_owned(),
        ),
        (
            edit(&|o| o["nodes"][2]["nodePosition"]["mapId"] = json!("other")),
            "NO_ROUTE_TO_TARGET",
            warning,
            " nodeId=C".to_owned(),
        ),
        (
            edit(&|o| o["nodes"][2]["nodePosition"]["mapId"] = json!("nowhere")),
            "UNKNOWN_MAP_ID",
            warning,
            " mapId=nowhere".to_owned(),
        ),
        (
            edit(&|o| o["nodes"][2]["nodePosition"]["mapId"] = json!("old")),
            "UNKNOWN_MAP_ID",
            warning,
            " mapId=old".to_owned(),
        ),
        (
            edit(&|o| o["edges"][1]["orientation"] = json!(1.57)),
            "ORIENTATION_UNREACHABLE",
            warning,
            " edgeId=e3".to_owned(),
        ),
    ];
    for (o, kind, level, more) in cases {
        let mut r = robot("unreachable_nodes = [\"island\"]");
        send(&mut r, &o);
        let expected = (kind.to_owned(), level.to_owned(), format!("{id}{more}"));
        assert_eq!(errors(&r), [expected], "{o}");
        assert_eq!(state(&r)["orderId"], "", "nothing of it is taken");

        // Reported until an order is taken.
        r.tick(DT);
        assert_eq!(errors(&r).len(), 1);
        send(&mut r, &order("o2", 0, &three()));
        assert!(errors(&r).is_empty());
    }

    let mut r = robot("");
    r.on_order(b"{ not json");
    assert_eq!(
        errors(&r),
        [(
            "VALIDATION_FAILURE".to_owned(),
            warning.to_owned(),
            String::new()
        )]
    );
    let long: Vec<Value> = (0..201_u32)
        .map(|i| node(2 * i, &format!("n{i}"), 0.0, 0.0))
        .collect();
    send(&mut r, &order("o1", 0, &long));
    assert_eq!(errors(&r)[1].0, "INSUFFICIENT_MEMORY");
    assert_eq!(errors(&r)[1].1, "URGENT");
}

/// The limit is on one message: the horizon an update replaces does not count.
#[test]
fn an_update_may_be_as_long_as_the_horizon_it_replaces() {
    let mut r = robot("");
    let way = |from: u32, released: u32| -> Vec<Value> {
        (from..200)
            .map(|i| {
                let n = node(2 * i, &format!("n{i}"), f64::from(i), 0.0);
                if i < released { n } else { horizon(n) }
            })
            .collect()
    };
    send(&mut r, &order("o1", 0, &way(0, 3)));
    assert_eq!(state(&r)["nodeStates"].as_array().unwrap().len(), 199);
    send(&mut r, &order("o1", 1, &way(2, 5)));
    assert_eq!((errors(&r), r.order_update_id), (vec![], 1));
    assert_eq!(state(&r)["nodeStates"].as_array().unwrap().len(), 199);
    until(&mut r, "at the end of the new base", |r| {
        r.last_node_id == "n4"
    });
}

/// Every refusal of section 6.1.4 against an order under way, which goes on.
#[test]
fn an_order_under_way_goes_on_past_every_refused_one() {
    let mut r = robot("");
    send(&mut r, &order("o1", 0, &three()));
    let mut second = order("o1", 1, &[node(4, "C", 4.0, 4.0), node(6, "D", 8.0, 4.0)]);
    send(&mut r, &second);
    assert!(errors(&r).is_empty());

    // The same again is no error, and is answered with a state.
    let _ = r.take_state_wanted();
    second["headerId"] = json!(77);
    second["timestamp"] = json!("2026-01-01T00:00:09.000Z");
    send(&mut r, &second);
    assert!(errors(&r).is_empty() && r.take_state_wanted());

    let mut changed = second.clone();
    changed["nodes"][1]["nodeId"] = json!("E");
    for (o, kind) in [
        (order("o1", 0, &three()), "OUTDATED_ORDER_UPDATE"),
        (changed, "SAME_ORDER_UPDATE_ID"),
        (order("o2", 0, &three()), "OTHER_ORDER_ACTIVE"),
        (
            order("o1", 2, &[node(4, "C", 4.0, 4.0), node(6, "E", 8.0, 0.0)]),
            "VALIDATION_FAILURE",
        ),
    ] {
        r.errors.clear();
        send(&mut r, &o);
        assert_eq!(
            errors(&r).iter().map(|e| e.0.as_str()).collect::<Vec<_>>(),
            [kind]
        );
        assert_eq!(errors(&r)[0].1, "WARNING");
    }
    until(&mut r, "done", Robot::idle);
    assert_eq!((r.order_id.as_str(), r.last_node_id.as_str()), ("o1", "D"));
    assert!(
        !errors(&r).is_empty(),
        "a refusal stands until an order is taken"
    );
    // An update of an order it never had: the first message was lost.
    send(
        &mut r,
        &order("o3", 1, &[node(6, "D", 8.0, 4.0), node(8, "F", 9.0, 4.0)]),
    );
    assert_eq!(errors(&r).last().unwrap().0, "VALIDATION_FAILURE");
    assert_eq!(r.order_id, "o1");
}

#[test]
fn a_robot_in_another_mode_takes_no_order_and_no_action() {
    let mut r = robot("operating_mode = \"MANUAL\"");
    send(&mut r, &order("o1", 0, &three()));
    assert_eq!(errors(&r)[0].0, "MOBILE_ROBOT_NOT_AVAILABLE");
    instant(&mut r, &action("p", "startPause", "NONE"));
    assert_eq!(status_of(&r, "p"), "FAILED");

    // Intervened, it takes the order and does not run it.
    let mut r = robot("operating_mode = \"INTERVENED\"");
    send(&mut r, &order("o1", 0, &three()));
    for _ in 0..100 {
        r.tick(DT);
    }
    assert!(errors(&r).is_empty() && near(&r, 0.0, 0.0) && !r.idle());
    instant(&mut r, &action("c", "cancelOrder", "NONE"));
    r.tick(DT);
    assert_eq!(status_of(&r, "c"), "FINISHED");
}

#[test]
fn a_robot_starts_from_a_node_whose_deviation_reaches_it() {
    let mut r = robot("");
    let mut o = order("o1", 0, &three());
    o["nodes"][0]["nodePosition"]["x"] = json!(-1.0);
    o["nodes"][0]["nodePosition"]["allowedDeviationXY"] =
        json!({ "a": 0.5, "b": 2.0, "theta": 0.0 });
    send(&mut r, &o);
    assert_eq!(
        errors(&r)[0].0,
        "START_NODE_OUT_OF_RANGE",
        "0.5 m along x is short"
    );
    o["nodes"][0]["nodePosition"]["allowedDeviationXY"]["theta"] = json!(FRAC_PI_2);
    send(&mut r, &o);
    assert!(errors(&r).is_empty(), "turned, its 2 m lie along x");

    // Without a position, only the node it stands on will do.
    let mut o = order("o1", 0, &three());
    o["nodes"][0]
        .as_object_mut()
        .unwrap()
        .remove("nodePosition");
    let mut r = robot("");
    send(&mut r, &o);
    assert_eq!(errors(&r)[0].0, "START_NODE_OUT_OF_RANGE");
    r.last_node_id = "A".to_owned();
    send(&mut r, &o);
    assert!(errors(&r).is_empty());
}

/// A (0, 0) to B (2, 2) along a quarter circle about (0, 2).
fn curved(id: &str) -> Value {
    let mut o = order(id, 0, &[node(0, "A", 0.0, 0.0), node(2, "B", 2.0, 2.0)]);
    o["edges"][0]["trajectory"] = json!({
        "degree": 2, "knotVector": [0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        "controlPoints": [
            { "x": 0.0, "y": 0.0 }, { "x": 2.0, "y": 0.0, "weight": FRAC_1_SQRT_2 }, { "x": 2.0, "y": 2.0 },
        ],
    });
    o
}

#[test]
fn a_robot_follows_a_trajectory_and_keeps_to_its_turning_speed() {
    let mut r = robot("");
    let o = curved("o1");
    send(&mut r, &o);
    assert_eq!(
        state(&r)["edgeStates"][0]["trajectory"],
        o["edges"][0]["trajectory"]
    );
    while !r.idle() {
        r.tick(DT);
        assert!(
            (r.x.hypot(r.y - 2.0) - 2.0).abs() < 2e-3,
            "off the circle at ({}, {})",
            r.x,
            r.y
        );
        assert!(r.omega.abs() < 1.05, "turned at {} rad/s", r.omega);
    }
    assert!(near(&r, 2.0, 2.0) && (r.theta - FRAC_PI_2).abs() < 0.01);

    let mut plain = robot("trajectories = false");
    send(&mut plain, &o);
    assert_eq!(errors(&plain)[0].0, "UNSUPPORTED_PARAMETER");
    assert!(
        errors(&plain)[0]
            .2
            .ends_with("parameter=order.edges.trajectory")
    );
    let sheet = |r: &Robot| catalogue::factsheet(&header(), &r.config).to_string();
    assert!(sheet(&r).contains("order.edges.trajectory\""));
    assert!(!sheet(&plain).contains("order.edges.trajectory"));
}

#[test]
fn a_robot_drives_backwards_and_turns_on_a_node_as_asked() {
    let mut r = robot("");
    let mut o = order("o1", 0, &[node(0, "A", 0.0, 0.0), node(2, "B", -3.0, 0.0)]);
    o["edges"][0]["orientation"] = json!(PI);
    o["nodes"][1]["nodePosition"]["theta"] = json!(1.0);
    send(&mut r, &o);
    until(&mut r, "moving", |r| r.v > 0.0);
    assert!(r.theta.abs() < 0.02, "it backs up without turning round");
    assert!(state(&r)["velocity"]["vx"].as_f64().unwrap() < 0.0);
    until(&mut r, "there", |r| near(r, -3.0, 0.0));
    assert_eq!(
        r.last_node_id, "A",
        "not traversed before it faces as asked"
    );
    until(&mut r, "done", Robot::idle);
    assert!((r.theta - 1.0).abs() <= FACING_RAD);
}

#[test]
fn a_robot_picks_and_drops_where_its_order_says() {
    let mut r = robot("");
    let mut o = order("o1", 0, &three());
    let mut pick = action("p", "pick", "HARD");
    pick["actionParameters"] =
        json!([{ "key": "loadId", "value": "L7" }, { "key": "loadType", "value": "EPAL" }]);
    o["nodes"][1]["actions"] = json!([pick]);
    o["nodes"][2]["actions"] = json!([action("d", "drop", "SOFT")]);
    send(&mut r, &o);
    assert_eq!(
        (status_of(&r, "p").as_str(), &state(&r)["loads"]),
        ("WAITING", &json!([]))
    );
    until(&mut r, "picking", |r| status_of(r, "p") == "RUNNING");
    assert!(near(&r, 4.0, 0.0) && !r.events().driving);
    until(&mut r, "picked", |r| status_of(r, "p") == "FINISHED");
    assert!(near(&r, 4.0, 0.0), "a hard action holds the robot");
    assert_eq!(
        state(&r)["loads"],
        json!([{ "loadId": "L7", "loadType": "EPAL", "loadPosition": "LHD1" }])
    );
    until(&mut r, "done", Robot::idle);
    assert_eq!(
        (status_of(&r, "d").as_str(), &state(&r)["loads"]),
        ("FINISHED", &json!([]))
    );
}

#[test]
fn a_robot_started_with_a_load_says_so_and_drops_it() {
    let mut r = robot("start_loaded = true");
    assert_eq!(state(&r)["loads"], json!([{ "loadPosition": "LHD1" }]));
    let mut o = order("o1", 0, &three());
    o["nodes"][1]["actions"] = json!([action("d", "drop", "HARD")]);
    send(&mut r, &o);
    until(&mut r, "dropped", |r| status_of(r, "d") == "FINISHED");
    assert_eq!(state(&r)["loads"], json!([]));
}

#[test]
fn a_drop_with_no_load_fails_and_stops_the_order() {
    let mut r = robot("");
    let mut o = order("o1", 0, &three());
    o["nodes"][1]["actions"] = json!([action("d", "drop", "HARD")]);
    send(&mut r, &o);
    until(&mut r, "failed", |r| status_of(r, "d") == "FAILED");
    assert_eq!(
        errors(&r),
        [(
            "TRANSFER_FAILED".to_owned(),
            "CRITICAL".to_owned(),
            "actionId=d nodeId=B".to_owned()
        )]
    );
    for _ in 0..200 {
        r.tick(DT);
    }
    assert!(
        near(&r, 4.0, 0.0) && !r.idle(),
        "it goes no further and keeps its order"
    );
    // An update is no new order: what stopped the robot still does.
    send(
        &mut r,
        &order("o1", 1, &[node(4, "C", 4.0, 4.0), node(6, "D", 8.0, 4.0)]),
    );
    assert_eq!(r.order_update_id, 1);
    assert_eq!(errors(&r)[0].0, "TRANSFER_FAILED");
    instant(&mut r, &action("c", "cancelOrder", "NONE"));
    r.tick(DT);
    send(
        &mut r,
        &order("o2", 0, &[node(0, "B", 4.0, 0.0), node(2, "C", 4.0, 4.0)]),
    );
    assert!(errors(&r).is_empty());
    until(&mut r, "done", Robot::idle);
}

#[test]
fn actions_of_one_node_run_by_their_blocking_types() {
    let mut r = robot("transfer_s = 1.0");
    let mut o = order("o1", 0, &three());
    o["nodes"][1]["actions"] = json!([
        action("pick", "pick", "SOFT"),
        action("stop", "stopCharging", "NONE"),
        action("drop", "drop", "HARD"),
    ]);
    send(&mut r, &o);
    until(&mut r, "picking", |r| status_of(r, "pick") == "RUNNING");
    assert_eq!(status_of(&r, "stop"), "FINISHED", "beside the pick");
    assert_eq!(status_of(&r, "drop"), "WAITING", "alone, after both");
    until(&mut r, "dropping", |r| status_of(r, "drop") == "RUNNING");
    assert_eq!(status_of(&r, "pick"), "FINISHED");
}

#[test]
fn a_canceled_order_ends_where_the_robot_comes_to_stand() {
    let mut r = robot("");
    let mut o = order("o1", 0, &three());
    o["nodes"][1]["actions"] = json!([action("p", "pick", "HARD")]);
    send(&mut r, &o);
    until(&mut r, "under way", |r| r.x > 1.0);
    instant(&mut r, &action("c", "cancelOrder", "NONE"));
    assert_eq!(
        (status_of(&r, "c").as_str(), status_of(&r, "p").as_str()),
        ("RUNNING", "FAILED")
    );
    until(&mut r, "canceled", |r| status_of(r, "c") == "FINISHED");
    let s = state(&r);
    assert!(r.x < 4.0 && !r.events().driving, "it stops short of B");
    assert_eq!(
        (&s["nodeStates"], &s["edgeStates"]),
        (&json!([]), &json!([]))
    );
    assert_eq!(
        (&s["orderId"], &s["lastNodeId"]),
        (&json!("o1"), &json!("A"))
    );

    // No update of it, then either way to start again from between two nodes.
    send(
        &mut r,
        &order("o1", 1, &[node(4, "C", 4.0, 4.0), node(6, "D", 0.0, 4.0)]),
    );
    assert_eq!(errors(&r)[0].0, "ORDER_UPDATE_FOLLOWING_CANCEL");
    let mut wide = order("o2", 0, &[node(0, "A", 0.0, 0.0), node(2, "B", 4.0, 0.0)]);
    wide["nodes"][0]["nodePosition"]["allowedDeviationXY"] =
        json!({ "a": 5.0, "b": 5.0, "theta": 0.0 });
    let here = order(
        "o2",
        0,
        &[node(0, "here", r.x, r.y), node(2, "B", 4.0, 0.0)],
    );
    for o in [wide, here] {
        let mut next = robot("");
        (next.x, next.last_node_id) = (r.x, "A".to_owned());
        send(&mut next, &o);
        assert!(errors(&next).is_empty());
        until(&mut next, "done", Robot::idle);
        assert!(near(&next, 4.0, 0.0));
    }
}

#[test]
fn a_curve_left_half_way_is_taken_up_where_the_robot_stands() {
    let mut r = robot("");
    send(&mut r, &curved("o1"));
    until(&mut r, "under way", |r| r.since_last_node > 1.0);
    instant(&mut r, &action("c", "cancelOrder", "NONE"));
    until(&mut r, "canceled", |r| status_of(r, "c") == "FINISHED");
    let mut o = curved("o2");
    o["nodes"][0]["nodePosition"]["allowedDeviationXY"] =
        json!({ "a": 5.0, "b": 5.0, "theta": 0.0 });
    send(&mut r, &o);
    let mut before = (r.x, r.y);
    while !r.idle() {
        r.tick(DT);
        let step = (r.x - before.0).hypot(r.y - before.1);
        assert!(step < 1.5 * DT + 1e-6, "it jumped {step} m");
        before = (r.x, r.y);
        assert!((r.x.hypot(r.y - 2.0) - 2.0).abs() < 2e-3, "off the circle");
    }
    assert!(near(&r, 2.0, 2.0));
}

#[test]
fn a_robot_that_stops_only_on_nodes_cancels_at_the_next() {
    let mut r = robot("cancels_at_node = true");
    send(&mut r, &order("o1", 0, &three()));
    until(&mut r, "under way", |r| r.x > 1.0);
    instant(&mut r, &action("c", "cancelOrder", "NONE"));
    r.tick(DT);
    assert_eq!(
        ids(&state(&r)["nodeStates"], "nodeId"),
        ["B"],
        "only the node it stops on is left"
    );
    until(&mut r, "canceled", |r| status_of(r, "c") == "FINISHED");
    assert!(near(&r, 4.0, 0.0) && r.last_node_id == "B" && r.idle());

    // Too fast for the next node, it goes on to the one after.
    let mut r = robot("cancels_at_node = true");
    let far = |s: u32, id: &str, x: f64| node(s, id, x, 0.0);
    send(
        &mut r,
        &order(
            "o1",
            0,
            &[far(0, "A", 0.0), far(2, "B", 10.0), far(4, "C", 20.0)],
        ),
    );
    until(&mut r, "close to B", |r| r.x > 9.5);
    instant(&mut r, &action("c", "cancelOrder", "NONE"));
    until(&mut r, "canceled", |r| status_of(r, "c") == "FINISHED");
    assert!(near(&r, 20.0, 0.0));
}

#[test]
fn a_transfer_under_way_ends_before_its_order_is_canceled() {
    let mut r = robot("");
    let mut o = order("o1", 0, &three());
    o["nodes"][1]["actions"] = json!([action("p", "pick", "HARD")]);
    send(&mut r, &o);
    until(&mut r, "picking", |r| status_of(r, "p") == "RUNNING");
    instant(&mut r, &action("c", "cancelOrder", "NONE"));
    r.tick(DT);
    assert_eq!(
        (status_of(&r, "c").as_str(), status_of(&r, "p").as_str()),
        ("RUNNING", "RUNNING")
    );
    until(&mut r, "canceled", |r| status_of(r, "c") == "FINISHED");
    assert_eq!(status_of(&r, "p"), "FINISHED");
    assert!(near(&r, 4.0, 0.0) && r.loads.len() == 1);
}

#[test]
fn a_cancel_with_nothing_to_cancel_fails() {
    let mut r = robot("");
    instant(&mut r, &action("c1", "cancelOrder", "NONE"));
    assert_eq!(status_of(&r, "c1"), "FAILED");
    assert_eq!(
        errors(&r),
        [(
            "NO_ORDER_TO_CANCEL".to_owned(),
            "WARNING".to_owned(),
            "actionId=c1".to_owned()
        )]
    );

    send(&mut r, &order("o1", 0, &three()));
    let mut other = action("c2", "cancelOrder", "NONE");
    other["actionParameters"] = json!([{ "key": "orderId", "value": "o9" }]);
    instant(&mut r, &other);
    assert_eq!(status_of(&r, "c2"), "FAILED");
    until(&mut r, "done", Robot::idle);
    assert_eq!(r.last_node_id, "C", "its order went on");
}

#[test]
fn a_pause_holds_the_robot_and_its_transfer_until_it_ends() {
    let mut r = robot("");
    let mut o = order("o1", 0, &three());
    o["nodes"][1]["actions"] = json!([action("p", "pick", "HARD")]);
    send(&mut r, &o);
    until(&mut r, "under way", |r| r.x > 1.0);
    instant(&mut r, &action("s1", "startPause", "NONE"));
    assert_eq!(
        (status_of(&r, "s1").as_str(), &state(&r)["paused"]),
        ("RUNNING", &json!(false))
    );
    until(&mut r, "paused", |r| r.paused);
    let x = r.x;
    assert_eq!(status_of(&r, "s1"), "FINISHED");
    assert!(x < 4.0 && !r.events().driving);
    for _ in 0..100 {
        r.tick(DT);
    }
    assert!((r.x - x).abs() < 1e-9);
    instant(&mut r, &action("s2", "stopPause", "NONE"));
    assert_eq!(
        (status_of(&r, "s2").as_str(), r.paused),
        ("FINISHED", false)
    );

    until(&mut r, "picking", |r| status_of(r, "p") == "RUNNING");
    instant(&mut r, &action("s3", "startPause", "NONE"));
    r.tick(DT);
    assert_eq!(status_of(&r, "p"), "PAUSED");
    for _ in 0..400 {
        r.tick(DT);
    }
    assert_eq!(
        status_of(&r, "p"),
        "PAUSED",
        "20 s on, a 5 s pick is not done"
    );
    instant(&mut r, &action("s4", "stopPause", "NONE"));
    until(&mut r, "done", Robot::idle);
    assert_eq!(
        (status_of(&r, "p").as_str(), r.last_node_id.as_str()),
        ("FINISHED", "C")
    );
}

/// Ticks for `seconds` of the robot's time.
fn pass(robot: &mut Robot, seconds: f64) {
    let end = (seconds / DT).round();
    let mut ticks = 0.0;
    while ticks < end {
        robot.tick(DT);
        ticks += 1.0;
    }
}

#[test]
fn a_pause_at_the_panel_shows_in_paused_alone() {
    let mut r = robot("panel = { pauses_after_s = 2.0, resumes_after_s = 3.0 }");
    send(&mut r, &order("o1", 0, &three()));
    until(&mut r, "paused", |r| r.paused);
    let s = state(&r);
    assert_eq!(
        (&s["paused"], &s["driving"], &s["instantActionStates"]),
        (&json!(true), &json!(false), &json!([]))
    );
    let x = r.x;
    assert!(x > 0.0 && x < 4.0, "it was on its way: {x}");
    pass(&mut r, 2.9);
    assert!(r.paused && (r.x - x).abs() < 1e-9);
    pass(&mut r, 0.2);
    let s = state(&r);
    assert_eq!(
        (&s["paused"], &s["instantActionStates"]),
        (&json!(false), &json!([]))
    );
    until(&mut r, "paused again", |r| r.paused);
    until(&mut r, "done", Robot::idle);
    assert!(errors(&r).is_empty() && r.last_node_id == "C");
}

#[test]
fn the_fleet_and_the_panel_end_each_others_pauses_as_the_robot_is_set() {
    // Someone at the panel ends the fleet's pause, whose action stays done.
    let mut r = robot("panel = { resumes_after_s = 3.0 }");
    send(&mut r, &order("o1", 0, &three()));
    instant(&mut r, &action("s", "startPause", "NONE"));
    until(&mut r, "paused", |r| r.paused);
    until(&mut r, "let go on", |r| !r.paused);
    assert_eq!(status_of(&r, "s"), "FINISHED");
    until(&mut r, "done", Robot::idle);

    let panel = "panel = { pauses_after_s = 1.0 }";
    let mut r = robot(panel);
    until(&mut r, "paused", |r| r.paused);
    instant(&mut r, &action("t", "stopPause", "NONE"));
    assert_eq!((status_of(&r, "t").as_str(), r.paused), ("FINISHED", false));

    let mut r = robot(&panel.replace(" }", ", yields = false }"));
    until(&mut r, "paused", |r| r.paused);
    instant(&mut r, &action("s", "startPause", "NONE"));
    assert_eq!(status_of(&r, "s"), "FINISHED", "it is paused already");
    instant(&mut r, &action("t", "stopPause", "NONE"));
    assert_eq!((status_of(&r, "t").as_str(), r.paused), ("FAILED", true));
    assert_eq!(
        errors(&r),
        [(
            "INVALID_INSTANT_ACTION".to_owned(),
            "WARNING".to_owned(),
            "actionId=t".to_owned()
        )]
    );
}

#[test]
fn an_instant_action_goes_through_its_phases_before_it_takes_effect() {
    let phases =
        "instant_action_phases = { waiting_s = 0.5, initializing_s = 0.5, running_s = 0.5 }";
    let mut r = robot(phases);
    send(&mut r, &order("o1", 0, &three()));
    until(&mut r, "under way", |r| r.v > 0.5);
    instant(&mut r, &action("p", "startPause", "NONE"));
    instant(&mut r, &action("q", "stateRequest", "NONE"));
    let _ = r.take_state_wanted();
    let mut seen = vec![status_of(&r, "p")];
    let mut asked = vec![status_of(&r, "q")];
    for _ in 0..200 {
        let v = r.v;
        r.tick(DT);
        let now = status_of(&r, "p");
        if seen.last() != Some(&now) {
            seen.push(now);
        }
        let now = status_of(&r, "q");
        if asked.last() != Some(&now) {
            asked.push(now);
        }
        // The robot goes on as before until the action takes effect.
        assert!(r.v >= v || !r.coming.iter().any(|c| c.action.action_id == "p"));
    }
    assert_eq!(seen, ["WAITING", "INITIALIZING", "RUNNING", "FINISHED"]);
    assert!(r.paused);
    // A request has nothing to do while running.
    assert_eq!(asked, ["WAITING", "INITIALIZING", "FINISHED"]);
    assert!(r.take_state_wanted());

    // Two that contradict each other take effect in the order they came.
    instant(&mut r, &action("t", "stopPause", "NONE"));
    instant(&mut r, &action("u", "startPause", "NONE"));
    pass(&mut r, 1.25);
    assert_eq!((status_of(&r, "t").as_str(), r.paused), ("RUNNING", true));
    pass(&mut r, 1.0);
    assert_eq!(
        (status_of(&r, "t").as_str(), status_of(&r, "u").as_str()),
        ("FINISHED", "FINISHED")
    );
    assert!(r.paused);

    // An order goes on until its cancel takes effect, and one done by then has
    // nothing left to cancel.
    let mut r = robot(phases);
    send(&mut r, &order("o1", 0, &three()));
    instant(&mut r, &action("c", "cancelOrder", "NONE"));
    pass(&mut r, 1.4);
    assert!(!r.canceled && r.v > 0.0);
    until(&mut r, "canceled", |r| status_of(r, "c") == "FINISHED");
    assert!(r.idle() && r.last_node_id == "A");
    let mut next = order(
        "o2",
        0,
        &[node(0, "H", r.x, 0.0), node(2, "I", r.x + 0.1, 0.0)],
    );
    next["nodes"][0]["nodePosition"]["allowedDeviationXY"] =
        json!({ "a": 1.0, "b": 1.0, "theta": 0.0 });
    send(&mut r, &next);
    assert!(errors(&r).is_empty() && !r.idle());
    instant(&mut r, &action("d", "cancelOrder", "NONE"));
    until(&mut r, "over", |r| status_of(r, "d") == "FAILED");
    assert_eq!(errors(&r)[0].0, "NO_ORDER_TO_CANCEL");
}

#[test]
fn a_refused_instant_action_fails_and_changes_nothing() {
    let mut r = robot("refuses = { startPause = 1, stopPause = 1, cancelOrder = 2 }");
    send(&mut r, &order("o1", 0, &three()));
    let refused = |r: &mut Robot, id: &str, kind: &str| {
        instant(r, &action(id, kind, "NONE"));
        assert_eq!(status_of(r, id), "FAILED");
        assert_eq!(
            errors(r),
            [(
                "INVALID_INSTANT_ACTION".to_owned(),
                "WARNING".to_owned(),
                format!("actionId={id}")
            )]
        );
    };
    refused(&mut r, "s1", "startPause");
    pass(&mut r, 1.0);
    assert!(!r.paused && r.v > 0.0);
    refused(&mut r, "c1", "cancelOrder");
    refused(&mut r, "c2", "cancelOrder");
    assert!(!r.canceled && !r.idle());

    // The next of its kind is done, and the error is over with it.
    instant(&mut r, &action("s2", "startPause", "NONE"));
    assert!(errors(&r).is_empty());
    until(&mut r, "paused", |r| r.paused);
    refused(&mut r, "t1", "stopPause");
    pass(&mut r, 1.0);
    assert!(r.paused);
    instant(&mut r, &action("t2", "stopPause", "NONE"));
    assert!(!r.paused);
    instant(&mut r, &action("c3", "cancelOrder", "NONE"));
    until(&mut r, "canceled", |r| status_of(r, "c3") == "FINISHED");
}

#[test]
fn an_action_the_robot_lacks_is_in_no_factsheet_and_is_refused() {
    let named = |r: &Robot| -> Vec<String> {
        let sheet = catalogue::factsheet(&header(), r.config());
        schema::check("factsheet", &sheet);
        ids(
            &sheet["protocolFeatures"]["mobileRobotActions"],
            "actionType",
        )
    };
    let whole = named(&robot(""));
    let mut r = robot("lacks = [\"clearInstantActions\", \"pick\"]");
    let gone: Vec<_> = whole.iter().filter(|a| !named(&r).contains(a)).collect();
    assert_eq!(gone, ["pick", "clearInstantActions"]);

    instant(&mut r, &action("q", "stateRequest", "NONE"));
    instant(&mut r, &action("x", "clearInstantActions", "NONE"));
    assert_eq!(status_of(&r, "x"), "FAILED");
    assert_eq!(errors(&r)[0].2, "actionId=x");
    assert_eq!(
        ids(&state(&r)["instantActionStates"], "actionId"),
        ["q", "x"],
        "nothing was cleared"
    );
    let mut o = order("o1", 0, &three());
    o["nodes"][1]["actions"] = json!([action("p", "pick", "HARD")]);
    send(&mut r, &o);
    assert!(
        errors(&r)
            .iter()
            .any(|e| e.0 == "INVALID_ORDER_ACTION" && e.2.contains("actionId=p"))
    );
}

fn initialize(id: &str, (x, y, theta): (f64, f64, f64), map: &str) -> Value {
    let mut a = action(id, "initializePosition", "NONE");
    a["actionParameters"] = json!([
        { "key": "x", "value": x },
        { "key": "y", "value": y },
        { "key": "theta", "value": theta },
        { "key": "mapId", "value": map },
        { "key": "lastNodeId", "value": "A" },
    ]);
    a
}

#[test]
fn a_lost_robot_finds_itself_only_by_a_place_near_its_own() {
    let mut r = robot("start_lost = true");
    let s = state(&r);
    assert_eq!(s["mobileRobotPosition"]["localized"], false);
    assert_eq!(errors(&r)[0].0, "LOCALIZATION_ERROR");
    assert_eq!(errors(&r)[0].1, "FATAL");
    send(&mut r, &order("o1", 0, &three()));
    assert_eq!(errors(&r)[1].0, "START_NODE_OUT_OF_RANGE");

    for (id, place, map) in [
        ("far", (9.0, 0.0, 0.0), "m"),
        ("turned", (0.0, 0.0, 3.0), "m"),
        ("map", (0.0, 0.0, 0.0), "other"),
    ] {
        instant(&mut r, &initialize(id, place, map));
        r.tick(DT);
        assert_eq!(status_of(&r, id), "FAILED");
        let s = state(&r);
        assert_eq!(s["mobileRobotPosition"]["localized"], false, "{id}");
    }

    instant(&mut r, &initialize("near", (1.0, -0.5, 0.3), "m"));
    let s = state(&r);
    assert_eq!(status_of(&r, "near"), "FINISHED");
    assert_eq!(s["mobileRobotPosition"]["localized"], true);
    assert_eq!(
        s["mobileRobotPosition"]["x"], 0.0,
        "where it measures itself"
    );
    assert_eq!(s["lastNodeId"], "A");
    assert!(errors(&r).iter().all(|e| e.0 != "LOCALIZATION_ERROR"));
    send(&mut r, &order("o1", 0, &three()));
    until(&mut r, "done", Robot::idle);
    assert!(near(&r, 4.0, 4.0));
}

#[test]
fn a_robot_that_knows_its_place_refuses_one_far_from_it() {
    let mut r = robot("");
    send(&mut r, &order("o1", 0, &three()));
    until(&mut r, "moving", |r| r.v > 0.5);
    let here = (r.x, 0.0, 0.0);
    instant(&mut r, &initialize("moving", here, "m"));
    assert_eq!(status_of(&r, "moving"), "FAILED");
    until(&mut r, "done", Robot::idle);
    r.tick(DT);
    let facing = r.theta;
    for (id, x, took) in [("near", 4.4, "FINISHED"), ("far", 7.0, "FAILED")] {
        instant(&mut r, &initialize(id, (x, 4.0, facing), "m"));
        assert_eq!(status_of(&r, id), took);
        assert!(near(&r, 4.0, 4.0));
        assert_eq!(state(&r)["mobileRobotPosition"]["localized"], true);
    }
    let mut half = initialize("half", (4.0, 4.0, 0.0), "m");
    half["actionParameters"].as_array_mut().unwrap().pop();
    instant(&mut r, &half);
    assert_eq!(status_of(&r, "half"), "FAILED");
}

#[test]
fn a_battery_drains_driving_and_fills_charging() {
    let mut r = robot("start_charge = 99.0\ncharge_per_second = 1.0\ndrain_per_metre = 0.5");
    let mut o = order("o1", 0, &three());
    o["nodes"][2]["actions"] = json!([action("c", "startCharging", "HARD")]);
    send(&mut r, &o);
    until(&mut r, "charging", |r| r.charging);
    assert!((r.charge - 95.0).abs() < 1e-6, "8 m used 4 %: {}", r.charge);
    assert_eq!(
        (
            status_of(&r, "c").as_str(),
            &state(&r)["powerSupply"]["charging"]
        ),
        ("FINISHED", &json!(true))
    );
    until(&mut r, "full", |r| !r.charging);
    assert!(
        (r.charge - 100.0).abs() < 1e-9,
        "it ends the charge itself when full"
    );

    // Told to stop, and told to drive.
    let mut r = robot("");
    instant(&mut r, &action("a", "startCharging", "NONE"));
    assert!(r.charging);
    instant(&mut r, &action("b", "stopCharging", "NONE"));
    assert!(!r.charging);
    instant(&mut r, &action("d", "startCharging", "NONE"));
    send(&mut r, &order("o1", 0, &three()));
    until(&mut r, "driving", |r| r.v > 0.0);
    assert!(!r.charging);
    instant(&mut r, &action("e", "startCharging", "NONE"));
    assert_eq!(status_of(&r, "e"), "FAILED");
    assert_eq!(errors(&r)[0].0, "CHARGING_FAILED");
}

/// 'FINISHED' says that the charge has begun or ended (Table 5), and the robot says
/// so in `powerSupply.charging` at once, which is an event (section 6.6).
#[test]
fn a_charge_begun_or_ended_is_told_with_its_action() {
    let mut r = robot("start_charge = 50.0");
    let resting = r.events();
    instant(&mut r, &action("a", "startCharging", "NONE"));
    let s = state(&r);
    assert_eq!(
        (status_of(&r, "a").as_str(), &s["powerSupply"]["charging"]),
        ("FINISHED", &json!(true))
    );
    assert!(resting.charging != r.events().charging && resting != r.events());
    // Idempotent (Table 4).
    instant(&mut r, &action("b", "startCharging", "NONE"));
    assert!(status_of(&r, "b") == "FINISHED" && r.charging);
    for id in ["c", "d"] {
        instant(&mut r, &action(id, "stopCharging", "NONE"));
        assert!(status_of(&r, id) == "FINISHED" && !r.charging);
    }
    assert!(errors(&r).is_empty());

    let mut full = robot("start_charge = 100.0");
    instant(&mut full, &action("a", "startCharging", "NONE"));
    assert!(status_of(&full, "a") == "FAILED" && !full.charging);
    assert_eq!(
        errors(&full),
        [(
            "CHARGING_FAILED".to_owned(),
            "WARNING".to_owned(),
            "actionId=a".to_owned()
        )]
    );
}

/// A charge begun is an action done: the robot is idle (section 6.6.8), takes a new
/// order as it charges, and charges on until the order stops it or drives it off.
#[test]
fn a_charging_robot_takes_a_new_order() {
    let charging = || {
        let mut r = robot("start_charge = 50.0");
        let mut o = order("o1", 0, &three()[..2]);
        o["nodes"][1]["actions"] = json!([action("c", "startCharging", "HARD")]);
        send(&mut r, &o);
        until(&mut r, "charging", |r| r.charging);
        assert!(r.idle());
        r
    };
    let away = [node(0, "B", 4.0, 0.0), node(2, "C", 4.0, 4.0)];

    let mut r = charging();
    let mut o = order("o2", 0, &away);
    o["nodes"][0]["actions"] = json!([action("s", "stopCharging", "HARD")]);
    send(&mut r, &o);
    assert!(errors(&r).is_empty() && r.charging);
    until(&mut r, "stopped charging", |r| !r.charging);
    assert_eq!(status_of(&r, "s"), "FINISHED");
    assert!(near(&r, 4.0, 0.0), "before it leaves");
    until(&mut r, "at C", |r| r.last_node_id == "C");

    let mut r = charging();
    send(&mut r, &order("o2", 0, &away));
    assert!(errors(&r).is_empty() && r.charging);
    until(&mut r, "at C", |r| r.last_node_id == "C");
    assert!(!r.charging);
}

#[test]
fn an_empty_battery_stops_the_robot_and_says_so() {
    let mut r = robot("start_charge = 12.0\ndrain_per_metre = 5.0");
    send(&mut r, &order("o1", 0, &three()));
    until(&mut r, "low", |r| !r.errors.is_empty());
    assert_eq!(
        (errors(&r)[0].0.as_str(), errors(&r)[0].1.as_str()),
        ("BATTERY_LOW", "URGENT")
    );
    until(&mut r, "empty", |r| r.errors.len() == 2);
    until(&mut r, "standing", |r| r.v <= 0.0);
    let s = state(&r);
    assert_eq!(s["powerSupply"]["stateOfCharge"], 0.0);
    assert!(!r.idle());
}

#[test]
fn a_robot_that_hides_its_charge_leaves_out_that_field_alone() {
    let said = state(&robot("hide_charge = true"));
    assert_eq!(said["powerSupply"], json!({ "charging": false }));
}

#[test]
fn an_instant_action_the_robot_cannot_do_is_reported_until_it_takes_one() {
    let mut r = robot("");
    let hard = action("h", "stateRequest", "HARD");
    for (a, id) in [
        (action("x", "dance", "NONE"), "x"),
        (hard, "h"),
        (action("k", "pick", "NONE"), "k"),
    ] {
        instant(&mut r, &a);
        assert_eq!(status_of(&r, id), "FAILED");
        assert_eq!(
            errors(&r),
            [(
                "INVALID_INSTANT_ACTION".to_owned(),
                "WARNING".to_owned(),
                format!("actionId={id}")
            )]
        );
    }
    instant(&mut r, &action("s", "stateRequest", "NONE"));
    assert!(errors(&r).is_empty() && r.take_state_wanted());
    instant(&mut r, &action("f", "factsheetRequest", "NONE"));
    assert!(r.take_factsheet_wanted() && !r.take_factsheet_wanted());
    assert_eq!(status_of(&r, "f"), "FINISHED");

    // Sent twice, it is done once.
    instant(&mut r, &action("f", "factsheetRequest", "NONE"));
    assert!(!r.take_factsheet_wanted());

    instant(&mut r, &action("clear", "clearInstantActions", "NONE"));
    assert_eq!(
        ids(&state(&r)["instantActionStates"], "actionId"),
        ["clear"]
    );
    r.on_instant_actions(b"[]");
    assert_eq!(errors(&r)[0].2, "topic=instantActions");
}

#[test]
fn only_what_the_standard_lists_is_a_reason_for_a_state() {
    let mut r = robot("");
    send(&mut r, &order("o1", 0, &three()));
    until(&mut r, "moving", |r| r.v > 0.5);
    let before = r.events();
    let (x, charge) = (r.x, r.charge);
    r.tick(DT);
    assert!(r.x > x && r.charge < charge);
    assert_eq!(r.events(), before, "moving on is no event");
    until(&mut r, "at B", |r| r.last_node_id == "B");
    assert_ne!(r.events(), before);
}
