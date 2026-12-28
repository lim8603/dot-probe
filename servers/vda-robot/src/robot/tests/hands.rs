//! A person at the robot: what each manual mode leaves of its order.

use super::*;
use crate::roster::Place;

use OperatingMode::{Automatic, Intervened, Manual};

fn mode(robot: &Robot) -> OperatingMode {
    robot.events().operating_mode
}

/// Lets a tick pass, and holds the robot to what the standard says of a mode that
/// clears the order: it is reported with the order cleared, and the order is there
/// until it is.
fn tick(robot: &mut Robot) {
    let had = robot.events();
    robot.tick(DT);
    let has = robot.events();
    if has.operating_mode == Manual {
        assert!(has.node_states.is_empty() && has.edge_states.is_empty());
        assert!(has.action_states.iter().all(|a| a.action_status.ended()));
    } else {
        let gone = had.node_states.len() - has.node_states.len().min(had.node_states.len());
        assert!(gone <= 1, "cleared before the mode is told: {had:?}");
    }
    assert_eq!(has.order_id, had.order_id, "clearing keeps the order's id");
}

fn ticks_until(robot: &mut Robot, what: &str, done: impl Fn(&Robot) -> bool) {
    for _ in 0..4800 {
        if done(robot) {
            return;
        }
        tick(robot);
    }
    panic!("never {what}: {}", state(robot));
}

fn turn(robot: &mut Robot, to: OperatingMode) {
    robot.take_over(to);
    ticks_until(robot, "standing in the mode", |r| {
        r.stands() && r.leaving_for.is_none()
    });
}

fn drive_to(robot: &mut Robot, x: f64, y: f64) {
    robot.drive_to(Place { x, y, theta: None });
    ticks_until(robot, "driven there", |r| !r.is_being_driven());
    assert!(near(robot, x, y));
}

/// A (0, 0), B (10, 0), C (20, 0), D (20, 5).
fn way() -> Vec<Value> {
    vec![
        node(0, "A", 0.0, 0.0),
        node(2, "B", 10.0, 0.0),
        node(4, "C", 20.0, 0.0),
        node(6, "D", 20.0, 5.0),
    ]
}

/// A robot taken over in `to` as it drives from A to B, 4 m or more along.
fn taken_over(more: &str, nodes: &[Value], to: OperatingMode) -> Robot {
    let mut r = robot(more);
    send(&mut r, &order("o1", 0, nodes));
    until(&mut r, "on the way", |r| r.x > 4.0);
    turn(&mut r, to);
    assert!(r.x < 7.0 && r.last_node_id == "A");
    r
}

#[test]
fn an_intervened_robot_keeps_its_order_and_goes_on_with_it() {
    let mut r = taken_over("", &way(), Intervened);
    let stood = r.x;
    for _ in 0..200 {
        tick(&mut r);
    }
    let s = state(&r);
    assert_eq!(s["operatingMode"], "INTERVENED");
    assert_eq!(ids(&s["nodeStates"], "nodeId"), ["B", "C", "D"]);
    assert!(near(&r, stood, 0.0) && s["driving"] == json!(false));

    turn(&mut r, Automatic);
    ticks_until(&mut r, "done", Robot::idle);
    assert!(near(&r, 20.0, 5.0) && r.last_node_id == "D" && errors(&r).is_empty());
}

#[test]
fn an_intervened_robot_goes_on_from_where_it_was_put_on_its_way() {
    // Aside, back, ahead, and ahead past a node with nothing to do there.
    for (x, y, last) in [
        (6.0, 0.4, "A"),
        (1.0, 0.0, "A"),
        (9.0, -0.3, "A"),
        (14.0, 0.2, "B"),
    ] {
        let mut r = taken_over("", &way(), Intervened);
        drive_to(&mut r, x, y);
        assert_eq!((mode(&r), r.last_node_id.as_str()), (Intervened, last));
        turn(&mut r, Automatic);
        let (mut driven, mut before) = (0.0, [r.x, r.y]);
        while !r.idle() {
            tick(&mut r);
            driven += (r.x - before[0]).hypot(r.y - before[1]);
            before = [r.x, r.y];
        }
        let left = (20.0 - x) + 5.0 + y.abs();
        assert!((driven - left).abs() < 0.01, "{driven} m for {left} m");
        assert!(near(&r, 20.0, 5.0) && errors(&r).is_empty());
    }
}

#[test]
fn an_intervened_robot_put_off_its_way_clears_its_order_by_itself() {
    let mut nodes = way();
    nodes[2]["actions"] = json!([action("pick", "pick", "HARD")]);
    let mut r = taken_over("", &nodes, Intervened);
    drive_to(&mut r, 5.0, 8.0);
    let s = state(&r);
    assert_eq!(s["operatingMode"], "MANUAL");
    assert_eq!(
        (&s["orderId"], &s["orderUpdateId"], &s["lastNodeId"]),
        (&json!("o1"), &json!(0), &json!(""))
    );
    assert_eq!(status_of(&r, "pick"), "FAILED");

    // Back in automatic it has nothing to do, and takes no more of that order.
    turn(&mut r, Automatic);
    for _ in 0..200 {
        tick(&mut r);
    }
    assert!(near(&r, 5.0, 8.0) && r.idle());
    let more = [node(6, "D", 20.0, 5.0), node(8, "E", 25.0, 5.0)];
    send(&mut r, &order("o1", 1, &more));
    assert_eq!(errors(&r)[0].0, "VALIDATION_FAILURE");

    // One that starts where it stands, it does.
    let from_here = [node(0, "here", 5.0, 8.0), node(2, "D", 20.0, 5.0)];
    send(&mut r, &order("o2", 0, &from_here));
    assert!(errors(&r).is_empty());
    until(&mut r, "at D", |r| r.idle() && near(r, 20.0, 5.0));
}

#[test]
fn a_robot_driven_past_work_of_its_order_cannot_go_on() {
    let mut nodes = way();
    nodes[1]["actions"] = json!([action("pick", "pick", "HARD")]);
    let mut r = taken_over("", &nodes, Intervened);
    // Beside the node it can still go to it.
    drive_to(&mut r, 10.3, 0.0);
    assert_eq!((mode(&r), r.last_node_id.as_str()), (Intervened, "A"));
    drive_to(&mut r, 11.0, 0.0);
    assert_eq!(mode(&r), Manual);
}

#[test]
fn an_intervened_robot_holds_its_transfer_up_and_ends_it_only_in_place() {
    let mut nodes = way();
    nodes[1]["actions"] = json!([action("pick", "pick", "HARD")]);
    let at_work = || {
        let mut r = robot("");
        send(&mut r, &order("o1", 0, &nodes));
        until(&mut r, "picking", |r| status_of(r, "pick") == "RUNNING");
        turn(&mut r, Intervened);
        tick(&mut r);
        assert_eq!(status_of(&r, "pick"), "PAUSED");
        r
    };
    let mut r = at_work();
    turn(&mut r, Automatic);
    ticks_until(&mut r, "done", Robot::idle);
    assert!(status_of(&r, "pick") == "FINISHED" && !r.loads.is_empty());

    let mut r = at_work();
    drive_to(&mut r, 10.2, 0.0);
    assert_eq!(mode(&r), Manual);
    assert!(status_of(&r, "pick") == "FAILED" && r.loads.is_empty());
}

#[test]
fn a_robot_turned_to_manual_clears_its_order_once_what_runs_has_ended() {
    let mut nodes = way();
    nodes[1]["actions"] = json!([action("pick", "pick", "HARD")]);
    nodes[2]["actions"] = json!([action("drop", "drop", "HARD")]);
    let mut r = robot("");
    send(&mut r, &order("o1", 0, &nodes));
    until(&mut r, "picking", |r| status_of(r, "pick") == "RUNNING");
    r.take_over(Manual);
    // The pick cannot be canceled: until it ends the robot says neither that it is
    // in manual nor that its order is gone.
    tick(&mut r);
    assert_eq!(mode(&r), Automatic);
    assert_eq!(
        (status_of(&r, "pick"), status_of(&r, "drop")),
        ("RUNNING".to_owned(), "FAILED".to_owned())
    );
    assert_eq!(r.events().node_states.len(), 2);
    send(&mut r, &order("o1", 1, &nodes[3..]));
    assert_eq!(errors(&r)[0].0, "MOBILE_ROBOT_NOT_AVAILABLE");

    ticks_until(&mut r, "in manual", |r| mode(r) == Manual);
    assert!(status_of(&r, "pick") == "FINISHED" && !r.loads.is_empty());
    assert_eq!(state(&r)["lastNodeId"], "B", "it stands where it did");

    turn(&mut r, Automatic);
    assert!(errors(&r).is_empty(), "it is available again");
    for _ in 0..100 {
        tick(&mut r);
    }
    assert!(near(&r, 10.0, 0.0));
}

#[test]
fn a_robot_in_manual_forgets_its_node_only_when_moved_off_it() {
    let mut r = robot("");
    send(&mut r, &order("o1", 0, &way()[..1]));
    turn(&mut r, Manual);
    for _ in 0..100 {
        tick(&mut r);
    }
    assert_eq!(r.last_node_id, "A");
    drive_to(&mut r, 1.0, 0.0);
    assert_eq!(r.last_node_id, "");
}

#[test]
fn an_intervened_robot_takes_orders_and_updates_and_cancels_where_it_stands() {
    let mut r = robot("cancels_at_node = true");
    turn(&mut r, Intervened);
    send(&mut r, &order("o1", 0, &way()[..2]));
    assert!(errors(&r).is_empty());
    instant(&mut r, &action("p", "startPause", "NONE"));
    assert_eq!(status_of(&r, "p"), "FAILED");
    turn(&mut r, Automatic);
    until(&mut r, "on the way", |r| r.x > 4.0);
    turn(&mut r, Intervened);
    send(&mut r, &order("o1", 1, &way()[1..]));
    assert_eq!(r.events().node_states.len(), 3);

    // It cancels at the next node, but drives to none.
    instant(&mut r, &action("c", "cancelOrder", "NONE"));
    tick(&mut r);
    assert!(status_of(&r, "c") == "FINISHED" && r.idle());
    assert_eq!(mode(&r), Intervened);
}

#[test]
fn a_robot_carried_away_after_its_order_takes_no_update_of_it() {
    let mut r = robot("");
    send(&mut r, &order("o1", 0, &way()[..2]));
    until(&mut r, "done", Robot::idle);
    turn(&mut r, Intervened);
    drive_to(&mut r, 10.0, 6.0);
    assert_eq!(mode(&r), Intervened, "there is no order it could not do");
    send(&mut r, &order("o1", 1, &way()[1..]));
    assert_eq!(errors(&r)[0].0, "VALIDATION_FAILURE");
}

#[test]
fn the_person_of_the_roster_takes_the_robot_over_and_gives_it_back() {
    let mut r = robot(
        r#"person = { takes_over_after_s = 4.0, gives_back_after_s = 5.0, mode = "MANUAL", drives_to = [{ x = 3.0, y = 9.0 }, { x = 0.0, y = 9.0, theta = 0.0 }] }"#,
    );
    send(&mut r, &order("o1", 0, &way()));
    ticks_until(&mut r, "at the first place", |r| near(r, 3.0, 9.0));
    assert_eq!(mode(&r), Manual);
    ticks_until(&mut r, "given back", |r| mode(r) == Automatic);
    assert!(near(&r, 3.0, 9.0) && r.idle());
    ticks_until(&mut r, "at the second place", |r| near(r, 0.0, 9.0));
    ticks_until(&mut r, "given back", |r| mode(r) == Automatic);
    assert!(r.theta.abs() < 0.02);

    // Left where it stands, an intervened one does its order all the same.
    let mut r = robot(
        "person = { takes_over_after_s = 4.0, gives_back_after_s = 5.0, mode = \"INTERVENED\" }",
    );
    send(&mut r, &order("o1", 0, &way()));
    ticks_until(&mut r, "done", Robot::idle);
    assert!(near(&r, 20.0, 5.0) && r.taken_over > 2);
}

#[test]
fn a_key_turned_back_before_the_order_is_cleared_shows_the_mode_that_clears_it() {
    let mut nodes = way();
    nodes[0]["actions"] = json!([action("pick", "pick", "HARD")]);
    let plain = way();
    for picking in [false, true] {
        let mut r = robot("transfer_s = 1.0");
        send(
            &mut r,
            &order("o1", 0, if picking { &nodes } else { &plain }),
        );
        until(&mut r, "under way", |r| {
            r.x > 4.0 || picking && status_of(r, "pick") == "RUNNING"
        });
        r.take_over(Manual);
        tick(&mut r);
        r.give_back();
        assert_eq!(mode(&r), Automatic, "its order is not cleared yet");
        assert!(!r.takes_orders());
        ticks_until(&mut r, "in manual", |r| mode(r) == Manual);
        assert!(r.idle() && r.loads.len() == usize::from(picking));
        tick(&mut r);
        assert_eq!(mode(&r), Automatic);
        let at = r.x;
        pass(&mut r, 5.0);
        assert!(near(&r, at, 0.0), "it has nothing left to do");
    }
}

#[test]
fn a_robot_given_back_as_it_is_driven_stands_there() {
    for to in [Intervened, Manual] {
        let mut r = taken_over("", &way(), to);
        r.drive_to(Place {
            x: 9.0,
            y: 0.0,
            theta: None,
        });
        until(&mut r, "half way there", |r| r.x > 7.0);
        r.give_back();
        assert!(!r.is_being_driven() && r.stands());
        let at = r.x;
        ticks_until(&mut r, "at an end", Robot::idle);
        assert_eq!(mode(&r), Automatic);
        match to {
            Manual => assert!(near(&r, at, 0.0)),
            _ => assert!(near(&r, 20.0, 5.0)),
        }
    }
}

#[test]
fn nobody_drives_a_robot_they_did_not_take_over() {
    let mut r = robot("");
    r.drive_to(Place {
        x: 3.0,
        y: 0.0,
        theta: None,
    });
    assert!(!r.is_being_driven());
    pass(&mut r, 5.0);
    assert!(near(&r, 0.0, 0.0));
}
