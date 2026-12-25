//! A robot's first way: what it is let drive as its work goes out is judged against
//! the bodies and ways of the other robots as any later piece of it is, and is the
//! robot's own for them from then.

use super::tests::{
    crossing, input, nav_mission_to, release_grew, sent_to, standing, standing_across, tick,
};
use super::{
    CONTRACT_VERSION, DEFAULT_TICK_DT_MS, DRIVE_STALLED_CODE, FleetCore, Interrupt, ReleaseHeld,
    RobotInput, TaskBinding, TaskSpec, TickDecision, Uuid, WaitKind,
};
use crate::fleet_core::tests::handed_over;

/// What `robot` was let drive up to with the work `decision` sent it.
fn first_let_on(decision: &TickDecision, robot: Uuid) -> Option<u32> {
    decision
        .dispatches
        .iter()
        .find(|d| d.robot_id == robot)
        .expect("its work goes out")
        .spec
        .released_until
}

/// `robot` idle at `(x, y)`, with the body of `like`.
fn idle_like(like: &RobotInput, robot: Uuid, (x, y): (f64, f64)) -> RobotInput {
    RobotInput {
        footprint: like.footprint,
        ..handed_over(input(robot, x, y, true), CONTRACT_VERSION, &[])
    }
}

/// `robot`, sent work by `decision`, as it takes it up where it stands.
fn taken_up(mut robot: RobotInput, decision: &TickDecision) -> RobotInput {
    let sent = decision
        .dispatches
        .iter()
        .find(|d| d.robot_id == robot.robot_id)
        .expect("its work goes out");
    robot.available = false;
    robot.reported_task = Some(sent.task_uuid);
    robot.reported_executing = Some(sent.task_uuid);
    robot.route_next = Some(1);
    robot.release = sent.spec.released_until.map(ReleaseHeld::dispatched);
    robot
}

/// The crossing with nobody on it: `a` idle at `A0` and `b` idle at `B0`.
fn idle_at_the_crossing() -> (FleetCore, [RobotInput; 2]) {
    let (mut core, [a, b], inputs) = crossing(-6.0, false);
    for robot in [a, b] {
        core.clear_route(robot);
        core.wait_moves.remove(&robot);
    }
    let robots = [
        idle_like(&inputs[0], a, (0.0, 0.0)),
        idle_like(&inputs[1], b, (10.0, -10.0)),
    ];
    (core, robots)
}

/// Ticks past `core`'s drive-stall limit.
fn past_the_stall_limit(core: &mut FleetCore) -> u32 {
    core.drive_stall_timeout_ms = 1_000;
    u32::try_from(1_000 / DEFAULT_TICK_DT_MS).expect("ticks") + 2
}

/// Of two robots sent across each other in one tick, one is let on across the other's
/// way and the other stands at its node, waiting for it: it is named by the stall
/// alarm where that lasts, and let on once the way is clear.
#[test]
fn of_two_sent_across_each_other_in_one_tick_one_is_let_on() {
    let (mut core, robots) = idle_at_the_crossing();
    for target in ["A1", "B1"] {
        core.submit_mission(nav_mission_to(target).0).unwrap();
    }
    let sent = tick(&mut core, &robots);
    let let_on = [&robots[0], &robots[1]].map(|r| first_let_on(&sent, r.robot_id));
    assert!(
        let_on == [Some(1), Some(0)] || let_on == [Some(0), Some(1)],
        "one crosses first: {let_on:?}"
    );
    let held = usize::from(let_on[0] == Some(1));
    let mut under_way = robots.map(|r| taken_up(r, &sent));
    let (goes, waits) = (under_way[1 - held].robot_id, under_way[held].robot_id);
    for _ in 0..past_the_stall_limit(&mut core) {
        let d = tick(&mut core, &under_way);
        assert!(!release_grew(&d, waits), "{:?}", d.interrupts);
    }
    let wait = &core.node_waits[&waits];
    assert_eq!(wait.holders, [goes]);
    assert!(matches!(wait.kind, WaitKind::Shadow(_)), "{wait:?}");
    let alarm = standing(&core, DRIVE_STALLED_CODE, waits).expect("it stands under an alarm");
    assert_eq!(alarm.params["variant"], "traffic_shadow");

    // Past the crossing, the first keeps nobody from it.
    let past = if held == 0 { (10.0, 6.0) } else { (16.0, 0.0) };
    under_way[1 - held].position = past;
    assert!(release_grew(&tick(&mut core, &under_way), waits));
}

/// Work sent to a robot while another was let on across its way lets it drive no
/// link of that way yet.
#[test]
fn work_goes_out_let_on_short_of_the_way_another_was_let_on() {
    let (mut core, [a, b], mut inputs) = crossing(-6.0, false);
    core.clear_route(a);
    core.wait_moves.remove(&a);
    inputs[0] = idle_like(&inputs[0], a, (0.0, 0.0));
    core.submit_mission(nav_mission_to("A1").0).unwrap();
    let sent = tick(&mut core, &inputs);
    assert_eq!(first_let_on(&sent, a), Some(0));
    inputs[0] = taken_up(inputs[0].clone(), &sent);
    tick(&mut core, &inputs);
    assert_eq!(core.node_waits[&a].holders, [b]);
}

/// A robot on a link is not sent on along it across the way another was let on: no
/// release would hold it short of the link's end. It is named by the stall alarm
/// where that lasts, and sent once the way is clear.
#[test]
fn a_robot_on_a_link_is_not_sent_on_across_the_way_another_was_let_on() {
    let (mut core, [a, b], mut inputs) = crossing(-6.0, false);
    core.clear_route(a);
    core.wait_moves.remove(&a);
    inputs[0] = idle_like(&inputs[0], a, (4.0, 0.0));
    core.submit_mission(nav_mission_to("A1").0).unwrap();
    for _ in 0..past_the_stall_limit(&mut core) {
        let d = tick(&mut core, &inputs);
        assert!(d.dispatches.is_empty(), "{:?}", d.dispatches);
    }
    let wait = &core.node_waits[&a];
    assert_eq!(wait.holders, [b]);
    assert!(matches!(wait.kind, WaitKind::Shadow(_)), "{wait:?}");
    assert!(standing(&core, DRIVE_STALLED_CODE, a).is_some());
    inputs[1].position = (10.0, 6.0);
    assert_eq!(first_let_on(&tick(&mut core, &inputs), a), Some(0));
}

/// A robot of another contract, let drive no less than its whole route, is sent only
/// once none of it runs across the way another was let on; and once sent, all of it is
/// its own for the others.
#[test]
fn a_robot_sent_along_its_whole_route_is_not_sent_across_another_nor_another_across_it() {
    let speaks_another = |robot: &mut RobotInput| {
        let announce = robot.handover.announce.as_mut().expect("announced");
        announce.contract_version = CONTRACT_VERSION - 1;
    };
    let (mut core, [a, _], mut inputs) = crossing(-6.0, false);
    core.clear_route(a);
    core.wait_moves.remove(&a);
    inputs[0] = idle_like(&inputs[0], a, (0.0, 0.0));
    speaks_another(&mut inputs[0]);
    let mut spec = TaskSpec::new(Uuid::new_v4(), "navigate");
    spec.target = Some(TaskBinding::node("A1".to_owned()));
    tick(&mut core, &inputs);
    let sent = core.plan_and_attach_route(a, spec.clone(), &inputs);
    assert!(sent.is_none(), "{sent:?}");
    inputs[1].position = (10.0, 6.0);
    tick(&mut core, &inputs);
    assert!(core.plan_and_attach_route(a, spec, &inputs).is_some());

    for says in [Some(1), None] {
        let (mut core, [a, _], mut inputs) = crossing(-10.0, false);
        speaks_another(&mut inputs[1]);
        inputs[1].drive.speed = 0.0;
        inputs[1].route_next = says;
        assert!(!release_grew(&tick(&mut core, &inputs), a), "{says:?}");
    }
}

/// A robot another stopped for is let go across the way that one was let on: that one
/// drives on only once it has gone. It is not let go into the other's body.
#[test]
fn a_robot_another_stopped_for_is_let_out_of_its_way() {
    for (b_y, goes) in [(-2.4, true), (-1.4, false)] {
        let (mut core, [a, b], mut inputs) = standing_across(b_y);
        let mut on_the_link = idle_like(&inputs[0], a, (9.4, 0.0));
        on_the_link.available = false;
        inputs[0] = on_the_link;
        assert!(sent_to(&tick(&mut core, &inputs), b, &Interrupt::Pause));
        inputs[1].paused = true;
        inputs[1].drive.speed = 0.0;
        inputs[0].available = true;
        core.submit_mission(nav_mission_to("A1").0).unwrap();
        let d = tick(&mut core, &inputs);
        assert_eq!(d.dispatches.len(), usize::from(goes), "b at {b_y}: {d:?}");
    }
}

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
