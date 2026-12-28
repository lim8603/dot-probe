use super::*;
use crate::messages::{
    ActionState, ActiveEmergencyStop, ControlPoint, EdgeState, ErrorLevel, ErrorReference,
    NodeState, OperatingMode, SafetyState,
};

fn header() -> Header {
    Header::new(1, "2026-12-24T12:00:00.000Z", "Probe", "VR-001")
}

fn route(nodes: u8) -> Route {
    Route {
        map_id: "floor-1".into(),
        lead_in: false,
        nodes: (0..nodes)
            .map(|i| RouteNode {
                id: format!("n{i}"),
                x: f64::from(i),
                y: 0.0,
                theta: None,
            })
            .collect(),
        links: (1..nodes)
            .map(|i| RouteLink {
                id: format!("l{i}"),
                ..RouteLink::default()
            })
            .collect(),
    }
}

fn pick() -> Action {
    Action {
        action_type: "pick".into(),
        action_id: String::new(),
        blocking_type: BlockingType::Hard,
        action_parameters: Vec::new(),
    }
}

fn book(nodes: u8, released: u32, actions: Vec<Action>) -> OrderBook {
    OrderBook::new(Uuid::from_u128(7), 1, route(nodes), actions, released).unwrap()
}

/// A robot standing idle that has held no order.
fn fresh() -> State {
    State {
        header: header(),
        maps: None,
        order_id: String::new(),
        order_update_id: 0,
        last_node_id: String::new(),
        last_node_sequence_id: 0,
        node_states: Vec::new(),
        edge_states: Vec::new(),
        mobile_robot_position: None,
        velocity: None,
        loads: None,
        driving: false,
        paused: None,
        action_states: Vec::new(),
        instant_action_states: Vec::new(),
        power_supply: None,
        operating_mode: OperatingMode::Automatic,
        errors: Vec::new(),
        safety_state: SafetyState {
            active_emergency_stop: ActiveEmergencyStop::None,
            field_violation: false,
        },
    }
}

/// The robot's report once it took `order` and traversed its node numbered `at`.
fn holding(order: &Order, at: u32) -> State {
    let last = order
        .nodes
        .iter()
        .find(|n| n.sequence_id == at)
        .expect("a node of the order");
    State {
        order_id: order.order_id.clone(),
        order_update_id: order.order_update_id,
        last_node_id: last.node_id.clone(),
        last_node_sequence_id: at,
        node_states: order
            .nodes
            .iter()
            .filter(|n| n.sequence_id > at)
            .map(|n| NodeState {
                node_id: n.node_id.clone(),
                sequence_id: n.sequence_id,
                released: n.released,
            })
            .collect(),
        edge_states: order
            .edges
            .iter()
            .filter(|e| e.sequence_id > at)
            .map(|e| EdgeState {
                edge_id: e.edge_id.clone(),
                sequence_id: e.sequence_id,
                released: e.released,
            })
            .collect(),
        action_states: order
            .nodes
            .iter()
            .flat_map(|n| &n.actions)
            .map(|a| ActionState {
                action_id: a.action_id.clone(),
                action_type: Some(a.action_type.clone()),
                action_status: ActionStatus::Waiting,
                action_result: None,
            })
            .collect(),
        ..fresh()
    }
}

fn refusing(error_type: &str, references: &[(&str, &str)]) -> State {
    State {
        errors: vec![RobotError {
            error_type: error_type.into(),
            error_level: ErrorLevel::Warning,
            error_references: references
                .iter()
                .map(|(key, value)| ErrorReference {
                    reference_key: (*key).into(),
                    reference_value: (*value).into(),
                })
                .collect(),
            error_description: None,
            error_hint: None,
        }],
        ..fresh()
    }
}

fn released(order: &Order) -> (Vec<u32>, Vec<u32>) {
    let nodes = order.nodes.iter().filter(|n| n.released);
    let edges = order.edges.iter().filter(|e| e.released);
    (
        nodes.map(|n| n.sequence_id).collect(),
        edges.map(|e| e.sequence_id).collect(),
    )
}

/// The base is what the fleet released, the rest of the route the horizon, and
/// an edge is released only with both its nodes.
#[test]
fn the_first_order_releases_up_to_the_node_the_fleet_named() {
    let order = book(5, 2, vec![pick()]).message(header());
    assert_eq!(order.order_update_id, 0);
    assert_eq!(released(&order), (vec![0, 2, 4], vec![1, 3]));
    let numbers: Vec<u32> = order.nodes.iter().map(|n| n.sequence_id).collect();
    assert_eq!(numbers, [0, 2, 4, 6, 8]);
    assert_eq!(order.edges.len(), 4);
    assert!(order.nodes[..4].iter().all(|n| n.actions.is_empty()));
    assert_eq!(
        order.nodes[4].actions[0].action_id,
        format!("{}.0", order.order_id)
    );
}

/// A long route goes out in parts to a robot that names how many nodes it takes. It is
/// driven to its end all the same.
#[test]
fn an_order_stays_within_what_the_robot_takes() {
    let mut book = book(50, 49, vec![pick()]);
    book.limit_nodes(Some(20));
    let mut at = 0;
    for update in 0.. {
        let order = book.message(header());
        assert_eq!(order.order_update_id, update);
        assert!(order.nodes.len() <= 10, "{}", order.nodes.len());
        assert_eq!(order.edges.len() + 1, order.nodes.len());
        assert_eq!(order.nodes[0].sequence_id, 2 * at, "stitched on");
        at = released(&order).0.into_iter().max().unwrap() / 2;
        let ends = at == 49;
        let last = order.nodes.last().unwrap();
        assert_eq!(!last.actions.is_empty(), ends, "the pick is at the end");
        let state = holding(&order, 2 * at);
        if ends {
            break;
        }
        assert_eq!(book.read(&state), Outcome::UnderWay);
        assert!(book.advance());
    }
}

/// A robot that names no limit is told the whole way at once.
#[test]
fn an_order_with_no_limit_goes_out_whole() {
    let mut book = book(50, 0, Vec::new());
    book.limit_nodes(None);
    assert_eq!(book.message(header()).nodes.len(), 50);
}

/// The rest of a long route waits until the robot has driven enough of what it holds:
/// one that counts both together takes no more than its limit.
#[test]
fn the_rest_of_a_long_order_waits_for_room() {
    for most in [3_usize, 4, 7, 20] {
        let mut book = book(30, 29, Vec::new());
        book.limit_nodes(u32::try_from(most).ok());
        let first = book.message(header());
        let mut state = holding(&first, 0);
        while state.last_node_sequence_id < 58 {
            assert_eq!(book.read(&state), Outcome::UnderWay);
            let at = state.last_node_sequence_id;
            if book.advance() {
                // What is new comes after the base the robot has left.
                let update = book.message(header());
                let from = update.nodes[0].sequence_id;
                state.node_states.retain(|n| n.sequence_id <= from);
                let new = holding(&update, from).node_states;
                state.node_states.extend(new);
                state.order_update_id = update.order_update_id;
                assert!(state.node_states.len() <= most, "at {at} of {most}");
            } else {
                let next = state.node_states.remove(0);
                assert!(next.released, "left standing at {at} of {most}");
                state.last_node_id = next.node_id;
                state.last_node_sequence_id = next.sequence_id;
            }
        }
    }
}

/// An update starts at the last node of the base before it, whose content it
/// repeats, and numbers on from there.
#[test]
fn an_update_is_stitched_on_at_the_end_of_the_base() {
    let mut book = book(5, 2, Vec::new());
    let first = book.message(header());
    assert_eq!(book.read(&holding(&first, 0)), Outcome::UnderWay);
    book.release(3);
    assert!(book.advance());
    let update = book.message(header());
    assert_eq!(update.order_id, first.order_id);
    assert_eq!(update.order_update_id, 1);
    assert_eq!(update.nodes[0], first.nodes[2], "the stitching node");
    assert_eq!(released(&update), (vec![4, 6], vec![5]));
}

/// Until the robot says it holds a message, the same goes out again and no other
/// is made: a robot that missed one update could take none after it.
#[test]
fn no_update_is_made_before_the_last_is_held() {
    let mut book = book(6, 1, Vec::new());
    let first = book.message(header());
    book.release(2);
    assert!(!book.advance(), "the order itself is not held yet");
    assert_eq!(book.message(header()), first, "the same again");
    assert_eq!(book.released_to_robot(), None);

    book.read(&holding(&first, 0));
    assert_eq!(book.released_to_robot(), Some(1));
    assert!(book.advance());
    let update = book.message(header());
    book.release(4);
    assert!(!book.advance(), "the update is not held yet");
    assert_eq!(book.message(header()), update);

    // It reports on, still holding the order as first sent: that is how far it
    // may drive.
    assert_eq!(book.read(&holding(&first, 2)), Outcome::UnderWay);
    assert!(book.awaits_word());
    assert_eq!(book.released_to_robot(), Some(1));

    book.read(&holding(&update, 2));
    assert_eq!(book.released_to_robot(), Some(2));
    assert!(book.advance());
    assert_eq!(book.message(header()).nodes[0].sequence_id, 4);
}

/// A release never shrinks, and one past the route's end stops there.
#[test]
fn a_release_only_grows() {
    let mut book = book(4, 2, Vec::new());
    let first = book.message(header());
    book.read(&holding(&first, 0));
    book.release(1);
    assert!(!book.advance());
    book.release(99);
    assert!(book.advance());
    let update = book.message(header());
    assert!(update.nodes.iter().all(|n| n.released));
}

/// The last node's number may still be one of an earlier order: until the robot
/// traverses a node of this one, the nodes left say how far it is.
#[test]
fn a_number_left_from_an_earlier_order_is_not_progress() {
    let mut book = book(5, 4, Vec::new());
    let order = book.message(header());
    let mut state = holding(&order, 0);
    state.last_node_sequence_id = 8;
    state.last_node_id = "elsewhere".into();
    assert_eq!(book.read(&state), Outcome::UnderWay);
    assert_eq!(book.next(), Some(1));
    book.read(&holding(&order, 6));
    assert_eq!(book.next(), Some(4));
}

/// The task is done once the last node is traversed and its action finished, not
/// before.
#[test]
fn an_order_is_done_with_its_last_action() {
    let mut book = book(3, 2, vec![pick()]);
    let order = book.message(header());
    let mut state = holding(&order, 4);
    state.action_states[0].action_status = ActionStatus::Running;
    assert_eq!(book.read(&state), Outcome::UnderWay);
    assert_eq!(book.next(), Some(3));
    state.action_states[0].action_status = ActionStatus::Finished;
    assert_eq!(book.read(&state), Outcome::Done);
}

/// A robot asked to work where it stands traverses no node: its last node is the
/// order's only one, whatever number it reached it by.
#[test]
fn an_order_of_one_node_is_done_with_its_action() {
    let mut book = book(1, 0, vec![pick()]);
    let order = book.message(header());
    let mut state = holding(&order, 0);
    state.last_node_sequence_id = 12;
    assert_eq!(book.read(&state), Outcome::UnderWay);
    state.action_states[0].action_status = ActionStatus::Finished;
    assert_eq!(book.read(&state), Outcome::Done);
}

#[test]
fn an_action_that_fails_fails_the_task_with_the_robots_reason() {
    for status in [ActionStatus::Failed, ActionStatus::Retriable] {
        let mut book = book(2, 1, vec![pick()]);
        let mut state = holding(&book.message(header()), 2);
        state.action_states[0].action_status = status;
        state.action_states[0].action_result = Some("no load".into());
        assert_eq!(book.read(&state), Outcome::Failed("no load".into()));
    }
}

/// A refusal counts only when it names this order: the errors of an order before
/// stand until the robot takes a new one.
#[test]
fn a_refusal_names_the_order_it_refuses() {
    let mut book = book(3, 2, Vec::new());
    let id = book.id().to_owned();
    let other = order_id(Uuid::from_u128(8), 1, 2, "C");
    assert_eq!(
        book.read(&refusing("OTHER_ORDER_ACTIVE", &[("orderId", &other)])),
        Outcome::Unheard
    );
    assert_eq!(
        book.read(&refusing("LOW_BATTERY", &[("orderId", &id)])),
        Outcome::Unheard,
        "an error, but not a refusal"
    );
    assert_eq!(
        book.read(&refusing("UNKNOWN_MAP_ID", &[("orderId", &id)])),
        Outcome::Refused("UNKNOWN_MAP_ID".into())
    );
}

/// A robot refuses an update and drives on with what it held.
#[test]
fn a_refused_update_is_told_from_the_order_it_holds() {
    let mut book = book(4, 1, Vec::new());
    let first = book.message(header());
    book.read(&holding(&first, 0));
    book.release(3);
    assert!(book.advance());
    let id = book.id().to_owned();
    let with = |update: &str| State {
        errors: refusing(
            "INSUFFICIENT_MEMORY",
            &[("orderId", &id), ("orderUpdateId", update)],
        )
        .errors,
        ..holding(&first, 0)
    };
    assert_eq!(book.read(&with("0")), Outcome::UnderWay, "an earlier one");
    assert_eq!(
        book.read(&with("1")),
        Outcome::Refused("INSUFFICIENT_MEMORY".into())
    );
}

/// A cancelled robot clears its nodes and fails its actions; that is the order
/// given up, not a failure.
#[test]
fn a_cancelled_order_ends_once_the_robot_has_let_it_go() {
    let mut book = book(4, 3, vec![pick()]);
    let order = book.message(header());
    book.read(&holding(&order, 2));
    let action = book.cancel(true);
    assert_eq!(action.blocking_type, BlockingType::None);
    assert_eq!(action, book.cancel(true), "asked again, the same action");
    assert_eq!(book.read(&holding(&order, 2)), Outcome::UnderWay);
    book.release(3);
    assert!(!book.advance(), "a cancelled order gets no update");

    let mut state = holding(&order, 2);
    state.node_states.clear();
    state.edge_states.clear();
    state.action_states[0].action_status = ActionStatus::Running;
    assert_eq!(
        book.read(&state),
        Outcome::UnderWay,
        "its action still runs"
    );
    state.action_states[0].action_status = ActionStatus::Failed;
    state.driving = true;
    assert_eq!(book.read(&state), Outcome::UnderWay, "it still rolls");
    state.driving = false;
    assert_eq!(book.read(&state), Outcome::Cancelled);
}

/// The cancel came too late: the work is done, and is reported so.
#[test]
fn an_order_done_before_its_cancel_is_done() {
    let mut book = book(2, 1, Vec::new());
    let order = book.message(header());
    book.read(&holding(&order, 0));
    book.cancel(true);
    assert_eq!(book.read(&holding(&order, 2)), Outcome::Done);
}

/// An order cancelled before the robot said it held it ends once the robot has
/// answered the cancel, though it had nothing to cancel.
#[test]
fn an_order_the_robot_never_took_can_be_cancelled() {
    let mut book = book(2, 1, Vec::new());
    let cancel = book.cancel(true);
    assert!(!book.awaits_word(), "it is not sent again");
    assert_eq!(book.read(&fresh()), Outcome::Unheard);
    let mut state = fresh();
    state.instant_action_states = vec![ActionState {
        action_id: cancel.action_id,
        action_type: None,
        action_status: ActionStatus::Failed,
        action_result: None,
    }];
    assert_eq!(book.read(&state), Outcome::Cancelled);
}

/// A person took the robot over, or it restarted: the order is gone short of its
/// end.
#[test]
fn an_order_the_robot_no_longer_holds_is_dropped() {
    let mut taken_over = book(4, 3, Vec::new());
    let order = taken_over.message(header());
    taken_over.read(&holding(&order, 2));
    let mut state = holding(&order, 2);
    state.operating_mode = OperatingMode::Manual;
    state.node_states.clear();
    state.edge_states.clear();
    assert_eq!(taken_over.read(&state), Outcome::Dropped);

    let mut restarted = book(4, 3, Vec::new());
    restarted.read(&holding(&order, 2));
    assert_eq!(restarted.read(&fresh()), Outcome::Dropped);
}

/// It ran out of base and waits: the horizon is still in its report.
#[test]
fn a_robot_waiting_at_the_end_of_its_base_still_holds_the_order() {
    let mut book = book(5, 1, Vec::new());
    let order = book.message(header());
    assert_eq!(book.read(&holding(&order, 2)), Outcome::UnderWay);
    assert_eq!(book.next(), Some(2));
}

#[test]
fn an_order_id_reads_back_as_its_task_and_try() {
    let task = Uuid::from_u128(9);
    assert_eq!(task_of(&order_id(task, 3, 4, "E")), Some((task, 3)));
    assert_eq!(task_of(""), None);
    assert_eq!(task_of("ORD-001"), None);
}

#[test]
fn a_route_that_does_not_join_up_makes_no_order() {
    let mut broken = route(3);
    broken.links.pop();
    let made = OrderBook::new(Uuid::from_u128(7), 1, broken, Vec::new(), 0);
    assert_eq!(made.unwrap_err(), RouteError::Links { nodes: 3, links: 1 });
    let made = OrderBook::new(Uuid::from_u128(7), 1, route(0), Vec::new(), 0);
    assert_eq!(made.unwrap_err(), RouteError::Empty);
}

/// The standard's knots run from 0 to 1. Spreading a curve's own over that range
/// leaves every point of it where it was.
#[test]
fn a_curves_knots_are_spread_over_the_unit_range() {
    let half = std::f64::consts::FRAC_1_SQRT_2;
    let arc = probe_math::nurbs::Nurbs {
        degree: 2,
        knot_vector: vec![2.0, 2.0, 2.0, 5.0, 5.0, 5.0],
        control_points: [(0.0, 0.0, 1.0), (3.0, 0.0, half), (3.0, 3.0, 1.0)]
            .map(|(x, y, weight)| probe_math::nurbs::ControlPoint { x, y, weight })
            .to_vec(),
    };
    let points = |c: &probe_math::nurbs::Nurbs| {
        c.control_points
            .iter()
            .map(|p| ControlPoint {
                x: p.x,
                y: p.y,
                weight: p.weight,
            })
            .collect::<Vec<_>>()
    };
    let sent = trajectory(2, &arc.knot_vector, points(&arc)).expect("a curve");
    assert_eq!(sent.knot_vector, [0.0, 0.0, 0.0, 1.0, 1.0, 1.0]);
    let read = probe_math::nurbs::Nurbs {
        knot_vector: sent.knot_vector,
        ..arc.clone()
    };
    for i in 0..=20 {
        let u = f64::from(i) / 20.0;
        let (a, b) = (arc.point(3.0f64.mul_add(u, 2.0)), read.point(u));
        assert!((a[0] - b[0]).hypot(a[1] - b[1]) < 1e-12, "at {u}");
    }
    assert!(trajectory(1, &[1.0, 1.0], Vec::new()).is_none());
}

#[test]
fn an_angle_is_brought_within_half_a_turn() {
    use std::f64::consts::PI;
    assert!((wrapped(1.5 * PI) + 0.5 * PI).abs() < 1e-12);
    assert!((wrapped(-PI) + PI).abs() < 1e-12, "the ends are allowed");
}
