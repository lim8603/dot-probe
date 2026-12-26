use super::super::Overrides;
use super::super::tests::{
    core_with_world, crossing, crossing_with, input, link, nav_mission_to, node, parts_of,
    release_grew, sent_to, standing_across, tick,
};
use super::super::traffic::tests::mid_link;
use super::*;
use crate::node_pairs::Footprint;
use probe_fleet_interface::{ReleaseHeld, TaskBinding, TaskSpec};

/// A robot the shadow pauses is recorded waiting on the link it drives next
/// only by its word for its route's own task: a robot still reporting another
/// task gives an index into that task's route, and would name a link it is
/// not on.
#[test]
fn a_shadow_wait_reads_the_next_link_only_for_the_routes_own_task() {
    let mut core = core_with_world();
    let (robot, other, task) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    let route = ["A", "B", "C"].map(str::to_owned).to_vec();
    core.take_route(robot, task, route, (0.0, 0.0));
    let mut paused = input(robot, 0.0, 0.0, false);
    paused.reported_executing = Some(Uuid::new_v4());
    paused.route_next = Some(2);
    let hit = BTreeMap::from([(robot, vec![other])]);
    core.hold_shadowed(hit.clone(), std::slice::from_ref(&paused));
    assert!(
        !core.node_waits.contains_key(&robot),
        "{:?}",
        core.node_waits.get(&robot)
    );

    paused.reported_executing = Some(task);
    core.hold_shadowed(hit, std::slice::from_ref(&paused));
    assert!(
        matches!(&core.node_waits[&robot].kind, WaitKind::Shadow((a, b)) if a == "B" && b == "C"),
        "{:?}",
        core.node_waits.get(&robot)
    );
}

/// Switching something of the site off or on leaves the link stretch table in: with none,
/// nothing keeps robots from being let across each other while another is worked out.
#[test]
fn the_link_stretch_table_outlasts_a_change_of_what_is_switched_on() {
    let (mut core, _, inputs) = crossing(-6.0, false);
    tick(&mut core, &inputs);
    let elsewhere = Uuid::new_v4().to_string();
    core.set_overrides(Overrides::from_wire([("robot", elsewhere.as_str(), false)]));
    let world = core.world.as_ref().expect("a world");
    assert!(world.shadow.ready());
    assert!(!world.shadow.spans().is_empty());
}

/// With no link stretch table in, a robot the shadow paused stays paused and named: nothing
/// says that its way is clear.
#[test]
fn a_robot_stays_paused_while_no_link_stretch_table_is_in() {
    let (mut core, [a, b], mut inputs) = standing_across(-1.5);
    assert!(sent_to(&tick(&mut core, &inputs), b, &Interrupt::Pause));
    inputs[1].paused = true;
    inputs[1].drive.speed = 0.0;
    let (table, _worked_out) = crate::drive_shadow::ShadowTable::in_the_works();
    core.world.as_mut().expect("a world").shadow = table;
    let d = tick(&mut core, &inputs);
    assert!(!core.world.as_ref().expect("a world").shadow.ready());
    assert!(!sent_to(&d, b, &Interrupt::Resume), "{d:?}");
    assert_eq!(core.node_waits[&b].holders, [a]);
}

/// A robot that stands at a node beside a straight link is in nobody's way who has passed it:
/// one sent off from there goes, and one short of it waits for it.
#[test]
fn a_robot_past_one_that_stands_beside_its_link_goes_on() {
    let beside = vec![node("C", 3.0, 0.9), node("C+", 3.0, 9.0)];
    for (x, goes) in [(1.0, false), (6.0, true)] {
        let (mut core, [a, _], mut inputs) =
            crossing_with(-6.0, true, beside.clone(), vec![link("CC", "C", "C+")]);
        core.clear_route(a);
        core.wait_moves.remove(&a);
        inputs[0].position = (x, 0.0);
        inputs[0].available = true;
        inputs[0].reported_executing = None;
        inputs[0].release = None;
        inputs[1].position = (3.0, 0.9);
        inputs[1].available = false;
        core.submit_mission(nav_mission_to("A1").0).unwrap();
        let sent = tick(&mut core, &inputs).dispatches;
        assert_eq!(sent.len(), usize::from(goes), "from {x} m: {sent:?}");
    }
}

/// As the fleet starts, a robot is let no further before the link stretch table is in, as
/// nothing tells what it would meet; with the table in, one with a free way goes on and one
/// whose way another drives waits for that one.
#[test]
fn no_robot_is_let_on_before_the_link_stretch_table_is_in() {
    for free in [false, true] {
        let (mut core, [a, b], mut inputs) = crossing(-6.0, false);
        if free {
            core.clear_route(b);
            core.wait_moves.remove(&b);
            inputs.truncate(1);
        }
        let (table, worked_out) = crate::drive_shadow::ShadowTable::in_the_works();
        core.world.as_mut().expect("a world").shadow = table;
        for _ in 0..3 {
            assert!(!release_grew(&tick(&mut core, &inputs), a), "free: {free}");
        }
        drop(worked_out);
        assert_eq!(release_grew(&tick(&mut core, &inputs), a), free);
    }
}

/// What `footprint` is 3 m long, as a model that joins later may be.
fn long(footprint: Option<Footprint>) -> Option<Footprint> {
    footprint.map(|footprint| Footprint {
        length_m: 3.0,
        ..footprint
    })
}

/// A robot of an outline the table is not for keeps the others where they are as long as it
/// is on the floor, those of an outline it is for among them. Gone from there, or with the
/// table for it in, they go on.
#[test]
fn no_robot_is_let_on_while_one_the_table_is_not_for_is_on_the_floor() {
    for size in [true, false] {
        for taken_off in [true, false] {
            let case = format!("its size known: {size}, taken off: {taken_off}");
            let (mut core, [a, b], mut inputs) = crossing(-1.8, true);
            inputs[1].footprint = long(inputs[1].footprint);
            let joined = inputs.pop().expect("the other");
            if !size {
                inputs[0].footprint = None;
            }
            core.refresh_node_pairs(&inputs);
            let worked_out = core.link_stretches_worked_out_again();
            inputs.push(joined);
            for _ in 0..3 {
                assert!(!release_grew(&tick(&mut core, &inputs), a), "{case}");
            }
            if taken_off {
                inputs.pop();
                assert!(release_grew(&tick(&mut core, &inputs), a), "{case}");
            } else {
                drop(worked_out);
                assert!(!release_grew(&tick(&mut core, &inputs), a), "{case}");
                assert_eq!(core.node_waits[&a].holders, [b], "{case}");
            }
        }
    }
}

/// A robot paused for another stays paused while one the table is not for is on the floor:
/// that one may stand on its way as the other leaves it.
#[test]
fn a_robot_stays_paused_while_one_the_table_is_not_for_is_on_the_floor() {
    let (mut core, [_, b], mut inputs) = standing_across(-1.8);
    inputs[0].position = (10.0, 0.0);
    assert!(sent_to(&tick(&mut core, &inputs), b, &Interrupt::Pause));
    inputs[1].paused = true;
    inputs[1].drive.speed = 0.0;
    let worked_out = core.link_stretches_worked_out_again();
    inputs[0].position = (16.0, 0.0);
    inputs.push(RobotInput {
        footprint: long(inputs[0].footprint),
        ..input(Uuid::new_v4(), 8.2, 0.0, false)
    });
    for _ in 0..3 {
        let d = tick(&mut core, &inputs);
        assert!(!sent_to(&d, b, &Interrupt::Resume), "{:?}", d.interrupts);
    }
    drop(worked_out);
    let d = tick(&mut core, &inputs);
    assert!(!sent_to(&d, b, &Interrupt::Resume), "{:?}", d.interrupts);
    inputs.pop();
    let d = tick(&mut core, &inputs);
    assert!(sent_to(&d, b, &Interrupt::Resume), "{:?}", d.interrupts);
}

/// A table that comes in after traffic has read where the robots are is not judged by before
/// they are read by it: a robot sent off in between would pass others as if none were there.
#[test]
fn a_robot_sent_as_the_link_stretch_table_comes_in_is_let_on_by_no_table() {
    let (mut core, [a, _], mut inputs) = crossing(-1.0, true);
    core.clear_route(a);
    core.wait_moves.remove(&a);
    inputs[0] = RobotInput {
        footprint: inputs[0].footprint,
        handover: inputs[0].handover.clone(),
        ..input(a, 0.0, 0.0, true)
    };
    let (table, worked_out) = crate::drive_shadow::ShadowTable::in_the_works();
    core.world.as_mut().expect("a world").shadow = table;
    core.gate_traffic(&inputs);
    drop(worked_out);
    let spec = TaskSpec::new(Uuid::new_v4(), "navigate").with_target(TaskBinding::node("A1"));
    let (sent, unsent) = core.try_plan_route(a, spec, &inputs);
    assert!(unsent.is_none());
    assert_eq!(sent.released_until, Some(0));
}

/// Nor is it sent off then along the rest of a link, which it would drive whole. From a
/// node it is sent, and stands there with a move the stall alarm watches.
#[test]
fn a_robot_is_sent_no_further_than_it_stands_before_the_link_stretch_table_is_in() {
    for joins in [None, Some(false), Some(true)] {
        let (mut core, mut robots) = mid_link(joins == Some(true), (30.0, 4.0), Vec::new());
        if joins.is_none() {
            robots[0].position = (0.0, 0.0);
        }
        let (table, worked_out) = crate::drive_shadow::ShadowTable::in_the_works();
        core.world.as_mut().expect("a world").shadow = table;
        core.submit_mission(nav_mission_to("C").0).unwrap();
        for _ in 0..3 {
            for sent in tick(&mut core, &robots).dispatches {
                assert_eq!((joins, sent.spec.released_until), (None, Some(0)));
            }
        }
        assert_eq!(core.routes.len(), usize::from(joins.is_none()));
        drop(worked_out);
        let d = tick(&mut core, &robots);
        let goes = release_grew(&d, robots[0].robot_id) || !d.dispatches.is_empty();
        assert!(goes, "joins {joins:?}: {d:?}");
    }
}

/// A world that nothing runs in the way of goes in only once its own link stretch table is
/// in: robots would be let across each other on it before.
#[test]
fn a_reserved_world_goes_in_with_its_link_stretch_table() {
    let (mut core, [a, _], inputs) = crossing(-6.0, true);
    core.clear_route(a);
    core.wait_moves.remove(&a);
    let idle = [input(a, 0.0, 0.0, true), inputs[1].clone()];
    let graph = core.world.as_ref().expect("a world").graph.clone();
    core.reserve_world(parts_of(graph, Vec::new()));
    let (table, worked_out) = crate::drive_shadow::ShadowTable::in_the_works();
    core.reserved_world.as_mut().expect("reserved").world.shadow = table;
    for _ in 0..3 {
        tick(&mut core, &idle);
        assert!(core.world_reserved());
    }
    drop(worked_out);
    tick(&mut core, &idle);
    assert!(!core.world_reserved());
    let world = core.world.as_ref().expect("a world");
    assert!(!world.shadow.spans().is_empty());
}

/// A robot keeps its body and its way from the others on a link switched off under it, on
/// one whose end was, and at a node that was: it is there all the same.
#[test]
fn a_robot_on_what_was_switched_off_is_in_the_way_as_before() {
    let grows = |core: &mut FleetCore, inputs: &[RobotInput], a, off: Option<(&str, &str)>| {
        if let Some((kind, id)) = off {
            core.set_overrides(Overrides::from_wire([(kind, id, false)]));
        }
        release_grew(&tick(core, inputs), a)
    };
    for off in [None, Some(("link", "B")), Some(("node", "B1"))] {
        let (mut core, [a, _], inputs) = crossing(-6.0, false);
        assert!(
            !grows(&mut core, &inputs, a, off),
            "one drives on it: {off:?}"
        );
        let (mut core, [a, _], inputs) = crossing(-1.0, true);
        assert!(
            !grows(&mut core, &inputs, a, off),
            "one stands on it: {off:?}"
        );
        // It may drive to either end of the link yet.
        let holds = core.holds_of_others(a, &inputs);
        for end in ["B0", "B1"] {
            assert_eq!(holds.holders_of(end, a), [inputs[1].robot_id], "{off:?}");
        }
        let (mut core, [a, b], mut inputs) = crossing(-6.0, false);
        inputs[1].silent = true;
        core.unheard.insert(b);
        core.clear_route(b);
        core.wait_moves.remove(&b);
        assert!(
            !grows(&mut core, &inputs, a, off),
            "one not heard may drive on it: {off:?}"
        );
    }
    let beside = [node("C", 5.0, 0.9), node("C+", 5.0, 9.0)];
    for off in [None, Some(("node", "C"))] {
        let (mut core, [a, _], mut inputs) =
            crossing_with(-6.0, true, beside.to_vec(), vec![link("CC", "C", "C+")]);
        inputs[1].position = (5.0, 0.9);
        assert!(
            !grows(&mut core, &inputs, a, off),
            "one stands at it: {off:?}"
        );
        // It is at that node, not on the links there.
        let holds = core.holds_of_others(a, &inputs);
        assert_eq!(holds.holders_of("C", a), [inputs[1].robot_id], "{off:?}");
        assert!(holds.holders_of("C+", a).is_empty(), "{off:?}");
        inputs[1].position = (5.0, 9.0);
        assert!(grows(&mut core, &inputs, a, off), "nobody there: {off:?}");
    }
}

/// A robot that says it is at a node beside another's way, and is not believed, stops that
/// one and keeps others from setting off past it, whether the node is switched on or not.
#[test]
fn a_robot_in_doubt_at_a_node_switched_off_is_in_the_way_as_before() {
    let beside = [node("C", 5.0, 0.9), node("C+", 5.0, 9.0)];
    for off in [false, true] {
        for (says, in_the_way) in [((5.0, 0.9), true), ((5.0, 9.0), false)] {
            let case = format!("switched off: {off}, says {says:?}");
            let scene = || {
                let links = vec![link("CC", "C", "C+")];
                let (mut core, [a, _], mut inputs) =
                    crossing_with(-6.0, true, beside.to_vec(), links);
                inputs[1].placing.unsure = Some(says);
                inputs[0].position = (3.6, 0.0);
                if off {
                    core.set_overrides(Overrides::from_wire([("node", "C", false)]));
                }
                (core, a, inputs)
            };
            let (mut core, a, mut inputs) = scene();
            core.releases.get_mut(&a).expect("let on").until = 1;
            inputs[0].release = Some(ReleaseHeld::dispatched(1));
            inputs[0].drive.speed = 1.0;
            let d = tick(&mut core, &inputs);
            assert_eq!(sent_to(&d, a, &Interrupt::Pause), in_the_way, "{case}");

            let (mut core, a, mut inputs) = scene();
            core.clear_route(a);
            core.wait_moves.remove(&a);
            inputs[0] = RobotInput {
                footprint: inputs[0].footprint,
                handover: inputs[0].handover.clone(),
                ..input(a, 3.6, 0.0, true)
            };
            tick(&mut core, &inputs);
            let held = core.first_leg_held(&inputs[0], &["A1".to_owned()], 0, &inputs);
            assert_eq!(held.is_some(), in_the_way, "sets off: {case}");
        }
    }
}

/// The way a robot was let drive is where the fleet knows it to be, whatever of it was
/// switched off since: heard there again, it is believed as before.
#[test]
fn a_robot_is_known_by_its_way_with_a_link_of_it_switched_off() {
    let (mut core, [_, b], inputs) = crossing(-6.0, false);
    tick(&mut core, &inputs);
    let before = core.known_of(b);
    assert!(!before.way.is_empty() && !before.way_untold);
    for off in [("link", "B"), ("node", "B1")] {
        core.set_overrides(Overrides::from_wire([(off.0, off.1, false)]));
        let known = core.known_of(b);
        assert_eq!(known.way, before.way, "{off:?}");
        assert!(!known.way_untold, "{off:?}");
    }
}

/// Work taken away from a robot the shadow paused does not set it off into the body it was
/// paused for: it is resumed once it says it is off the work, or that body has gone. One
/// paused partway through a turn on a node is let finish it, or it would never answer.
#[test]
fn a_robot_whose_work_is_taken_away_stays_paused_for_the_body_ahead() {
    let called_off = |b_y: f64, a_y: f64, theta: f64| {
        let (mut core, [_, b], mut inputs) = standing_across(b_y);
        inputs[0].position = (10.0, a_y);
        inputs[1].theta = theta;
        let told = tick(&mut core, &inputs);
        assert!(sent_to(&told, b, &Interrupt::Pause));
        inputs[1].paused = true;
        inputs[1].drive.speed = 0.0;
        let ended = core.wait_moves.remove(&b).expect("its move").task;
        core.note_ended_tasks([ended]);
        core.clear_route(b);
        (core, b, inputs)
    };
    let along = std::f64::consts::FRAC_PI_2;
    for leaves in ["the work", "the body"] {
        let (mut core, b, mut inputs) = called_off(-1.5, 0.0, along);
        for _ in 0..10 {
            let d = tick(&mut core, &inputs);
            assert!(!sent_to(&d, b, &Interrupt::Resume), "{:?}", d.interrupts);
        }
        if leaves == "the work" {
            inputs[1].reported_task = None;
            inputs[1].reported_executing = None;
        } else {
            inputs[0].position = (16.0, 0.0);
        }
        let d = tick(&mut core, &inputs);
        assert!(sent_to(&d, b, &Interrupt::Resume), "{leaves}: {d:?}");
    }
    for (theta, resumed) in [(along, false), (0.0, true)] {
        let (mut core, b, inputs) = called_off(-10.0, -8.9, theta);
        let d = tick(&mut core, &inputs);
        assert_eq!(
            sent_to(&d, b, &Interrupt::Resume),
            resumed,
            "{theta}: {d:?}"
        );

        // A cancel out on a route still held is answered the same way.
        let (mut core, [_, b], mut inputs) = standing_across(-10.0);
        inputs[0].position = (10.0, -8.9);
        inputs[1].theta = theta;
        assert!(sent_to(&tick(&mut core, &inputs), b, &Interrupt::Pause));
        inputs[1].paused = true;
        inputs[1].drive.speed = 0.0;
        let task = core.wait_moves[&b].task;
        core.reroute_cancels.insert(task, BTreeSet::new());
        let d = tick(&mut core, &inputs);
        assert_eq!(
            sent_to(&d, b, &Interrupt::Resume),
            resumed,
            "{theta}: {d:?}"
        );
    }
}
