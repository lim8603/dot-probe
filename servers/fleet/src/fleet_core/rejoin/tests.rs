use super::super::tests::{
    alarm_on, facing_back, handed_over, input, link, nav_mission_to, node, rejoin_core, rejoins_to,
    square_zone, through_the_ledger, tick,
};
use super::super::{
    BTreeMap, CONTRACT_VERSION, FleetCore, HeldRoute, HeldRouteReport, Interrupt, Overrides,
    REJOIN_AFTER_AUTO_MS, RobotInput, RobotRunState, RouteGraph, STRANDED_ON_LINK_CODE,
    TickDecision, Uuid,
};
use crate::node_pairs::Footprint;
use crate::place_check::PlaceDoubt;
use crate::task::RouteSent;
use probe_fleet_interface::{Kinematics, ReleaseHeld, RobotFaultState};
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::{Polygon, Zone};

/// A robot turned back to automatic is moved only once it has been on
/// automatic [`REJOIN_AFTER_AUTO_MS`], counted afresh each time.
#[test]
fn a_rejoin_waits_for_the_key_to_have_been_on_automatic() {
    let mut core = rejoin_core(None);
    let robot = Uuid::new_v4();
    let mut at = facing_back(robot, (9.4, 0.0), CONTRACT_VERSION);
    // Each tick moves the clock on by one interval before it judges.
    let step = core.clock.tick_interval_ms();
    tick(&mut core, std::slice::from_ref(&at));
    core.clock.advance(REJOIN_AFTER_AUTO_MS - 2 * step).unwrap();
    at.automatic = false;
    tick(&mut core, std::slice::from_ref(&at));
    at.automatic = true;
    let back = tick(&mut core, std::slice::from_ref(&at));
    assert!(
        back.dispatches.is_empty(),
        "just back on automatic: {back:?}"
    );
    core.clock.advance(REJOIN_AFTER_AUTO_MS - 2 * step).unwrap();
    let short = tick(&mut core, std::slice::from_ref(&at));
    assert!(short.dispatches.is_empty(), "{short:?}");
    assert_eq!(
        tick(&mut core, std::slice::from_ref(&at)).dispatches.len(),
        1
    );
}

/// Two robots stranded by one node are not both sent onto it in one tick:
/// the one sent first holds it, and the other waits.
#[test]
fn two_rejoins_onto_one_node_are_not_sent_in_one_tick() {
    let mut core = rejoin_core(None);
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    let robots = [
        facing_back(a, (9.4, 0.3), CONTRACT_VERSION),
        facing_back(b, (9.4, -0.3), CONTRACT_VERSION),
    ];
    tick(&mut core, &robots);
    core.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();
    let sent = tick(&mut core, &robots);
    assert_eq!(rejoins_to(&sent, a) + rejoins_to(&sent, b), 1, "{sent:?}");
}

/// Work dispatched in the tick a rejoin falls due, onto the rejoin's node,
/// and the rejoin are not both let reach the node: not in that tick, nor
/// in those after while the rejoin is under way, traffic holding the node
/// for it as its route's one node.
#[test]
fn work_onto_a_rejoin_node_and_the_rejoin_are_not_both_let_reach_it() {
    let mut core = rejoin_core(None);
    let (robot, other) = (Uuid::new_v4(), Uuid::new_v4());
    let robots = [
        facing_back(robot, (9.4, 0.0), CONTRACT_VERSION),
        handed_over(input(other, 0.0, 0.0, true), CONTRACT_VERSION, &[]),
    ];
    tick(&mut core, &robots);
    core.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();
    let (mission, _) = nav_mission_to("B");
    core.submit_mission(mission).expect("a mission");
    let sent = tick(&mut core, &robots);
    let reaching_b = sent
        .dispatches
        .iter()
        .filter(|d| {
            let until = d
                .spec
                .released_until
                .map_or(d.spec.route.len(), |u| u as usize + 1);
            d.spec.route.iter().take(until).any(|n| n == "B")
        })
        .count();
    assert!(reaching_b <= 1, "{sent:?}");
    let rejoin = sent
        .dispatches
        .iter()
        .find(|d| d.spec.rejoin)
        .expect("the rejoin is sent");
    for dispatch in &sent.dispatches {
        core.confirm_dispatch(dispatch.task_uuid, dispatch.robot_id);
    }
    let mut robots = robots;
    robots[0].reported_executing = Some(rejoin.task_uuid);
    for _ in 0..3 {
        let later = tick(&mut core, &robots);
        assert!(
            !later.interrupts.iter().any(|i| i.robot_id == other
                && matches!(i.interrupt, Interrupt::Release { released_until, .. } if released_until >= 1)),
            "the work is let onto B while the rejoin drives there: {later:?}"
        );
    }
}

/// A robot that took its rejoin and is turned to manual before it gets
/// there still holds the move: the fleet forgets it and tells the robot to
/// stop it, so it does not drive it on once back on automatic, onto a node
/// the fleet no longer holds for it.
#[test]
fn a_taken_rejoin_dropped_on_manual_is_stopped() {
    let mut core = rejoin_core(None);
    let robot = Uuid::new_v4();
    let mut at = facing_back(robot, (9.4, 0.0), CONTRACT_VERSION);
    tick(&mut core, std::slice::from_ref(&at));
    core.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();
    let sent = tick(&mut core, std::slice::from_ref(&at));
    let task = sent.dispatches[0].task_uuid;
    core.confirm_dispatch(task, robot);
    at.reported_task = Some(task);
    at.reported_executing = Some(task);
    at.run_state = RobotRunState::Navigating;
    at.available = false;
    at.automatic = false;
    let stopped = (0..2).any(|_| {
        tick(&mut core, std::slice::from_ref(&at))
            .interrupts
            .iter()
            .any(|i| i.robot_id == robot && i.interrupt == Interrupt::CancelTask { task_id: task })
    });
    assert!(core.rejoin_moves.is_empty());
    assert!(stopped, "the robot is told to stop the move it holds");
}

/// A robot unheard for a while is not counted on automatic meanwhile: its
/// key may have been turned to manual and back. Heard again on automatic,
/// it waits [`REJOIN_AFTER_AUTO_MS`] afresh before it is brought back.
#[test]
fn a_rejoin_waits_afresh_after_the_robot_was_unheard() {
    let mut core = rejoin_core(None);
    let robot = Uuid::new_v4();
    let on_a = facing_back(robot, (0.0, 0.0), CONTRACT_VERSION);
    tick(&mut core, std::slice::from_ref(&on_a));
    core.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();
    let unheard = RobotInput {
        silent: true,
        available: false,
        ..on_a
    };
    tick(&mut core, &[unheard]);
    let back = facing_back(robot, (9.4, 0.0), CONTRACT_VERSION);
    let first = tick(&mut core, std::slice::from_ref(&back));
    assert_eq!(rejoins_to(&first, robot), 0, "{first:?}");
    core.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();
    let settled = tick(&mut core, std::slice::from_ref(&back));
    assert_eq!(rejoins_to(&settled, robot), 1, "{settled:?}");
}

/// A rejoin under way, read back by a restarted fleet from a row that kept
/// its node and none of what its route was sent with: the name the fleet
/// works out is not the one the robot gives, so the robot is asked for its
/// route. Returns the restarted core, the rejoining robot's frame off every
/// node and link, and its task.
fn rejoin_restored_from_an_older_row(robot: Uuid) -> (FleetCore, RobotInput, Uuid) {
    let mut before = rejoin_core(None);
    let at = facing_back(robot, (10.9, 0.0), CONTRACT_VERSION);
    tick(&mut before, std::slice::from_ref(&at));
    before.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();
    let sent = tick(&mut before, std::slice::from_ref(&at));
    let rejoin = sent
        .dispatches
        .iter()
        .find(|d| d.spec.rejoin)
        .expect("the rejoin is sent");
    assert_eq!(rejoin.spec.route, ["B"]);
    let task = rejoin.task_uuid;
    before.confirm_dispatch(task, robot);
    let way = RouteSent::of(&rejoin.spec);
    let mut driving = at;
    driving.available = false;
    driving.run_state = RobotRunState::Navigating;
    driving.reported_task = Some(task);
    driving.reported_executing = Some(task);
    driving.route_next = Some(0);
    driving.release = Some(ReleaseHeld::dispatched(0));
    driving.drive.speed = 0.5;
    driving.held_route = Some(HeldRouteReport {
        route: Some(HeldRoute {
            attempt: rejoin.spec.attempt,
            hash: way.hash(&rejoin.spec.route),
            layout: way.layout.clone(),
            starts_on_link: way.starts_on_link,
            rejoin: way.rejoin,
        }),
    });
    tick(&mut before, std::slice::from_ref(&driving));

    let mut snapshot = through_the_ledger(&before, std::slice::from_ref(&driving));
    let mut kept_the_route = false;
    for row in &mut snapshot.fleet_state {
        if let Some(body) = row.body.as_object_mut() {
            kept_the_route |= body.contains_key("route");
            for name in ["route_sent", "sent", "attempt"] {
                body.remove(name);
            }
        }
    }
    assert!(kept_the_route, "the row keeps the rejoin's node");
    let mut core = rejoin_core(None);
    core.restore(snapshot);
    (core, driving, task)
}

/// The node a rejoin drives onto stays the rejoining robot's while the fleet
/// asks the robot for its route: off every node and link, with a release
/// that reaches no further than the route's one node, nothing else of what
/// it reports says where it drives, and work is not let onto the node.
#[test]
fn a_rejoin_asked_for_its_route_holds_its_node_meanwhile() {
    let (rejoining, other) = (Uuid::new_v4(), Uuid::new_v4());
    let (mut core, driving, _) = rejoin_restored_from_an_older_row(rejoining);
    let robots = [
        driving,
        handed_over(input(other, 0.0, 0.0, true), CONTRACT_VERSION, &[]),
    ];
    let (mission, _) = nav_mission_to("B");
    core.submit_mission(mission).expect("a mission");

    for round in 0..3 {
        let d = tick(&mut core, &robots);
        assert!(core.route_of(rejoining).is_none(), "round {round}: asked");
        assert!(
            d.interrupts
                .iter()
                .any(|i| i.robot_id == rejoining && i.interrupt == Interrupt::SayRoute)
                || round > 0,
            "asked for its route: {d:?}"
        );
        let holds = core.holds_of_others(other, &robots);
        assert!(
            holds.holders_of("B", other).contains(&rejoining),
            "round {round}: the rejoin's node is held for it"
        );
        let onto_b = d.dispatches.iter().any(|sent| {
            sent.robot_id == other
                && sent
                    .spec
                    .released_until
                    .is_none_or(|until| until as usize >= 1)
        }) || d.interrupts.iter().any(|i| {
            i.robot_id == other
                && matches!(i.interrupt, Interrupt::Release { released_until, .. } if released_until >= 1)
        });
        assert!(!onto_b, "round {round}: work is let onto B: {d:?}");
        for sent in &d.dispatches {
            core.confirm_dispatch(sent.task_uuid, sent.robot_id);
        }
    }
}

/// A one-way line `D`-`C` and one `A`-`B`, with zone `Z` over `B` and `C`: a
/// robot 0.6 m short of `B`, outside the zone, to be brought back onto it, and
/// another standing at `other_at` on the line.
fn rejoin_into_a_zone(other_at: f64) -> (FleetCore, [RobotInput; 2]) {
    rejoin_into(square_zone("Z", 9.7, 18.0), other_at)
}

/// [`rejoin_into_a_zone`] with `zone` over the two nodes.
fn rejoin_into(zone: Zone, other_at: f64) -> (FleetCore, [RobotInput; 2]) {
    let nodes = vec![
        node("A", 0.0, 0.0),
        node("B", 10.0, 0.0),
        node("C", 16.0, 0.0),
        node("D", 26.0, 0.0),
    ];
    let links = [link("AB", "A", "B"), link("DC", "D", "C")];
    let graph = RouteGraph::from_nodes_and_links(nodes, &links);
    let core = FleetCore::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(graph.clone())),
        Box::new(BasicTrafficManager::new()),
    )
    .with_world(graph, vec![zone]);
    let robots = [
        facing_back(Uuid::new_v4(), (9.4, 0.0), CONTRACT_VERSION),
        handed_over(
            input(Uuid::new_v4(), other_at, 0.0, true),
            CONTRACT_VERSION,
            &[],
        ),
    ];
    (core, robots)
}

/// A robot is not brought back onto a node in a zone another robot stands in.
#[test]
fn a_rejoin_is_not_sent_into_a_zone_another_robot_stands_in() {
    let (mut core, robots) = rejoin_into_a_zone(16.0);
    tick(&mut core, &robots);
    core.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();
    let sent = tick(&mut core, &robots);
    assert_eq!(rejoins_to(&sent, robots[0].robot_id), 0, "{sent:?}");
}

/// A zone a rejoin under way drives into takes no other robot.
#[test]
fn no_robot_is_let_into_the_zone_a_rejoin_drives_into() {
    let (mut core, mut robots) = rejoin_into_a_zone(26.0);
    tick(&mut core, &robots);
    core.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();
    let sent = tick(&mut core, &robots);
    let task = sent
        .dispatches
        .iter()
        .find(|d| d.spec.rejoin)
        .expect("the rejoin is sent")
        .task_uuid;
    core.confirm_dispatch(task, robots[0].robot_id);
    robots[0].available = false;
    robots[0].run_state = RobotRunState::Navigating;
    robots[0].reported_task = Some(task);
    robots[0].reported_executing = Some(task);
    robots[0].route_next = Some(0);
    robots[0].release = Some(ReleaseHeld::dispatched(0));
    robots[0].drive.speed = 0.2;
    let (mission, _) = nav_mission_to("C");
    core.submit_mission(mission).expect("a mission");
    let other = robots[1].robot_id;
    for round in 0..4 {
        let d = tick(&mut core, &robots);
        for sent in &d.dispatches {
            core.confirm_dispatch(sent.task_uuid, sent.robot_id);
            if sent.robot_id == other {
                robots[1].available = false;
                robots[1].run_state = RobotRunState::Navigating;
                robots[1].reported_task = Some(sent.task_uuid);
                robots[1].reported_executing = Some(sent.task_uuid);
                robots[1].route_next = Some(1);
                robots[1].release = Some(ReleaseHeld::dispatched(
                    sent.spec.released_until.unwrap_or_default(),
                ));
            }
        }
        assert!(
            core.releases.get(&other).is_none_or(|r| r.until == 0),
            "round {round}: let into the zone the rejoin drives into: {d:?}"
        );
    }
}

/// A rejoin whose answer does not come keeps the zone it was sent into: the
/// robot may be driving there.
#[test]
fn a_rejoin_with_no_answer_keeps_the_zone_it_was_sent_into() {
    let (mut core, robots) = rejoin_into_a_zone(26.0);
    tick(&mut core, &robots);
    core.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();
    let sent = tick(&mut core, &robots);
    let rejoin = sent
        .dispatches
        .iter()
        .find(|d| d.spec.rejoin)
        .expect("the rejoin is sent");
    core.dispatch_unanswered(rejoin.task_uuid, robots[0].robot_id);
    assert!(!core.may_send_own_move(robots[0].robot_id, rejoin.task_uuid, &robots));
    let zones = ["Z".to_owned()];
    let kept = core.zones_kept_from(&robots[1], &zones, &robots);
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!(kept[0].standing, [robots[0].robot_id]);
}

/// A rejoin drives out of a zone its node does not lie in as the fleet is started anew. The
/// zone is kept for the robot until it is heard, as it was before, and is free as soon as the
/// robot is heard past it.
#[test]
fn the_zone_a_rejoin_drives_out_of_is_kept_until_the_robot_is_heard_past_it() {
    let new_run = || rejoin_into(square_zone("Z", 2.0, 9.7), 0.0);
    let (mut core, mut robots) = new_run();
    tick(&mut core, &robots);
    core.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();
    let sent = tick(&mut core, &robots);
    let task = sent.dispatches[0].task_uuid;
    let robot = robots[0].robot_id;
    core.confirm_dispatch(task, robot);
    robots[0].available = false;
    robots[0].run_state = RobotRunState::Navigating;
    robots[0].reported_task = Some(task);
    robots[0].reported_executing = Some(task);
    robots[0].route_next = Some(0);
    robots[0].release = Some(ReleaseHeld::dispatched(0));
    robots[0].drive.speed = 0.2;
    robots[0].position = (9.5, 0.0);
    tick(&mut core, &robots);
    let standing = |core: &mut FleetCore, robots: &[RobotInput]| {
        let kept = core.zones_kept_from(&robots[1], &["Z".to_owned()], robots);
        kept.into_iter().flat_map(|wait| wait.standing).collect()
    };
    let before: Vec<Uuid> = standing(&mut core, &robots);
    assert_eq!(before, [robot]);

    let kept = through_the_ledger(&core, &robots);
    let (mut core, _) = new_run();
    core.restore(kept);
    let heard = robots[0].clone();
    robots[0] = RobotInput {
        heard: false,
        localized: false,
        last_place: core.place_kept(robot),
        ..input(robot, 0.0, 0.0, false)
    };
    for round in 0..3 {
        tick(&mut core, &robots);
        let unheard: Vec<Uuid> = standing(&mut core, &robots);
        assert_eq!(unheard, [robot], "round {round}");
    }
    robots[0] = heard;
    robots[0].position = (9.8, 0.0);
    tick(&mut core, &robots);
    let past: Vec<Uuid> = standing(&mut core, &robots);
    assert!(past.is_empty(), "{past:?}");
}

/// Two robots by two nodes of one zone are not both brought back into it in one
/// tick.
#[test]
fn two_rejoins_into_one_zone_are_not_sent_in_one_tick() {
    let zone = Zone {
        polygon: Polygon::new(vec![[9.7, -5.0], [18.0, -5.0], [18.0, 0.3], [9.7, 0.3]]),
        ..square_zone("Z", 0.0, 0.0)
    };
    let (mut core, mut robots) = rejoin_into(zone, 0.0);
    // Off `C`, facing it, a zone edge away.
    robots[1] = facing_back(robots[1].robot_id, (15.4, 0.6), CONTRACT_VERSION);
    robots[1].theta = -std::f64::consts::FRAC_PI_4;
    tick(&mut core, &robots);
    core.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();
    let sent = tick(&mut core, &robots);
    let both = robots.iter().map(|r| rejoins_to(&sent, r.robot_id));
    assert_eq!(both.sum::<usize>(), 1, "{sent:?}");
}

/// A rejoin called off while its robot is not heard from keeps the zone it was
/// sent into: the robot may not have heard it end, and drives on into it.
#[test]
fn a_rejoin_called_off_unheard_keeps_the_zone_it_was_sent_into() {
    let (mut core, mut robots) = rejoin_into_a_zone(26.0);
    tick(&mut core, &robots);
    core.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();
    let sent = tick(&mut core, &robots);
    let rejoin = sent
        .dispatches
        .iter()
        .find(|d| d.spec.rejoin)
        .expect("the rejoin is sent");
    let robot = robots[0].robot_id;
    core.confirm_dispatch(rejoin.task_uuid, robot);
    robots[0].silent = true;
    core.keep_unheard_ways(&robots);
    core.withdraw_rejoin(robot, rejoin.task_uuid);
    let kept = core.zones_kept_from(&robots[1], &["Z".to_owned()], &robots);
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!(kept[0].standing, [robot]);
}

/// A rejoin under way waits for no robot in traffic, and so is in no ring of
/// waits to be sent round or asked to give way: its first release reaches the
/// one node of its route, and it goes out only once its way there is free.
/// Another robot waits for it, and is let on once it has gone.
#[test]
fn a_rejoin_under_way_waits_for_no_robot_and_closes_no_ring() {
    let mut core = rejoin_core(None);
    let other = Uuid::new_v4();
    let mut robots = [
        facing_back(Uuid::new_v4(), (9.4, 0.0), CONTRACT_VERSION),
        handed_over(input(other, 0.0, 0.0, true), CONTRACT_VERSION, &[]),
    ];
    let robot = robots[0].robot_id;
    tick(&mut core, &robots);
    core.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();
    let sent = tick(&mut core, &robots);
    let rejoin = sent
        .dispatches
        .iter()
        .find(|d| d.spec.rejoin)
        .expect("the rejoin is sent");
    let release = &core.releases[&robot];
    assert_eq!(release.until + 1, core.routes[&robot].len(), "let go whole");
    core.confirm_dispatch(rejoin.task_uuid, robot);
    robots[0].available = false;
    robots[0].run_state = RobotRunState::Navigating;
    robots[0].reported_task = Some(rejoin.task_uuid);
    robots[0].reported_executing = Some(rejoin.task_uuid);
    robots[0].route_next = Some(0);
    robots[0].release = Some(ReleaseHeld::dispatched(0));

    let (mission, work) = nav_mission_to("B");
    core.submit_mission(mission).expect("a mission");
    let d = tick(&mut core, &robots);
    let taken = d.dispatches.iter().find(|d| d.task_uuid == work);
    assert_eq!(taken.map(|d| d.spec.released_until), Some(Some(0)), "{d:?}");
    core.confirm_dispatch(work, other);
    robots[1].available = false;
    robots[1].run_state = RobotRunState::Navigating;
    robots[1].reported_executing = Some(work);
    robots[1].route_next = Some(1);
    robots[1].release = Some(ReleaseHeld::dispatched(0));
    for round in 0..5 {
        let d = tick(&mut core, &robots);
        assert_eq!(core.node_waits[&other].holders, [robot], "round {round}");
        assert!(!core.node_waits.contains_key(&robot), "round {round}");
        assert!(!core.traffic_waits.contains_key(&robot), "round {round}");
        assert!(core.traffic_rings.is_empty(), "round {round}");
        assert!(d.interrupts.is_empty(), "round {round}: {d:?}");
    }
}

/// A robot people took out of service is not brought back onto the network: somebody may
/// have it in hand. It stands under the alarm, and goes once it is in service again. One
/// that took its rejoin before goes on.
#[test]
fn a_robot_out_of_service_is_not_brought_back_onto_the_network() {
    for before in ["none", "not taken", "taken"] {
        let mut core = rejoin_core(None);
        let robot = Uuid::new_v4();
        let at = facing_back(robot, (9.4, 0.0), CONTRACT_VERSION);
        let out = Overrides::from_wire([("robot", robot.to_string().as_str(), false)]);
        if before == "none" {
            core.set_overrides(out.clone());
        }
        tick(&mut core, std::slice::from_ref(&at));
        core.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();
        let sent = tick(&mut core, std::slice::from_ref(&at));
        let went = rejoins_to(&sent, robot);
        assert_eq!(went, usize::from(before != "none"), "{before}: {sent:?}");
        if let Some(sent) = sent.dispatches.first() {
            if before == "taken" {
                core.confirm_dispatch(sent.task_uuid, robot);
            } else {
                core.dispatch_not_taken(sent.task_uuid, robot);
            }
            core.set_overrides(out);
            let sent = tick(&mut core, std::slice::from_ref(&at));
            assert_eq!(rejoins_to(&sent, robot), 0, "{before}: {sent:?}");
        }
        let goes_on = core.rejoin_moves.contains_key(&robot);
        assert_eq!(goes_on, before == "taken", "{before}");
        assert_eq!(
            alarm_on(&core, STRANDED_ON_LINK_CODE, robot),
            !goes_on,
            "{before}"
        );
        if !goes_on {
            core.set_overrides(Overrides::default());
            let sent = tick(&mut core, std::slice::from_ref(&at));
            assert_eq!(rejoins_to(&sent, robot), 1, "{before}: {sent:?}");
        }
    }
}

/// A person at the console lets go of a robot found moving with no order, or whose place the
/// fleet did not believe. They may still stand by it: it waits as long as after its key came
/// to automatic, though that has long been on it.
#[test]
fn a_rejoin_waits_for_the_person_who_released_the_robot_to_step_away() {
    use super::super::uncommanded::Stray;
    for what in ["stray", "place"] {
        let mut core = rejoin_core(None);
        let robot = Uuid::new_v4();
        let mut at = facing_back(robot, (9.4, 0.0), CONTRACT_VERSION);
        let step = core.clock.tick_interval_ms();
        if what == "stray" {
            core.restore_stray(robot, Stray::kept("no_task", None, BTreeMap::new()));
        } else {
            at.placing.doubt = Some(PlaceDoubt {
                variant: "moved",
                from: (0.0, 0.0),
                to: (9.4, 0.0),
                times: 1,
                lasting: true,
            });
            at.localized = false;
        }
        let held = |core: &mut FleetCore, at: &RobotInput| {
            let sent = tick(core, std::slice::from_ref(at));
            assert!(sent.dispatches.is_empty(), "{what}: {sent:?}");
        };
        held(&mut core, &at);
        core.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();
        held(&mut core, &at);

        assert!(core.is_stray(robot) || core.is_doubted(robot), "{what}");
        core.released_by_person(robot);
        assert!(!core.is_stray(robot) && !core.is_doubted(robot), "{what}");
        at.placing.doubt = None;
        at.localized = true;
        held(&mut core, &at);
        core.clock.advance(REJOIN_AFTER_AUTO_MS - 3 * step).unwrap();
        held(&mut core, &at);
        let sent = tick(&mut core, std::slice::from_ref(&at));
        assert_eq!(rejoins_to(&sent, robot), 1, "{what}: {sent:?}");
    }
}

/// Two robots stand off one node, each on a link of its own to it. Neither keeps the other
/// from it: one is brought back, and the other once that one has gone on. One whose body
/// would meet the other's on the way waits.
#[test]
fn two_robots_stranded_on_either_side_of_a_node_are_brought_back_in_turn() {
    for (long_m, sent) in [(0.4, 1), (1.6, 0)] {
        let mut core = rejoin_core(Some((20.0, 0.0)));
        let graph = RouteGraph::from_nodes_and_links(
            vec![
                node("A", 0.0, 0.0),
                node("B", 10.0, 0.0),
                node("C", 20.0, 0.0),
            ],
            &[link("AB", "A", "B"), link("CB", "C", "B")],
        );
        core = core.with_world(graph, Vec::new());
        let robots = [9.2, 10.8].map(|x| {
            let mut robot = facing_back(Uuid::new_v4(), (x, 0.0), CONTRACT_VERSION);
            if x > 10.0 {
                robot.theta = 0.0;
            }
            robot.longer_side_m = Some(long_m);
            robot
        });
        tick(&mut core, &robots);
        core.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();
        let first = tick(&mut core, &robots);
        let to = |d: &TickDecision| robots.each_ref().map(|r| rejoins_to(d, r.robot_id));
        assert_eq!(
            to(&first).iter().sum::<usize>(),
            sent,
            "{long_m} m long: {first:?}"
        );
        let Some(dispatch) = first.dispatches.first() else {
            continue;
        };
        core.confirm_dispatch(dispatch.task_uuid, dispatch.robot_id);
        let mut now = robots.clone();
        let gone = usize::from(robots[1].robot_id == dispatch.robot_id);
        now[gone].reported_executing = Some(dispatch.task_uuid);
        for _ in 0..3 {
            let later = tick(&mut core, &now);
            assert_eq!(to(&later), [0, 0], "the node is the first one's: {later:?}");
        }
        core.apply_robot_event(&probe_fleet_interface::RobotTaskEvent::TaskCompleted {
            robot_id: dispatch.robot_id,
            task_id: dispatch.task_uuid,
        });
        now[gone].reported_executing = None;
        now[gone].position = (0.0, 0.0);
        let second = (0..10).any(|_| {
            let decision = tick(&mut core, &now);
            to(&decision)[1 - gone] == 1
        });
        assert!(second, "the other follows");
    }
}

/// Whether a robot 0.8 m west of its node, whose heading is `off_axis` (rad) off the way
/// there, is brought back onto it while `other`, 0.8 m east of the node, is changed by
/// `other_is`.
fn passes_by_one_beyond(
    off_axis: f64,
    kinematics: Kinematics,
    other_is: impl Fn(&mut RobotInput),
) -> bool {
    let (mut core, robots) = beside_one_beyond(off_axis, kinematics, other_is);
    is_brought_back(&mut core, &robots)
}

/// Whether the first of `robots` is sent back onto its node within a few ticks.
fn is_brought_back(core: &mut FleetCore, robots: &[RobotInput]) -> bool {
    (0..3).any(|_| rejoins_to(&tick(core, robots), robots[0].robot_id) == 1)
}

/// The two robots of [`passes_by_one_beyond`], their keys on automatic for long enough.
fn beside_one_beyond(
    off_axis: f64,
    kinematics: Kinematics,
    other_is: impl Fn(&mut RobotInput),
) -> (FleetCore, [RobotInput; 2]) {
    let mut core = rejoin_core(Some((20.0, 0.0)));
    let graph = RouteGraph::from_nodes_and_links(
        vec![
            node("A", 0.0, 0.0),
            node("B", 10.0, 0.0),
            node("C", 20.0, 0.0),
        ],
        &[link("AB", "A", "B"), link("CB", "C", "B")],
    );
    core = core.with_world(graph, Vec::new());
    let mut comes = facing_back(Uuid::new_v4(), (9.2, 0.0), CONTRACT_VERSION);
    comes.theta += off_axis;
    let body = Footprint {
        length_m: 0.32,
        width_m: 0.24,
        field_side_margin_m: 0.3,
        field_front_margin_m: 0.3,
    };
    comes.footprint = Some(body);
    let announce = comes.handover.announce.as_mut().expect("it announced");
    announce.drive = Some(probe_fleet_interface::AnnouncedDrive {
        kinematics,
        transfer_sides_mrad: Vec::new(),
        depart_mrad: 87,
        follows_curves: true,
        joins_links: false,
        stops_on_links: false,
        takes_speed_caps: true,
    });
    let mut other = facing_back(Uuid::new_v4(), (10.8, 0.0), CONTRACT_VERSION);
    other.theta = 0.0;
    other.footprint = Some(body);
    // It is not brought back itself.
    other.automatic = false;
    other_is(&mut other);
    let robots = [comes, other];
    tick(&mut core, &robots);
    core.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();
    (core, robots)
}

/// A robot comes back onto its node only clear of another beyond it: of its body and of the
/// wider of their fields, also where it swings out on a curve on the way. One whose size
/// nobody entered may reach anywhere.
#[test]
fn a_robot_brought_back_keeps_clear_of_what_the_other_really_takes_up() {
    let any = |_: &mut RobotInput| {};
    let wide = |other: &mut RobotInput| {
        let body = other.footprint.as_mut().expect("entered");
        body.field_side_margin_m = 0.5;
    };
    let unknown = |other: &mut RobotInput| (other.footprint, other.longer_side_m) = (None, None);
    let slant = 30.0_f64.to_radians() - 1e-6;
    let turns = Kinematics::Differential;
    assert!(passes_by_one_beyond(0.0, turns, any));
    assert!(!passes_by_one_beyond(0.0, turns, wide));
    assert!(!passes_by_one_beyond(0.0, turns, unknown));
    assert!(!passes_by_one_beyond(slant, turns, any), "it swings out");
    assert!(passes_by_one_beyond(slant, Kinematics::Mecanum, any));
}

/// It keeps as clear of one that has stopped there for good, which holds the node no more.
#[test]
fn a_robot_brought_back_keeps_clear_of_one_that_has_stopped() {
    let stopped = |other: &mut RobotInput| {
        (other.automatic, other.available) = (true, false);
        other.reported_fault = RobotFaultState::Fault;
    };
    let turns = Kinematics::Differential;
    let slant = 30.0_f64.to_radians() - 1e-6;
    assert!(passes_by_one_beyond(0.0, turns, stopped));
    let (mut core, mut robots) = beside_one_beyond(slant, turns, stopped);
    assert!(!is_brought_back(&mut core, &robots), "it swings out");
    // By then it has stood off the network as long itself: that is no bar to it.
    core.clock.advance(2 * REJOIN_AFTER_AUTO_MS).unwrap();
    assert!(!is_brought_back(&mut core, &robots), "it swings out");
    robots[1].position = (20.0, 0.0);
    assert!(is_brought_back(&mut core, &robots), "the other has gone");
}
