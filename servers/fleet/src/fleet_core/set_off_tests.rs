//! A robot's first way: what it is let drive as its work goes out is judged against
//! the bodies and ways of the other robots as any later piece of it is, and is the
//! robot's own for them from then.

use super::tests::{crossing, release_grew, sent_to, standing_across, tick};
use super::{Interrupt, ReleaseHeld};

/// What a robot was let drive is its own for the others though the fleet cannot place
/// it on it: on its way to its route's first node along the link it stands on or off
/// every link, off the link it says it drives, or no longer localized.
#[test]
fn the_way_a_robot_was_let_on_is_kept_from_others_wherever_it_stands() {
    let grown = |route: &[&str], next: Option<usize>, at: (f64, f64), localized: bool| {
        let (mut core, [a, b], mut inputs) = crossing(-6.0, false);
        let task = core.wait_moves[&b].task;
        core.take_route(b, task, route.iter().map(|n| (*n).to_owned()).collect(), at);
        let until = route.len() - 1;
        core.releases.get_mut(&b).unwrap().until = until;
        inputs[1].route_next = next;
        inputs[1].release = Some(ReleaseHeld::dispatched(u32::try_from(until).unwrap()));
        inputs[1].position = at;
        inputs[1].last_place = Some(at);
        inputs[1].localized = localized;
        release_grew(&tick(&mut core, &inputs), a)
    };
    let (along, on): (&[&str], _) = (&["B0", "B1"], (10.0, -6.0));
    assert!(!grown(along, Some(1), on, true), "on its link");
    assert!(!grown(&["B1"], Some(0), on, true), "on the way to B1");
    assert!(!grown(&["B1"], None, on, true), "yet to say so");
    assert!(!grown(along, Some(0), (10.0, -13.0), true), "off the net");
    assert!(
        !grown(along, Some(1), (11.0, -6.0), true),
        "beside its link"
    );
    assert!(
        !grown(along, Some(1), (10.0, -13.0), false),
        "not localized"
    );
    assert!(grown(along, Some(2), (10.0, 9.9), true), "past it");
}

/// The way kept for a robot that may not have heard its work end is kept from its
/// start, the link it stands on to its route's first node.
#[test]
fn the_way_kept_for_a_robot_not_heard_to_stop_runs_from_where_it_stands() {
    let (mut core, [a, b], mut inputs) = crossing(-6.0, false);
    let task = core.wait_moves.remove(&b).expect("a move").task;
    core.take_route(b, task, vec!["B1".to_owned()], (10.0, -6.0));
    core.releases.get_mut(&b).unwrap().until = 0;
    core.reported_on.insert(b, task);
    core.clear_route(b);
    inputs[1].route_next = Some(0);
    inputs[1].drive.speed = 0.0;
    assert!(!release_grew(&tick(&mut core, &inputs), a));
}

/// A robot is stopped for a body on its way wherever on it the fleet reads it: on its
/// way to its route's first node, and off the link it says it drives. It waits for
/// that robot by name.
#[test]
fn a_robot_is_stopped_for_a_body_on_its_way_wherever_it_stands() {
    for (route, next, x) in [(&["B1"][..], 0, 10.0), (&["B0", "B1"][..], 1, 11.0)] {
        let (mut core, [a, b], mut inputs) = standing_across(-1.5);
        let task = core.wait_moves[&b].task;
        let nodes = route.iter().map(|n| (*n).to_owned()).collect();
        core.take_route(b, task, nodes, (x, -1.5));
        core.releases.get_mut(&b).unwrap().until = route.len() - 1;
        inputs[1].route_next = Some(next);
        inputs[1].position = (x, -1.5);
        let d = tick(&mut core, &inputs);
        assert!(sent_to(&d, b, &Interrupt::Pause), "{route:?}: {d:?}");
        assert_eq!(core.node_waits[&b].holders, [a], "{route:?}");
    }
}
