//! A robot's first way: what it is let drive as its work goes out is judged against
//! the bodies and ways of the other robots as any later piece of it is, and is the
//! robot's own for them from then.

use super::tests::{
    core_on_line, crossing, handed_over, hold_release, input, link, nav_mission_to, node,
    release_grew, releasing, sent_to, square_zone, standing, standing_across, tick,
};
use super::{
    CONTRACT_VERSION, DEFAULT_TICK_DT_MS, DRIVE_STALLED_CODE, FleetCore, Interrupt,
    REJOIN_AFTER_AUTO_MS, ReleaseHeld, RobotInput, RouteGraph, TaskBinding, TaskSpec, TickDecision,
    Uuid, WaitKind,
};
use probe_charger::StubCharger;
use probe_fleet_interface::capability;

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

/// A robot off every node gets its turn at a zone a stream of robots never leaves free:
/// each of them comes to the edge as the one before it leaves. It waits no longer than
/// the longest of them, whether work takes it onto the node in the zone or it is brought
/// back onto the network there.
#[test]
fn a_robot_off_every_node_gets_its_turn_at_a_zone_robots_stream_through() {
    // `W` → `E` and `W` → `F` cross the zone, and `D` → `C` ends in it.
    let graph = RouteGraph::from_nodes_and_links(
        vec![
            node("W", 0.0, 0.0),
            node("E", 20.0, 0.0),
            node("F", 20.0, -4.0),
            node("C", 10.0, 4.7),
            node("D", 10.0, 18.0),
        ],
        &[
            link("WE", "W", "E"),
            link("WF", "W", "F"),
            link("DC", "D", "C"),
        ],
    );
    for back_onto_the_network in [false, true] {
        let mut core = core_on_line(&graph, vec![square_zone("Z", 5.0, 15.0)]);
        let off = Uuid::new_v4();
        let mut waiting = handed_over(input(off, 10.0, 5.4, true), CONTRACT_VERSION, &[]);
        waiting.theta = -std::f64::consts::FRAC_PI_2;
        if back_onto_the_network {
            waiting.theta = std::f64::consts::FRAC_PI_2;
        } else {
            core.submit_mission(nav_mission_to("C").0).unwrap();
        }
        let mut came = 0;
        let mut crossing = None;
        let set_off = (0..40 + REJOIN_AFTER_AUTO_MS / DEFAULT_TICK_DT_MS).find(|_| {
            // Out the far side, a robot makes way for the next at the edge.
            let (robot, task, step) = crossing
                .take()
                .filter(|(_, _, step)| *step < 2)
                .unwrap_or_else(|| {
                    let (robot, task) = (Uuid::new_v4(), Uuid::new_v4());
                    let end = if came % 2 == 0 { "E" } else { "F" };
                    came += 1;
                    hold_release(
                        &mut core,
                        robot,
                        task,
                        ["W", end].map(str::to_owned).to_vec(),
                        0,
                    );
                    (robot, task, 0)
                });
            let mut on_its_way = releasing(robot, [0.0, 10.0][step], 1, task);
            on_its_way.available = false;
            let d = tick(&mut core, &[waiting.clone(), on_its_way]);
            // Not let in, it stands at the edge.
            let goes = step == 1 || release_grew(&d, robot);
            crossing = Some((robot, task, step + usize::from(goes)));
            d.dispatches.iter().any(|sent| sent.robot_id == off)
        });
        assert!(
            set_off.is_some(),
            "back {back_onto_the_network}: {came} came"
        );
        assert!(came > 1, "robots stream through");
    }
}

/// Of two robots off every node that wait for one zone, the one that has waited longer
/// is sent into it, whichever the fleet looks at first; the other waits, not let in
/// with it. Neither is told to pause or resume: they have no move yet.
#[test]
fn of_two_robots_off_every_node_the_one_that_waited_longer_is_let_into_the_zone() {
    let graph = RouteGraph::from_nodes_and_links(
        vec![
            node("C", 10.0, 3.0),
            node("D", 10.0, 18.0),
            node("G", 10.0, -18.0),
            node("H", 10.0, -3.0),
        ],
        &[link("DC", "D", "C"), link("GH", "G", "H")],
    );
    let toward = std::f64::consts::FRAC_PI_2;
    for (first, reversed) in [(0, false), (0, true), (1, false), (1, true)] {
        let case = format!("{first} first, reversed {reversed}");
        let mut core = core_on_line(&graph, vec![square_zone("Z", 5.0, 15.0)]);
        let mut waiting = [(6.0, -toward), (-6.0, toward)].map(|(y, theta)| RobotInput {
            theta,
            ..handed_over(input(Uuid::new_v4(), 10.0, y, true), CONTRACT_VERSION, &[])
        });
        let ids = waiting.each_ref().map(|r| r.robot_id);
        let mut inside = input(Uuid::new_v4(), 10.0, 0.0, false);
        if reversed {
            waiting.reverse();
        }
        for robot in [first, 1 - first] {
            core.submit_mission(nav_mission_to(["C", "H"][robot]).0)
                .unwrap();
            let robots = [waiting[0].clone(), waiting[1].clone(), inside.clone()];
            for _ in 0..3 {
                let d = tick(&mut core, &robots);
                assert!(d.dispatches.is_empty(), "{case}: {:?}", d.dispatches);
                assert!(d.interrupts.is_empty(), "{case}: {:?}", d.interrupts);
            }
        }
        inside.position = (40.0, 0.0);
        let d = tick(&mut core, &[waiting[0].clone(), waiting[1].clone(), inside]);
        let sent: Vec<Uuid> = d.dispatches.iter().map(|d| d.robot_id).collect();
        assert_eq!(sent, [ids[first]], "{case}");
        let mut waited = core.traffic_waits[&ids[first]].iter();
        assert!(waited.all(|wait| wait.standing.is_empty()), "{case}");

        // Once it has gone, the other has its turn.
        core.clear_route(ids[first]);
        let left = waiting.into_iter().find(|r| r.robot_id != ids[first]);
        let d = tick(&mut core, &[left.expect("the other")]);
        assert_eq!(d.dispatches.len(), 1, "{case}: {:?}", d.dispatches);
    }
}

/// A robot off every node, let into a zone in its turn, is sent there before one the
/// fleet looks at sooner: a robot going to charge is sent off before any work is given.
#[test]
fn a_robot_going_to_charge_does_not_take_a_zone_from_one_that_waited_longer() {
    let graph = RouteGraph::from_nodes_and_links(
        vec![
            node("C", 10.0, 3.0),
            node("D", 10.0, 18.0),
            node("G", 10.0, -18.0),
            node("H", 10.0, -3.0),
        ],
        &[link("DC", "D", "C"), link("GH", "G", "H")],
    );
    let toward = std::f64::consts::FRAC_PI_2;
    let mut core = core_on_line(&graph, vec![square_zone("Z", 5.0, 15.0)])
        .with_charger(Box::new(StubCharger::new("at H", (10.0, -3.0), 7_000.0)))
        .with_energy_policy(0.3, 0.9);
    let [works, mut charges] = [(6.0, -toward), (-6.0, toward)].map(|(y, theta)| RobotInput {
        theta,
        ..handed_over(
            input(Uuid::new_v4(), 10.0, y, true),
            CONTRACT_VERSION,
            &[capability::CHARGE_CONTACTOR],
        )
    });
    let mut inside = input(Uuid::new_v4(), 10.0, 2.0, false);
    core.submit_mission(nav_mission_to("C").0).unwrap();
    for soc in [1.0, 0.2] {
        charges.battery = soc;
        for _ in 0..3 {
            let d = tick(&mut core, &[works.clone(), charges.clone(), inside.clone()]);
            assert!(d.dispatches.is_empty(), "{:?}", d.dispatches);
        }
    }
    assert!(
        core.first_legs.contains_key(&charges.robot_id),
        "its trip to charge waits"
    );
    inside.position = (40.0, 0.0);
    let d = tick(&mut core, &[works.clone(), charges, inside]);
    let sent: Vec<Uuid> = d.dispatches.iter().map(|d| d.robot_id).collect();
    assert_eq!(sent, [works.robot_id]);
}

/// A robot off every node that could not go if it were let into the zones on its way
/// keeps no other out of them: one that waits for its first node too, and one not to be
/// brought back onto the network yet.
#[test]
fn a_robot_that_cannot_set_off_keeps_none_out_of_the_zones_on_its_way() {
    // `W` → `E` crosses the zone, `D` → `C` ends just past it and `K` is just in it.
    let graph = RouteGraph::from_nodes_and_links(
        vec![
            node("W", 0.0, 0.0),
            node("E", 20.0, 0.0),
            node("C", 10.0, -5.7),
            node("D", 10.0, 18.0),
            node("K", 10.0, 4.6),
        ],
        &[link("WE", "W", "E"), link("DC", "D", "C")],
    );
    let along = -std::f64::consts::FRAC_PI_2;
    for case in ["the node is held", "not due", "the fleet stops"] {
        let mut core = core_on_line(&graph, vec![square_zone("Z", 5.0, 15.0)]);
        let mut off = handed_over(
            input(Uuid::new_v4(), 10.0, 6.0, true),
            CONTRACT_VERSION,
            &[],
        );
        off.theta = along;
        let mut other = input(Uuid::new_v4(), 10.0, -5.7, false);
        if case == "the node is held" {
            core.submit_mission(nav_mission_to("C").0).unwrap();
        } else {
            // Short of `K`, facing against its link.
            off.position = (10.0, 5.4);
            off.theta = -along;
            other.position = (40.0, 0.0);
        }
        let inside = input(Uuid::new_v4(), 10.0, 0.0, false);
        let mut robots = vec![off, other, inside];
        for _ in 0..3 {
            tick(&mut core, &robots);
        }
        if case == "the fleet stops" {
            core.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();
            core.stopping = true;
        }
        for _ in 0..3 {
            assert!(tick(&mut core, &robots).dispatches.is_empty(), "{case}");
        }
        let (robot, task) = (Uuid::new_v4(), Uuid::new_v4());
        let way = ["W", "E"].map(str::to_owned).to_vec();
        hold_release(&mut core, robot, task, way, 0);
        robots[2] = releasing(robot, 0.0, 1, task);
        assert!(release_grew(&tick(&mut core, &robots), robot), "{case}");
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
