//! A pick or drop that follows another at the same port: the robot stays docked after the one
//! before, and starts the next where it stands.

use super::*;
use crate::port_work::{
    CANNOT_LOOK_IN, Fork, NO_DOCKED_START, NOT_DOCKED, NOT_FOLLOWED_ON, NOT_LEFT_DOCKED,
    StaysInDock,
};

/// A pick or drop on `route` at the dock `B` of `on`, by a protocol that takes the next up
/// there or not.
fn transfer(
    direction: TransferDirection,
    route: &[&str],
    follow_on: bool,
    on: &(BundleNotice, Vec<u8>),
) -> pb::DispatchRequest {
    let mut body =
        probe_world::protocol::seeded_body(SEED, "Probe standard bidirectional IR").unwrap();
    body.follow_on = follow_on;
    let protocol = PinnedProtocol::new("b-1".into(), 2, "RF".into(), false, body);
    let mut request = port_task(&task(1), direction, Some(protocol), &on.0);
    request.route = route.iter().map(|&node| node.to_owned()).collect();
    request
}

/// [`transfer`] told to start where the one before left the robot.
fn from_there(
    direction: TransferDirection,
    route: &[&str],
    follow_on: bool,
    on: &(BundleNotice, Vec<u8>),
) -> pb::DispatchRequest {
    let mut request = transfer(direction, route, follow_on, on);
    request.equipment.as_mut().expect("a step").already_docked = true;
    request
}

const BOTH: [TransferDirection; 2] = [TransferDirection::Receive, TransferDirection::Deliver];

const FORK: Fork = Fork {
    lowered_mm: 100,
    raised_mm: 1_000,
    under_mm: 50,
    over_mm: 50,
    tolerance_mm: 5,
    leave_within_mm: None,
    wait_ms: 0,
};

/// The contact node of `on`, faced as the robot stands docked there.
fn contact(link: &Link, on: &(BundleNotice, Vec<u8>)) -> Pose {
    let on = bundle_ref(&on.0);
    let (x, y) = link.layouts.node(Some(&on), "B").expect("a node");
    Pose::new(x, y, 0.0)
}

fn refused(link: &mut Link, request: &pb::DispatchRequest) -> Option<String> {
    match link.offer(request) {
        Dispatch::Refuse(reason) => Some(reason),
        _ => None,
    }
}

/// Work told to start docked is taken only where the robot stands docked for it, with no
/// route to drive, at a port that takes it up so: taken as any other, it would drive out of
/// the dock and in again.
#[test]
fn work_starts_docked_only_where_the_robot_stands_docked_for_it() {
    let on = docked("f1");
    for direction in BOTH {
        let mut link = ready(&on);
        let there = from_there(direction, &["B"], true, &on);
        let nowhere = refused(&mut link, &there);
        assert_eq!(nowhere.as_deref(), Some(NOT_DOCKED), "no place known");
        let at = contact(&link, &on);
        for (pose, why) in [
            (
                Pose {
                    x: at.x - 0.15,
                    ..at
                },
                "short of the contact",
            ),
            (Pose { theta: 0.4, ..at }, "turned"),
        ] {
            link.sense_pose(pose);
            let refused = refused(&mut link, &there);
            assert_eq!(refused.as_deref(), Some(NOT_DOCKED), "{why}");
        }
        link.sense_pose(at);
        let by_a_route = from_there(direction, &["B", "A", "B"], true, &on);
        let refused_route = refused(&mut link, &by_a_route);
        assert_eq!(refused_route.as_deref(), Some(NOT_DOCKED));
        let not_there = from_there(direction, &["B"], false, &on);
        let refused_port = refused(&mut link, &not_there);
        assert_eq!(refused_port.as_deref(), Some(NOT_FOLLOWED_ON));
        // As one started since, or one whose last work there did not end well.
        let unknown = refused(&mut link, &there);
        assert_eq!(unknown.as_deref(), Some(NOT_LEFT_DOCKED));
        link.sense_left_docked(true);
        assert_eq!(refused(&mut link, &there), None, "{direction:?}");
    }
}

/// A robot that looks into a port from the entry node before it goes in neither stays in the
/// dock for the next transfer nor starts one there: it would find out only once it had begun.
/// Where the port trades signals it needs no look.
#[test]
fn a_robot_that_looks_in_from_the_entry_node_does_not_follow_on_without_signals() {
    let on = docked("f1");
    for signals in [false, true] {
        let mut link = ready(&on);
        link.identity.docking.looks_in = true;
        link.sense_left_docked(true);
        let at = contact(&link, &on);
        link.sense_pose(at);
        let mut there = from_there(TransferDirection::Receive, &["B"], true, &on);
        if !signals {
            let name = "Probe standard signal-less transfer";
            let mut body = probe_world::protocol::seeded_body(SEED, name).unwrap();
            body.follow_on = true;
            let protocol = PinnedProtocol::new("s-1".into(), 1, "NONE".into(), false, body);
            let receive = TransferDirection::Receive;
            let mut request = port_task(&task(1), receive, Some(protocol), &on.0);
            request.route = vec!["B".to_owned()];
            request.equipment.as_mut().expect("a step").already_docked = true;
            there = request;
        }
        let why = refused(&mut link, &there);
        assert_eq!(why.as_deref(), (!signals).then_some(CANNOT_LOOK_IN));

        let mut link = ready(&on);
        link.identity.docking.looks_in = true;
        let mut first = there;
        first.route = vec!["A".to_owned(), "B".to_owned()];
        first.equipment.as_mut().expect("a step").already_docked = false;
        first.stay_docked = true;
        let Dispatch::Take(job) = link.offer(&first) else {
            panic!("the work is taken");
        };
        assert_eq!(job.stays, signals);
    }
}

/// A robot that may not drive out of the dock starts nothing there either: work that fails
/// before its payload moves comes out of it.
#[test]
fn work_does_not_start_docked_where_the_robot_may_not_leave() {
    let on = docked("f1");
    let mut link = ready(&on);
    let at = contact(&link, &on);
    link.sense_pose(at);
    let there = from_there(TransferDirection::Receive, &["B"], true, &on);
    link.sense_dock(Some(StaysInDock::PayloadBetween));
    let why = StaysInDock::PayloadBetween.to_string();
    assert_eq!(refused(&mut link, &there), Some(why));
    link.sense_dock(None);
    link.sense_device(true);
    let why = StaysInDock::DeviceMoves.to_string();
    assert_eq!(refused(&mut link, &there), Some(why));
    link.sense_device(false);
    link.sense_left_docked(true);
    assert_eq!(refused(&mut link, &there), None);
}

/// A fork stands under the payload it has just set down: the robot comes out of the dock
/// after its work whatever it is told, and starts none in it.
#[test]
fn a_robot_with_a_fork_does_not_follow_on() {
    let on = docked("f1");
    let mut link = ready(&on);
    link.identity.docking.fork = Some(FORK);
    let at = contact(&link, &on);
    link.sense_pose(at);
    let there = from_there(TransferDirection::Deliver, &["B"], true, &on);
    assert_eq!(refused(&mut link, &there).as_deref(), Some(NO_DOCKED_START));
}

/// Told to stay, the robot does where its port takes the next up in the dock, and at a
/// charger. Elsewhere it comes out.
#[test]
fn a_robot_stays_docked_where_the_next_is_taken_up() {
    let on = docked("f1");
    for direction in BOTH {
        for (asked, follow_on, fork, stays) in [
            (true, true, None, true),
            (false, true, None, false),
            (true, false, None, false),
            (true, true, Some(FORK), false),
        ] {
            let mut link = ready(&on);
            link.identity.docking.fork = fork;
            let request = pb::DispatchRequest {
                stay_docked: asked,
                ..transfer(direction, &["A", "B"], follow_on, &on)
            };
            let Dispatch::Take(job) = link.offer(&request) else {
                panic!("{direction:?}: taken");
            };
            assert_eq!(job.stays, stays, "{direction:?} {asked} {follow_on}");
        }
    }
    let charge = pb::DispatchRequest {
        stay_docked: true,
        ..charge(&task(1), &on.0)
    };
    let Dispatch::Take(job) = ready(&on).offer(&charge) else {
        panic!("the charge is taken");
    };
    assert!(job.stays);
}
