use super::super::tests::noted;
use super::super::tests::off_at;
use super::super::tests::{
    alarm_on, cleared, forget_route, on_boot, stall_core, stall_ticks, ticks_in_limit, with_serial,
    x_of,
};
use super::super::tests::{
    announcing, announcing_drive, cancels, carrier, core_on_line, core_with_detour_and_zones,
    core_with_world, crossing, detour_core, dispatched_route, dispatched_route_from, door_graph,
    door_world, driving, driving_to_c, event_names, handed_over, hold_release, input, lane_graph,
    line_graph, line_route, link, moves_sent, nav_mission_to, node, on_its_way, push_core, refusal,
    released, releasing, restarted_while_driving, sent_across, sent_to, square_zone, standing,
    standing_across, steps_order, through_the_ledger, two_way, zone_around_m,
};
use super::super::{
    AlarmGrade, DOOR_LEFT_OPEN_CODE, DRIVE_STALLED_CODE, ProbeEvent, ReportedAlarm,
    RobotFaultState, RobotRunState, SWITCHED_OFF_PASSED_CODE, WireAlarmGrade, WireAlarmRecovery,
};
use super::super::{
    Arc, BTreeSet, CONTRACT_VERSION, FleetCore, HOLD_RESEND_EVERY_MS, HashMap, Interrupt,
    InterruptIntent, NodeHolds, NodeWait, Overrides, ParkMove, Phase, RobotInput, RouteGraph,
    RouteRelease, TickDecision, TickTimes, Uuid, WaitKind, WorkDone, ZoneTaxonomy,
};
use super::super::{ROUTE_CHANGED_CODE, alarm_params};
use probe_fleet_interface::ReleaseHeld;
use probe_fleet_interface::RobotTaskEvent;
use probe_fleet_interface::capability;
use probe_host_interface::HostRejectionReason;
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::{Polygon, RouteLink, RouteNode, Zone};

#[test]
fn a_route_keeps_out_of_a_restricted_zone_unless_its_work_is_inside() {
    let core = || core_with_detour_and_zones(|_| {}, vec![zone_around_m(ZoneTaxonomy::Restricted)]);
    assert_eq!(
        dispatched_route(&mut core(), "B"),
        serde_json::json!(["A", "D", "B"]),
        "passing through is not its work"
    );
    assert_eq!(
        dispatched_route(&mut core(), "M"),
        serde_json::json!(["A", "M"]),
        "work inside goes in"
    );
    assert_eq!(
        dispatched_route_from(&mut core(), (10.0, 0.0), "B"),
        serde_json::json!(["M", "B"]),
        "and comes out"
    );
    let mut off = core();
    off.set_overrides(Overrides::from_wire([("zone", "Z", false)]));
    assert_eq!(
        dispatched_route(&mut off, "B"),
        serde_json::json!(["A", "M", "B"]),
        "a zone switched off loses its rules"
    );
}

#[test]
fn two_robots_contend_a_zone_one_waits() {
    let mut core = core_with_world();
    let ([r1, r2], _) = sent_across(&mut core);

    // Both at their ends, routed, both want the middle zone ZM. Robot 1
    // holds it, asked first, and robot 2 waits: Pause r2.
    let d2 = core.begin_tick(&[input(r1, 0.0, 0.0, false), input(r2, 20.0, 0.0, false)]);
    assert_eq!(d2.interrupts.len(), 1);
    assert_eq!(d2.interrupts[0].robot_id, r2);
    assert!(matches!(d2.interrupts[0].interrupt, Interrupt::Pause));
    assert!(event_names(&core).contains(&"ZoneEntryGranted"));
}

/// A wait node on the way the waiting robot has still to go is passed over:
/// the idle robot parked there would block it further on.
#[test]
fn an_idle_robot_is_not_moved_onto_the_waiting_robots_way() {
    let (mut core, going) = on_its_way(push_core(), "W2");
    let idle = Uuid::new_v4();
    let d = core.begin_tick(&[input(going, 0.0, 0.0, false), input(idle, 10.0, 0.0, true)]);
    assert_eq!(moves_sent(&d, idle), ["W3"], "W1 lies on the way to W2");
}

/// A robot paused for a body on its way is resumed once its route has ended and it says
/// it is off the work, as one paused for a zone is.
#[test]
fn a_robot_paused_for_a_body_is_resumed_once_its_route_ends() {
    let (mut core, [_, b], mut inputs) = standing_across(-1.5);
    core.begin_tick(&inputs);
    assert!(core.shadow_paused.contains_key(&b));
    // The move ends with its route; a move still under way with no route
    // has its route taken back.
    let ended = core.wait_moves.remove(&b).expect("its move");
    core.note_ended_tasks([ended.task]);
    core.clear_route(b);
    inputs[1].paused = true;
    inputs[1].reported_task = None;
    inputs[1].reported_executing = None;
    let d = core.begin_tick(&inputs);
    assert!(sent_to(&d, b, &Interrupt::Resume), "{:?}", d.interrupts);
}

/// Where a robot stands is read once as the tick begins, and read again
/// for one that has moved since: a robot read on one link and now on
/// another holds the ends of the one it is on.
#[test]
fn a_robot_that_moved_since_the_tick_began_holds_where_it_is() {
    let (mut core, [a, _], mut inputs) = standing_across(-6.0);
    inputs[0].position = (5.0, 0.0);
    core.read_spots(&inputs);
    let holds = core.node_holds(&inputs, &HashMap::new());
    let holds_node =
        |holds: &NodeHolds, n: &str| holds.nodes.get(n).is_some_and(|h| h.contains(&a));
    assert!(holds_node(&holds, "A0") && holds_node(&holds, "A1"));

    inputs[0].position = (10.2, -5.0);
    let holds = core.node_holds(&inputs, &HashMap::new());
    assert!(holds_node(&holds, "B0") && holds_node(&holds, "B1"));
    assert!(!holds_node(&holds, "A0") && !holds_node(&holds, "A1"));
}

/// A robot on a task along a line of seven nodes 4 m apart, let drive to
/// `N4`, and the input it reports from there.
fn unheard_way_scene() -> (FleetCore, Uuid, RobotInput) {
    let nodes: Vec<RouteNode> = (0..7)
        .map(|i| node(&format!("N{i}"), 4.0 * f64::from(i), 0.0))
        .collect();
    let links: Vec<RouteLink> = (0..6)
        .flat_map(|i| two_way(&format!("L{i}"), &format!("N{i}"), &format!("N{}", i + 1)))
        .collect();
    let graph = RouteGraph::from_nodes_and_links(nodes, &links);
    let mut core = FleetCore::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(graph.clone())),
        Box::new(BasicTrafficManager::new()),
    )
    .with_world(graph, Vec::new());
    let (robot, task) = (Uuid::new_v4(), Uuid::new_v4());
    let route: Vec<String> = (0..7).map(|i| format!("N{i}")).collect();
    core.take_route(robot, task, route, (2.0, 0.0));
    core.releases.insert(
        robot,
        RouteRelease {
            task,
            attempt: 0,
            until: 4,
            revision: 1,
            floor: 0,
            doors: Vec::new(),
            short_since: None,
            route_hash: String::new(),
        },
    );
    let at = RobotInput {
        reported_task: Some(task),
        reported_executing: Some(task),
        route_next: Some(1),
        release: Some(ReleaseHeld::dispatched(4)),
        ..handed_over(input(robot, 2.0, 0.0, false), CONTRACT_VERSION, &[])
    };
    (core, robot, at)
}

/// A robot whose drive is called off, to send it round, to give way, to take the work back or
/// for a link switched off, is let no further meanwhile: it would hold nodes others wait for,
/// and drive farther than it is to. A pause traffic held it under ends all the same, for it
/// answers the cancel only once a turn it was stopped in is done.
#[test]
fn a_robot_whose_drive_is_called_off_is_let_no_further() {
    for by in 0..5 {
        let (mut core, robot, at) = unheard_way_scene();
        let task = core.route_heads[&robot].task;
        core.releases.get_mut(&robot).expect("a release").until = 1;
        match by {
            0 => {}
            1 => drop(core.reroute_cancels.insert(task, BTreeSet::new())),
            2 => {
                let to = super::super::GiveWay {
                    node: "N0".to_owned(),
                    off: BTreeSet::new(),
                };
                core.yield_cancels.insert(task, to);
            }
            3 => drop(core.take_backs.insert(task, robot)),
            _ => drop(core.switched_off_cancels.insert(task)),
        }
        core.paused.insert(robot);
        let verdicts = core.gate_traffic(&[at]);
        assert_eq!(released(&verdicts, robot).is_empty(), by > 0, "{by}");
        let resumed = |i: &InterruptIntent| i.robot_id == robot && i.interrupt == Interrupt::Resume;
        assert!(verdicts.iter().any(resumed), "{by}: {verdicts:?}");
    }
}

/// Whether the robot of `at` holds `N4`.
fn holds_n4(core: &mut FleetCore, at: &RobotInput) -> bool {
    let inputs = std::slice::from_ref(at);
    core.read_spots(inputs);
    let (_, holds) = core.progress_and_holds(inputs);
    holds
        .nodes
        .get("N4")
        .is_some_and(|h| h.contains(&at.robot_id))
}

/// A robot's word on how far along it is counts only for the task of the
/// route the fleet holds for it: a robot still reporting another task gives
/// an index into that task's route. It holds its way from the route's start,
/// both ahead of it for robots giving way and, not heard from, once its task
/// ends.
#[test]
fn a_robot_reporting_another_task_holds_its_way_from_the_start() {
    let (mut core, robot, mut at) = unheard_way_scene();
    at.reported_executing = Some(Uuid::new_v4());
    at.route_next = Some(4);
    let ahead = core.held_ahead(&at, std::slice::from_ref(&at));
    assert!(ahead.is_superset(&off_at(&["N2"])), "{ahead:?}");

    at.silent = true;
    core.keep_unheard_ways(std::slice::from_ref(&at));
    core.clear_route(robot);
    let inputs = std::slice::from_ref(&at);
    core.read_spots(inputs);
    let (_, holds) = core.progress_and_holds(inputs);
    assert!(
        holds.nodes.get("N2").is_some_and(|h| h.contains(&robot)),
        "not heard: {:?}",
        holds.nodes
    );
}

/// A robot not heard from whose task ends keeps holding the way it was let
/// drive: the end may not have reached it, and it drives on. Heard again, it
/// keeps the way while it still runs the task and lets it go once it says
/// it no longer does. So does a robot last heard on the task, silent yet or not;
/// one that said it is off the task lets the way go with it.
#[test]
fn a_robot_not_heard_from_keeps_the_way_it_was_let_drive_when_its_task_ends() {
    let (mut core, robot, mut at) = unheard_way_scene();
    at.silent = true;
    core.keep_unheard_ways(std::slice::from_ref(&at));
    assert!(holds_n4(&mut core, &at), "let drive to N4");
    core.clear_route(robot);
    assert!(
        holds_n4(&mut core, &at),
        "not heard: the end may not reach it"
    );
    at.silent = false;
    core.keep_unheard_ways(std::slice::from_ref(&at));
    assert!(holds_n4(&mut core, &at), "heard, still on the task");
    at.reported_task = None;
    at.reported_executing = None;
    at.route_next = None;
    at.release = None;
    at.position = (8.0, 0.0);
    core.keep_unheard_ways(std::slice::from_ref(&at));
    assert!(!holds_n4(&mut core, &at), "heard, off the task");

    let off = at;
    let (mut core, robot, at) = unheard_way_scene();
    core.keep_unheard_ways(std::slice::from_ref(&at));
    core.clear_route(robot);
    assert!(holds_n4(&mut core, &at), "last heard on the task");
    let off = RobotInput {
        robot_id: robot,
        ..off
    };
    core.keep_unheard_ways(std::slice::from_ref(&off));
    assert!(!holds_n4(&mut core, &off), "heard since, off the task");

    let (mut core, robot, at) = unheard_way_scene();
    let off = RobotInput {
        robot_id: robot,
        capabilities: at.capabilities,
        ..off
    };
    core.keep_unheard_ways(std::slice::from_ref(&off));
    core.clear_route(robot);
    assert!(!holds_n4(&mut core, &off), "off the task as it ends");
}

/// A robot that is not believed where it says it is drives what it was let and is let no
/// further, until it is believed again.
#[test]
fn a_robot_in_doubt_is_let_no_further_on_its_way() {
    let (mut core, robot, mut at) = unheard_way_scene();
    (at.position, at.route_next) = ((14.0, 0.0), Some(4));
    let let_on = |core: &mut FleetCore, at: &RobotInput| {
        let inputs = std::slice::from_ref(at);
        core.read_spots(inputs);
        core.gate_traffic(inputs);
        core.releases[&robot].until
    };
    at.localized = false;
    at.last_place = Some(at.position);
    at.placing.unsure = Some((40.0, 0.0));
    for _ in 0..5 {
        assert_eq!(let_on(&mut core, &at), 4);
    }
    at.localized = true;
    at.placing.unsure = None;
    assert_eq!(let_on(&mut core, &at), 6, "believed again");
}

/// Nor does it take a zone ahead, which it would keep from others for as long as it is in
/// doubt.
#[test]
fn a_robot_in_doubt_asks_for_no_zone() {
    let nodes = (0..10).map(|i| node(&format!("N{i}"), f64::from(i), 0.0));
    let links: Vec<RouteLink> = (1..10)
        .map(|i| link(&format!("L{i}"), &format!("N{}", i - 1), &format!("N{i}")))
        .collect();
    let graph = RouteGraph::from_nodes_and_links(nodes.collect(), &links);
    let mut core = core_on_line(&graph, vec![square_zone("Z", 3.5, 5.5)]);
    let (robot, task) = (Uuid::new_v4(), Uuid::new_v4());
    hold_release(&mut core, robot, task, line_route(10), 1);
    let mut at = releasing(robot, 0.5, 1, task);
    at.localized = false;
    at.last_place = Some(at.position);
    at.placing.unsure = Some((0.5, 30.0));
    for unsure in [true, false] {
        if !unsure {
            at.localized = true;
            at.placing.unsure = None;
        }
        core.gate_traffic(std::slice::from_ref(&at));
        assert_eq!(core.last_grant.contains_key(&robot), !unsure);
    }
}

/// A robot heard off its task without saying where it is may stand anywhere on the way it
/// was let drive, whichever way its task ends: its answer to the dispatch never in, the way
/// goes only once it says where it is, or that it did not take the task.
#[test]
fn a_robot_that_does_not_say_where_it_is_keeps_the_way_its_task_ended_on() {
    for (unanswered, refuses) in [(false, false), (true, false), (true, true)] {
        let (mut core, robot, mut at) = unheard_way_scene();
        let task = at.reported_executing.expect("its task");
        (at.reported_task, at.reported_executing) = (None, None);
        (at.route_next, at.release) = (None, None);
        at.localized = false;
        at.last_place = Some(at.position);
        core.keep_unheard_ways(std::slice::from_ref(&at));
        if unanswered {
            core.unanswered.insert(task, robot);
            core.unanswered_doubted.insert(task);
            core.settle_unanswered(std::slice::from_ref(&at));
            assert!(core.unanswered.is_empty(), "heard without it");
        } else {
            core.clear_route(robot);
        }
        assert!(holds_n4(&mut core, &at), "unanswered: {unanswered}");
        core.keep_unheard_ways(std::slice::from_ref(&at));
        assert!(holds_n4(&mut core, &at), "unanswered: {unanswered}");
        if refuses {
            core.refuse_dispatch(task, robot, "busy");
            assert!(!holds_n4(&mut core, &at), "it did not take the task");
        }
        at.localized = true;
        core.keep_unheard_ways(std::slice::from_ref(&at));
        assert!(!holds_n4(&mut core, &at), "it says where it is");
    }
}

/// Across a restart the way is kept while the robot has not been heard
/// again, registered or not and however long that takes, and held once it is
/// heard still on the task. It is let go for a robot people took off the
/// roster, unless that is heard after all.
#[test]
fn a_way_kept_across_a_restart_waits_for_its_robot_to_be_heard() {
    let (mut before, robot, mut at) = unheard_way_scene();
    at.silent = true;
    before.keep_unheard_ways(std::slice::from_ref(&at));
    before.clear_route(robot);
    let restarted = || {
        let (mut core, _, _) = unheard_way_scene();
        core.clear_route(robot);
        core.releases.clear();
        core.set_claim_window_ms(1_000);
        core.restore(through_the_ledger(&before, &[]));
        core
    };
    let mut core = restarted();
    core.keep_unheard_ways(&[]);
    at.silent = false;
    core.keep_unheard_ways(std::slice::from_ref(&at));
    assert!(
        holds_n4(&mut core, &at),
        "restarted: heard, still on the task"
    );

    let mut core = restarted();
    core.clock.advance(1_000).unwrap();
    core.keep_unheard_ways(&[]);
    core.keep_unheard_ways(std::slice::from_ref(&at));
    assert!(holds_n4(&mut core, &at), "restarted: heard past the window");

    let mut core = restarted();
    let registered = RobotInput {
        heard: false,
        reported_executing: None,
        ..at.clone()
    };
    core.robot_taken_off(robot, 0);
    core.keep_unheard_ways(std::slice::from_ref(&registered));
    assert!(!holds_n4(&mut core, &registered), "taken off, not heard");

    let mut core = restarted();
    core.robot_taken_off(robot, 0);
    let mut heard = at.clone();
    heard.handover.heard_count = 1;
    core.keep_unheard_ways(std::slice::from_ref(&heard));
    heard.silent = true;
    core.keep_unheard_ways(std::slice::from_ref(&heard));
    assert!(holds_n4(&mut core, &heard), "taken off, and heard since");

    let mut core = restarted();
    core.keep_unheard_ways(std::slice::from_ref(&registered));
    core.keep_unheard_ways(std::slice::from_ref(&at));
    assert!(
        holds_n4(&mut core, &at),
        "restarted: registered, not yet heard, then heard on the task"
    );
}

/// A restart keeps the way of a robot that was heard to the end as well: the route it
/// was sent on, all of it, until it is heard without the task and says where it
/// stands, or has the route taken back for it. So it does with the answer to the
/// dispatch still out.
#[test]
fn a_restart_keeps_the_way_each_robot_was_sent_on() {
    let (mut before, robot, at) = unheard_way_scene();
    before.keep_unheard_ways(std::slice::from_ref(&at));
    let whole = before.routes[&robot].clone();
    before.releases.get_mut(&robot).expect("a release").until = 0;
    let (mut core, _, _) = unheard_way_scene();
    core.clear_route(robot);
    core.releases.clear();
    core.set_claim_window_ms(1_000);
    core.restore(through_the_ledger(&before, &[]));
    let way = &core.unheard_ways[&robot];
    assert_eq!((&way.route, way.until), (&whole, whole.len() - 1));

    let registered = RobotInput {
        heard: false,
        reported_executing: None,
        reported_task: None,
        ..at.clone()
    };
    core.keep_unheard_ways(std::slice::from_ref(&registered));
    assert!(holds_n4(&mut core, &registered), "not yet heard");
    core.keep_unheard_ways(std::slice::from_ref(&at));
    assert!(holds_n4(&mut core, &at), "heard on the task");
    let off = RobotInput {
        heard: true,
        ..registered
    };
    let not_localized = RobotInput {
        localized: false,
        last_place: off.place(),
        ..off.clone()
    };
    core.keep_unheard_ways(std::slice::from_ref(&not_localized));
    assert!(
        holds_n4(&mut core, &not_localized),
        "heard without it, somewhere on that way"
    );
    core.keep_unheard_ways(std::slice::from_ref(&off));
    assert!(!holds_n4(&mut core, &off), "heard without it");
}

/// A robot that drives by releases, called back for work on its way to a
/// wait node, is not stopped where it is: its release grows no further, and
/// its move is cancelled once it stands at the node its release ends at.
/// See ADR-106 D3.
#[test]
fn a_robot_called_back_stops_at_the_end_of_its_release() {
    let mut nodes: Vec<RouteNode> = (0..7)
        .map(|i| node(&format!("N{i}"), 4.0 * f64::from(i), 0.0))
        .collect();
    nodes[0].service_point = true;
    let links: Vec<RouteLink> = (0..6)
        .flat_map(|i| two_way(&format!("L{i}"), &format!("N{i}"), &format!("N{}", i + 1)))
        .collect();
    let graph = RouteGraph::from_nodes_and_links(nodes, &links);
    let mut core = FleetCore::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(graph.clone())),
        Box::new(BasicTrafficManager::new()),
    )
    .with_world(graph, Vec::new());
    let robot = Uuid::new_v4();
    let wait = Uuid::new_v4();
    core.wait_moves.insert(
        robot,
        ParkMove {
            task: wait,
            node: "N0".to_owned(),
            accepted: true,
            keeps_off_ends: false,
            aside: false,
        },
    );
    let route: Vec<String> = (0..7).rev().map(|i| format!("N{i}")).collect();
    core.take_route(robot, wait, route.clone(), (22.0, 0.0));
    core.releases.insert(
        robot,
        RouteRelease {
            task: wait,
            attempt: 0,
            until: 1,
            revision: 1,
            floor: 0,
            doors: Vec::new(),
            short_since: None,
            route_hash: String::new(),
        },
    );
    // Driving `wait` towards route node `next`, holding up to `held`.
    let at = |x: f64, next: usize, held: usize| RobotInput {
        reported_task: Some(wait),
        reported_executing: Some(wait),
        route_next: Some(next),
        release: Some(ReleaseHeld::dispatched(u32::try_from(held).unwrap())),
        ..handed_over(input(robot, x, 0.0, false), CONTRACT_VERSION, &[])
    };
    let (mission, _) = nav_mission_to("N6");
    core.submit_mission(mission).unwrap();
    let cancelled = |d: &TickDecision| sent_to(d, robot, &Interrupt::CancelTask { task_id: wait });
    let d = core.begin_tick(&[at(22.0, 1, 1)]);
    assert!(!cancelled(&d), "not on the link: {:?}", d.interrupts);
    assert!(core.calling_back.contains_key(&robot));
    let until = core.releases[&robot].until;
    let d = core.begin_tick(&[at(19.0, 2, until)]);
    assert!(!cancelled(&d), "not on the link: {:?}", d.interrupts);
    assert!(
        !d.interrupts
            .iter()
            .any(|i| i.robot_id == robot && matches!(i.interrupt, Interrupt::Release { .. })),
        "its release grows no further: {:?}",
        d.interrupts
    );
    assert_eq!(core.releases[&robot].until, until);
    let end = 4.0 * (6.0 - f64::from(u32::try_from(until).unwrap()));
    let d = core.begin_tick(&[at(end, until + 1, until)]);
    assert!(
        cancelled(&d),
        "at the node its release ends at: {:?}",
        d.interrupts
    );
}

/// A zone is an area, not somewhere to stand: a step names a node or a port.
#[test]
fn a_zone_is_not_a_step_target() {
    use probe_host_interface::HostStepKind::Move;
    let mut core = core_with_world();
    let host = steps_order(&mut core, "MES-SZ", vec![(Move, "ZB")]);

    core.begin_tick(&[input(Uuid::new_v4(), 0.0, 0.0, true)]);

    assert_eq!(
        refusal(&host, "MES-SZ"),
        HostRejectionReason::DestinationUnavailable
    );
}

/// A robot holding a way out goes on once the robot asking moves only if
/// every wait it stands in ends at that robot. A ring of waits the asking
/// robot is not in stands as it is when it moves, though each robot in the
/// ring is met twice on the walk; two waits that meet at one robot that
/// waits for the asking robot both end there.
#[test]
fn a_holder_in_a_ring_of_waits_does_not_go_on() {
    let mut core = core_with_world();
    let [asking, holder, other, third] = [(); 4].map(|()| Uuid::new_v4());
    let wait = |holders: Vec<Uuid>| NodeWait {
        node: "M".into(),
        holders,
        kind: WaitKind::Node,
    };
    let progress = HashMap::new();

    core.node_waits_before.insert(holder, wait(vec![other]));
    core.node_waits_before.insert(other, wait(vec![holder]));
    assert!(!core.goes_on(holder, "B", asking, &progress), "a ring");

    core.node_waits_before
        .insert(holder, wait(vec![asking, other]));
    assert!(
        !core.goes_on(holder, "B", asking, &progress),
        "a ring beside"
    );

    core.node_waits_before
        .insert(holder, wait(vec![other, third]));
    core.node_waits_before.insert(other, wait(vec![asking]));
    core.node_waits_before.insert(third, wait(vec![other]));
    assert!(
        core.goes_on(holder, "B", asking, &progress),
        "two waits, one end"
    );

    core.node_waits_before.insert(holder, wait(vec![asking]));
    assert!(core.goes_on(holder, "B", asking, &progress));
}

/// A tick on a world times each part of the traffic step once, for a
/// tick report to show which part a slow `core.traffic` spends its time in.
#[test]
fn a_tick_times_each_part_of_the_traffic_step() {
    let times = Arc::new(TickTimes::new(std::time::Duration::from_millis(200)));
    let mut core = core_with_world();
    core.set_tick_times(Arc::clone(&times));
    core.begin_tick(&[input(Uuid::new_v4(), 0.0, 0.0, true)]);
    for phase in [
        Phase::Traffic,
        Phase::TrafficProgress,
        Phase::TrafficRequests,
        Phase::TrafficTurns,
        Phase::TrafficVerdicts,
        Phase::TrafficShadowPause,
        Phase::SpeedCap,
        Phase::TrafficReassert,
        Phase::TrafficRings,
        Phase::TrafficStalls,
    ] {
        assert_eq!(times.summary(phase).ticks, 1, "{}", phase.name());
    }
}

/// A drive to a node keeps the route planned for it, so a restart takes
/// back the route the robot drives, its release with it.
#[test]
fn a_restart_takes_back_the_route_the_robot_drives() {
    let robot = Uuid::new_v4();
    let (mut core, task, route) = restarted_while_driving(robot);
    assert_eq!(route, ["A", "M"]);
    assert_eq!(core.find_task_mut(task).unwrap().route(), route.as_slice());
    let mut on_the_way = handed_over(driving(robot, 5.0, task), CONTRACT_VERSION, &[]);
    on_the_way.route_next = Some(1);
    on_the_way.release = Some(ReleaseHeld::dispatched(1));
    on_the_way.reported_executing = Some(task);
    let decision = core.begin_tick(std::slice::from_ref(&on_the_way));
    assert_eq!(core.route_of(robot), Some(route.as_slice()));
    assert_eq!(core.releases.get(&robot).map(|r| r.until), Some(1));
    assert!(!cancels(&decision, robot), "{:?}", decision.interrupts);
}

/// A drive restored with no route recorded is not routed again where its
/// robot stands: the robot drives the route it was sent, which the fleet no
/// longer knows, and its route index and release point into that one. Read
/// into a route planned anew they would hold the wrong nodes, so the drive
/// is called off and goes out again on a route the robot is sent, to the
/// same robot. It is paused at once, as the way it was let drive is not
/// known, and called off once it stands where it can set off again.
#[test]
fn a_drive_restored_with_no_route_recorded_goes_out_again() {
    let robot = Uuid::new_v4();
    let (mut core, task, _) = restarted_while_driving(robot);
    forget_route(&mut core, task);
    let mut driving_on = handed_over(driving(robot, 5.0, task), CONTRACT_VERSION, &[]);
    driving_on.route_next = Some(1);
    driving_on.release = Some(ReleaseHeld::dispatched(1));
    driving_on.reported_executing = Some(task);
    driving_on.drive.speed = 1.0;
    let moving = core.begin_tick(std::slice::from_ref(&driving_on));
    core.finish_tick();
    assert!(!cancels(&moving, robot), "not called off while it drives");
    assert!(
        sent_to(&moving, robot, &Interrupt::Pause),
        "held where it is: the way it was let drive is not known"
    );

    let mut on_the_way = driving_on.clone();
    on_the_way.drive.speed = 0.0;
    let decision = core.begin_tick(std::slice::from_ref(&on_the_way));
    core.finish_tick();
    assert!(core.route_of(robot).is_none(), "{:?}", core.route_of(robot));
    assert!(!core.releases.contains_key(&robot));
    assert!(sent_to(
        &decision,
        robot,
        &Interrupt::CancelTask { task_id: task }
    ));
    let again = core.begin_tick(std::slice::from_ref(&on_the_way));
    core.finish_tick();
    assert!(!cancels(&again, robot), "one cancel out at a time");

    let answered = RobotInput {
        task_events: vec![RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: robot,
            task_id: task,
            error: probe_fleet_interface::CANCELLED.to_owned(),
            handshake: None,
            attempt: 0,
        }],
        reported_task: None,
        reported_executing: None,
        route_next: None,
        release: None,
        ..on_the_way.clone()
    };
    core.begin_tick(&[answered]);
    core.finish_tick();
    let idle = RobotInput {
        task_events: Vec::new(),
        available: true,
        ..on_the_way
    };
    let resent = core.begin_tick(&[RobotInput {
        reported_task: None,
        reported_executing: None,
        route_next: None,
        release: None,
        ..idle
    }]);
    let dispatch = resent
        .dispatches
        .iter()
        .find(|d| d.task_uuid == task)
        .expect("the drive goes out again");
    assert_eq!(dispatch.robot_id, robot);
}

/// A restored drive with no route recorded that does not stand and let its
/// work go stands the drive-stall alarm, saying why, rather than wait on
/// unseen.
#[test]
fn a_drive_restored_with_no_route_recorded_that_does_not_settle_stands_the_stall_alarm() {
    let robot = Uuid::new_v4();
    let (mut core, task, _) = restarted_while_driving(robot);
    forget_route(&mut core, task);
    core.set_drive_stall_timeout_ms(1_000);
    let mut on_the_way = handed_over(driving(robot, 5.0, task), CONTRACT_VERSION, &[]);
    on_the_way.route_next = Some(1);
    on_the_way.release = Some(ReleaseHeld::dispatched(2));
    on_the_way.reported_executing = Some(task);
    on_the_way.drive.speed = 1.0;
    for _ in 0..10 {
        core.begin_tick(std::slice::from_ref(&on_the_way));
        core.finish_tick();
    }
    let alarm = core
        .active_alarms()
        .find(|a| a.code.as_str() == DRIVE_STALLED_CODE && a.source == robot.to_string())
        .expect("the stall alarm stands");
    assert_eq!(
        alarm.params.get("variant").map(String::as_str),
        Some("restored")
    );
}

/// The first handover of a restored drive with no route recorded says it is
/// paused, as the Pause the same tick sends: a handover saying otherwise
/// would let the robot drive on its old release before its drive is called
/// off.
#[test]
fn the_handover_of_a_restored_drive_with_no_route_says_it_is_paused() {
    let robot = Uuid::new_v4();
    let (mut core, task, _) = restarted_while_driving(robot);
    forget_route(&mut core, task);
    let mut fresh = handed_over(driving(robot, 5.0, task), CONTRACT_VERSION, &[]);
    fresh.handover.report.handover_boot_id = None;
    fresh.route_next = Some(1);
    fresh.release = Some(ReleaseHeld::dispatched(2));
    fresh.reported_executing = Some(task);
    fresh.drive.speed = 1.0;
    let first = core.begin_tick(std::slice::from_ref(&fresh));
    core.finish_tick();
    assert!(sent_to(&first, robot, &Interrupt::Pause));
    let init = first
        .inits
        .iter()
        .find(|i| i.robot_id == robot)
        .expect("a handover");
    assert!(init.paused, "{init:?}");
}

/// A restored drive with no route recorded turning on a node is let finish
/// the turn: paused partway it would face no way to set off on, and its
/// drive could never be called off.
#[test]
fn a_restored_drive_with_no_route_turning_on_a_node_is_let_finish_the_turn() {
    let robot = Uuid::new_v4();
    let (mut core, task, _) = restarted_while_driving(robot);
    forget_route(&mut core, task);
    let mut turning = handed_over(driving(robot, 0.0, task), CONTRACT_VERSION, &[]);
    turning.theta = std::f64::consts::FRAC_PI_4;
    turning.route_next = Some(1);
    turning.release = Some(ReleaseHeld::dispatched(2));
    turning.reported_executing = Some(task);
    let tick = core.begin_tick(std::slice::from_ref(&turning));
    core.finish_tick();
    assert!(
        !sent_to(&tick, robot, &Interrupt::Pause),
        "{:?}",
        tick.interrupts
    );
    assert!(!cancels(&tick, robot));
}

/// A restored drive with no route recorded holds, until it stands, every
/// node it could reach within the release it says it holds: which nodes
/// those are only the robot knows.
#[test]
fn a_drive_restored_with_no_route_recorded_holds_what_its_release_may_reach() {
    let robot = Uuid::new_v4();
    let (mut core, task, _) = restarted_while_driving(robot);
    forget_route(&mut core, task);
    let mut on_the_way = handed_over(driving(robot, 5.0, task), CONTRACT_VERSION, &[]);
    on_the_way.route_next = Some(1);
    on_the_way.release = Some(ReleaseHeld::dispatched(2));
    on_the_way.reported_executing = Some(task);
    on_the_way.drive.speed = 1.0;
    core.begin_tick(std::slice::from_ref(&on_the_way));
    core.finish_tick();
    core.read_spots(std::slice::from_ref(&on_the_way));
    let holds = core.node_holds(std::slice::from_ref(&on_the_way), &HashMap::new());
    for node in ["M", "B"] {
        assert!(
            holds.nodes.get(node).is_some_and(|h| h.contains(&robot)),
            "{node} held"
        );
    }
}

/// `robot` at `(x, y)` driving its live work on a release the fleet holds no
/// route of, as a restored drive the ledger kept no route of: it says it
/// drives to node `next` of the route it was sent and holds it up to `until`.
fn on_a_release_with_no_route(
    core: &mut FleetCore,
    robot: Uuid,
    (x, y): (f64, f64),
    (next, until): (usize, u32),
) -> RobotInput {
    let task = Uuid::new_v4();
    core.task_robot.insert(task, robot);
    let mut at = handed_over(input(robot, x, y, false), CONTRACT_VERSION, &[]);
    at.reported_task = Some(task);
    at.reported_executing = Some(task);
    at.route_next = Some(next);
    at.release = Some(ReleaseHeld::dispatched(until));
    at.drive.speed = 1.0;
    at
}

/// `at`'s robot come to stand with its drive called off: it reports no work
/// and no release.
fn stood_and_called_off(at: &RobotInput) -> RobotInput {
    let mut stood = at.clone();
    stood.reported_task = None;
    stood.reported_executing = None;
    stood.route_next = None;
    stood.release = None;
    stood.drive.speed = 0.0;
    stood
}

/// `robot` at `(x, y)` driving `task` by releases toward the route node at
/// `next`.
fn releasing_at(robot: Uuid, (x, y): (f64, f64), next: usize, task: Uuid) -> RobotInput {
    let mut at = handed_over(input(robot, x, y, false), CONTRACT_VERSION, &[]);
    at.route_next = Some(next);
    at.reported_executing = Some(task);
    at
}

/// A zone the release of a restored drive with no route recorded may reach
/// is that robot's, though it stands outside it: another robot crossing the
/// zone on a link that shares no node with its way is not let in until the
/// restored drive stands and is called off.
#[test]
fn a_zone_a_restored_drive_with_no_route_may_reach_is_not_given_to_another() {
    let mut nodes: Vec<RouteNode> = (0..10)
        .map(|i| node(&format!("N{i}"), f64::from(i), 0.0))
        .collect();
    nodes.extend([node("C0", 6.75, -7.0), node("C1", 6.75, 7.0)]);
    let mut links: Vec<RouteLink> = (1..10)
        .map(|i| link(&format!("L{i}"), &format!("N{}", i - 1), &format!("N{i}")))
        .collect();
    links.push(link("C", "C0", "C1"));
    let graph = RouteGraph::from_nodes_and_links(nodes, &links);
    let mut core = core_on_line(&graph, vec![square_zone("Z", 6.5, 7.5)]);
    let (restored, other, task) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    let driving_on = on_a_release_with_no_route(&mut core, restored, (5.5, 0.0), (1, 2));
    hold_release(&mut core, other, task, vec!["C0".into(), "C1".into()], 0);
    let crossing = releasing_at(other, (6.75, -7.0), 1, task);

    let verdicts = core.gate_traffic(&[driving_on.clone(), crossing.clone()]);
    assert!(
        released(&verdicts, other).is_empty(),
        "not let into the zone the restored drive may reach: {verdicts:?}"
    );

    let verdicts = core.gate_traffic(&[stood_and_called_off(&driving_on), crossing]);
    assert_eq!(
        released(&verdicts, other),
        [(1, 1)],
        "let in once the restored drive stands"
    );
}

/// A lane the release of a restored drive with no route recorded may reach
/// is held for it both ways, as which way it drives there is not known: a
/// robot at the lane's other end is not let in against it until the
/// restored drive stands and is called off.
#[test]
fn a_lane_a_restored_drive_with_no_route_may_reach_is_not_entered_against_it() {
    let lane = lane_graph();
    let mut nodes: Vec<RouteNode> = lane.nodes().cloned().collect();
    nodes.push(node("P", -1.0, 0.0));
    let mut links: Vec<RouteLink> = lane.links().to_vec();
    links.push(link("LP", "P", "N0"));
    let graph = RouteGraph::from_nodes_and_links(nodes, &links);
    let mut core = core_on_line(&graph, Vec::new());
    let (restored, other, task) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    let driving_on = on_a_release_with_no_route(&mut core, restored, (-1.0, 0.0), (1, 2));
    let back: Vec<String> = std::iter::once("S".to_owned())
        .chain((0..13).rev().map(|i| format!("N{i}")))
        .collect();
    hold_release(&mut core, other, task, back, 0);
    let at_the_end = releasing_at(other, (12.0, -1.0), 1, task);

    let verdicts = core.gate_traffic(&[driving_on.clone(), at_the_end.clone()]);
    assert!(
        released(&verdicts, other).is_empty(),
        "not let into the lane the restored drive may reach: {verdicts:?}"
    );
    let wait = core.node_waits.get(&other).expect("kept with the lane");
    assert!(wait.kind.lane(), "{wait:?}");
    assert!(wait.holders.contains(&restored));

    let verdicts = core.gate_traffic(&[stood_and_called_off(&driving_on), at_the_end]);
    assert!(
        !released(&verdicts, other).is_empty(),
        "let in once the restored drive stands: {verdicts:?}"
    );
}

/// A link the release of a restored drive with no route recorded may reach
/// is its way for the drive shadow: a robot whose link crosses it, with no
/// node and no zone between them, is not let on across it until the
/// restored drive stands and is called off.
#[test]
fn a_link_a_restored_drive_with_no_route_may_reach_is_not_crossed_by_another() {
    let (mut core, [a, b], mut inputs) = crossing(-6.0, false);
    core.routes.remove(&b);
    core.route_heads.remove(&b);
    core.route_known.remove(&b);
    core.releases.remove(&b);
    assert!(core.drives_unheld_release(&inputs[1]));

    let verdicts = core.gate_traffic(&inputs);
    assert!(
        released(&verdicts, a).is_empty(),
        "not let on across the link the restored drive may reach: {verdicts:?}"
    );
    let wait = core.node_waits.get(&a).expect("kept with the link");
    assert!(matches!(wait.kind, WaitKind::Shadow(_)), "{wait:?}");
    assert_eq!(wait.holders, [b]);

    inputs[1] = stood_and_called_off(&inputs[1]);
    let verdicts = core.gate_traffic(&inputs);
    assert_eq!(
        released(&verdicts, a),
        [(2, 1)],
        "let on once the restored drive stands short of the crossing"
    );
}

/// A one-way line `N0` – `N9`, one metre apart, with the zone `Z` around
/// `N7` and a link `C0 → C1` crossing both between `N6` and `N7`, sharing
/// no node with the line; and a robot at `C0` driving by releases to `C1`,
/// let on no further yet.
fn line_crossed_in_a_zone() -> (FleetCore, Uuid, RobotInput) {
    let mut nodes: Vec<RouteNode> = (0..10)
        .map(|i| node(&format!("N{i}"), f64::from(i), 0.0))
        .collect();
    nodes.extend([node("C0", 6.75, -7.0), node("C1", 6.75, 7.0)]);
    let mut links: Vec<RouteLink> = (1..10)
        .map(|i| link(&format!("L{i}"), &format!("N{}", i - 1), &format!("N{i}")))
        .collect();
    links.push(link("C", "C0", "C1"));
    let graph = RouteGraph::from_nodes_and_links(nodes, &links);
    let mut core = core_on_line(&graph, vec![square_zone("Z", 6.5, 7.5)]);
    let (other, task) = (Uuid::new_v4(), Uuid::new_v4());
    hold_release(&mut core, other, task, vec!["C0".into(), "C1".into()], 0);
    let crossing = releasing_at(other, (6.75, -7.0), 1, task);
    (core, other, crossing)
}

/// A zone on the way a robot not heard from was let drive is still that
/// robot's once its task ends: the end may not have reached it, and it
/// drives on into the zone, so another robot is not let in.
#[test]
fn a_zone_on_the_way_kept_for_a_robot_not_heard_from_is_not_given_to_another() {
    let (mut core, other, crossing) = line_crossed_in_a_zone();
    let (gone, task) = (Uuid::new_v4(), Uuid::new_v4());
    hold_release(&mut core, gone, task, line_route(10), 7);
    let mut at = releasing(gone, 5.5, 6, task);
    at.silent = true;
    core.keep_unheard_ways(std::slice::from_ref(&at));
    core.clear_route(gone);
    assert!(core.unheard_ways.contains_key(&gone));

    let verdicts = core.gate_traffic(&[at, crossing]);
    assert!(
        released(&verdicts, other).is_empty(),
        "not let into the zone on the way kept: {verdicts:?}"
    );
}

/// A robot that never said where it is may stand at any node of the way it was let drive, or
/// at the one node of a way that has no link to read: the zone that node lies in is not given
/// to another robot, with its work out or ended.
#[test]
fn a_zone_around_the_one_node_of_a_way_is_not_given_to_another() {
    for ended in [false, true] {
        let (mut core, other, crossing) = line_crossed_in_a_zone();
        let (gone, task) = (Uuid::new_v4(), Uuid::new_v4());
        hold_release(&mut core, gone, task, vec!["N7".to_owned()], 0);
        let mut at = releasing(gone, 5.5, 0, task);
        at.localized = false;
        core.keep_unheard_ways(std::slice::from_ref(&at));
        if ended {
            core.clear_route(gone);
            assert!(core.unheard_ways.contains_key(&gone));
        }

        let verdicts = core.gate_traffic(&[at, crossing]);
        assert!(
            released(&verdicts, other).is_empty(),
            "ended: {ended}, let into the zone: {verdicts:?}"
        );
    }
}

/// A robot that is not believed where it says it is, and moves there, may yet drive the rest
/// of the link it says it is on, with a route elsewhere or none: a zone that link enters is
/// not given to another robot. Once it stands there, short of the zone, the zone is free.
#[test]
fn a_zone_ahead_of_where_an_unbelieved_robot_says_it_moves_is_not_given_to_another() {
    for routed in [false, true] {
        let (mut core, other, crossing) = line_crossed_in_a_zone();
        let (robot, task) = (Uuid::new_v4(), Uuid::new_v4());
        let mut moving = releasing(robot, 0.0, 1, task);
        if routed {
            hold_release(&mut core, robot, task, line_route(3), 2);
        } else {
            moving.reported_executing = None;
            moving.release = None;
        }
        moving.localized = false;
        moving.last_place = Some((0.0, 0.0));
        moving.placing.unsure = Some((6.4, 0.0));
        moving.drive.speed = 1.0;

        let verdicts = core.gate_traffic(&[moving.clone(), crossing.clone()]);
        assert!(
            released(&verdicts, other).is_empty(),
            "routed: {routed}, let into the zone: {verdicts:?}"
        );
        moving.drive.speed = 0.0;
        let verdicts = core.gate_traffic(&[moving, crossing]);
        assert_eq!(released(&verdicts, other), [(1, 1)], "routed: {routed}");
    }
}

/// A robot with no route still moving on a link, as one whose task was
/// taken back mid-link and that drives on to stop, may yet drive the rest
/// of that link: a zone the link enters is not given to another robot. Once
/// it stands, short of the zone, the zone is free again.
#[test]
fn a_zone_ahead_of_a_robot_with_no_route_still_moving_on_a_link_is_not_given_to_another() {
    let (mut core, other, crossing) = line_crossed_in_a_zone();
    let mut stopping = handed_over(
        input(Uuid::new_v4(), 6.4, 0.0, false),
        CONTRACT_VERSION,
        &[],
    );
    stopping.drive.speed = 1.0;

    let verdicts = core.gate_traffic(&[stopping.clone(), crossing.clone()]);
    assert!(
        released(&verdicts, other).is_empty(),
        "not let into the zone the link runs on into: {verdicts:?}"
    );

    stopping.drive.speed = 0.0;
    let verdicts = core.gate_traffic(&[stopping, crossing]);
    assert_eq!(
        released(&verdicts, other),
        [(1, 1)],
        "let in once it stands"
    );
}

/// A robot with no route standing on a link short of a zone does not hold
/// the zone: it holds its body, the link's nodes and lanes, and a zone the
/// link runs on into stays open to others for as long as it stands there.
#[test]
fn a_robot_with_no_route_standing_on_a_link_does_not_hold_the_zone_ahead() {
    let (mut core, other, crossing) = line_crossed_in_a_zone();
    let standing = handed_over(
        input(Uuid::new_v4(), 6.4, 0.0, false),
        CONTRACT_VERSION,
        &[],
    );
    let verdicts = core.gate_traffic(&[standing, crossing]);
    assert_eq!(released(&verdicts, other), [(1, 1)], "{verdicts:?}");
}

/// A robot that drives by releases and does not say how far along it is
/// keeps its whole release for the drive shadow, from the route's start as
/// node holds read it: a robot whose link crosses it is not let on.
#[test]
fn the_release_of_a_robot_that_does_not_say_how_far_it_is_is_not_crossed_by_another() {
    let (mut core, [a, b], mut inputs) = crossing(-6.0, false);
    inputs[1].route_next = None;

    let verdicts = core.gate_traffic(&inputs);
    assert!(
        released(&verdicts, a).is_empty(),
        "not let on across the release: {verdicts:?}"
    );
    let wait = core.node_waits.get(&a).expect("kept with the link");
    assert!(matches!(wait.kind, WaitKind::Shadow(_)), "{wait:?}");
    assert_eq!(wait.holders, [b]);
}

/// A robot that carries a boot id and has not announced that boot is not
/// judged on restore: no route is planned for it, and it is held as a drive
/// on a release with no route, until its announcement comes.
#[test]
fn a_restored_drive_reported_before_its_boot_is_announced_is_not_routed_yet() {
    let robot = Uuid::new_v4();
    let (mut core, task, _) = restarted_while_driving(robot);
    forget_route(&mut core, task);
    let mut before = on_boot(driving(robot, 5.0, task), "b1", Some("b1"));
    before.route_next = Some(1);
    before.release = Some(ReleaseHeld::dispatched(2));
    before.reported_executing = Some(task);
    before.drive.speed = 1.0;
    let tick = core.begin_tick(std::slice::from_ref(&before));
    core.finish_tick();
    assert!(core.route_of(robot).is_none(), "{:?}", core.route_of(robot));
    assert!(!cancels(&tick, robot), "{:?}", tick.interrupts);
    core.read_spots(std::slice::from_ref(&before));
    let holds = core.node_holds(std::slice::from_ref(&before), &HashMap::new());
    for node in ["M", "B"] {
        assert!(
            holds.nodes.get(node).is_some_and(|h| h.contains(&robot)),
            "{node} held"
        );
    }

    let mut announced = handed_over(before.clone(), CONTRACT_VERSION, &[]);
    announced.handover.report.handover_boot_id = None;
    let next = core.begin_tick(std::slice::from_ref(&announced));
    core.finish_tick();
    assert!(core.route_of(robot).is_none());
    assert!(
        sent_to(&next, robot, &Interrupt::Pause),
        "judged once announced: {:?}",
        next.interrupts
    );
}

/// A restored drive whose robot has not announced its boot and says no
/// release is routed where it stands as before: with no release to hold it
/// by, waiting for the announcement would leave it driving past the traffic
/// gate.
#[test]
fn a_restored_drive_saying_no_release_before_its_boot_is_announced_is_routed() {
    let robot = Uuid::new_v4();
    let (mut core, task, _) = restarted_while_driving(robot);
    forget_route(&mut core, task);
    let mut before = on_boot(driving(robot, 5.0, task), "b1", Some("b1"));
    before.route_next = Some(1);
    before.release = None;
    before.reported_executing = Some(task);
    before.drive.speed = 1.0;
    core.begin_tick(std::slice::from_ref(&before));
    core.finish_tick();
    assert!(core.route_of(robot).is_some(), "routed for traffic to gate");
}

/// A restored drive that moves inside the radius of its target node is not at
/// the end of its drive: it is held like any restored drive, and only one
/// that stands there, as at a port, is routed where it stands.
#[test]
fn a_restored_drive_moving_within_its_target_node_is_not_at_the_end() {
    let robot = Uuid::new_v4();
    let (mut core, task, route) = restarted_while_driving(robot);
    forget_route(&mut core, task);
    let last = route.last().expect("a route");
    let mut moving = handed_over(driving(robot, x_of(last), task), CONTRACT_VERSION, &[]);
    moving.route_next = Some(route.len() - 1);
    moving.release = Some(ReleaseHeld::dispatched(2));
    moving.reported_executing = Some(task);
    moving.drive.speed = 1.0;
    let tick = core.begin_tick(std::slice::from_ref(&moving));
    core.finish_tick();
    assert!(core.route_of(robot).is_none(), "{:?}", core.route_of(robot));
    assert!(
        sent_to(&tick, robot, &Interrupt::Pause),
        "{:?}",
        tick.interrupts
    );

    let (mut core, task, _) = restarted_while_driving(robot);
    forget_route(&mut core, task);
    let mut standing = handed_over(driving(robot, x_of(last), task), CONTRACT_VERSION, &[]);
    standing.route_next = Some(route.len() - 1);
    standing.release = Some(ReleaseHeld::dispatched(2));
    standing.reported_executing = Some(task);
    standing.drive.speed = 0.0;
    core.begin_tick(std::slice::from_ref(&standing));
    core.finish_tick();
    assert!(core.route_of(robot).is_some(), "routed where it stands");
}

/// A robot that drives the whole route it is sent is routed where it stands
/// when the ledger kept no route; it still drives the route it was sent, so
/// the index it reports points into that one and is not read into the new.
#[test]
fn a_route_planned_anew_on_restore_does_not_take_the_robots_old_index() {
    let robot = Uuid::new_v4();
    let (mut core, task, _) = restarted_while_driving(robot);
    forget_route(&mut core, task);
    let mut on_the_way = handed_over(driving(robot, 5.0, task), CONTRACT_VERSION - 1, &[]);
    on_the_way.route_next = Some(1);
    on_the_way.reported_executing = Some(task);
    core.begin_tick(std::slice::from_ref(&on_the_way));
    core.finish_tick();
    assert!(core.route_of(robot).is_some(), "routed where it stands");
    assert_eq!(core.said_next(&on_the_way), None);
    assert!(!matches!(
        core.route_progress(&on_the_way),
        Some(super::super::RouteProgress::Next(_))
    ));
}

/// A robot not yet let drive onto a switched-off link is let drive no
/// further than the node before it, and its work is cancelled once it
/// stands at the end of what it holds.
#[test]
fn a_robot_not_let_onto_a_switched_off_link_is_turned_where_its_release_ends() {
    let mut core = detour_core();
    let robot = Uuid::new_v4();
    let start = handed_over(input(robot, 0.0, 0.0, true), CONTRACT_VERSION, &[]);
    let task = driving_to_c(&mut core, robot, &start);
    core.releases.get_mut(&robot).expect("released").until = 1;
    core.set_overrides(Overrides::from_wire([("link", "BC", false)]));

    let at = |x: f64, next: usize| RobotInput {
        route_next: Some(next),
        reported_executing: Some(task),
        ..handed_over(input(robot, x, 0.0, false), CONTRACT_VERSION, &[])
    };
    let decision = core.begin_tick(&[at(0.0, 1)]);
    assert!(!cancels(&decision, robot), "{:?}", decision.interrupts);
    assert!(
        decision.interrupts.iter().all(|i| !matches!(
            i.interrupt,
            Interrupt::Release { released_until, .. } if released_until > 2
        )),
        "never onto B → C: {:?}",
        decision.interrupts
    );
    assert!(core.releases[&robot].until <= 2);
    core.finish_tick();

    core.releases.get_mut(&robot).expect("released").until = 2;
    let decision = core.begin_tick(&[at(20.0, 3)]);
    assert!(cancels(&decision, robot), "{:?}", decision.interrupts);
}

/// Where zones overlap, a robot standing in both holds both: another robot
/// is not let into the second, and the robot itself asks for the zone ahead,
/// not for one it already stands in.
#[test]
fn a_robot_where_zones_overlap_holds_them_all() {
    let graph = RouteGraph::from_nodes_and_links(
        vec![node("A", 0.0, 0.0), node("B", 10.0, 0.0)],
        &two_way("AB", "A", "B"),
    );
    let core_on = |zones: Vec<Zone>| {
        FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph.clone(), zones)
    };
    let (holder, robot) = (Uuid::new_v4(), Uuid::new_v4());
    let paused = |verdicts: &[InterruptIntent], who: Uuid| {
        verdicts
            .iter()
            .any(|v| v.robot_id == who && matches!(v.interrupt, Interrupt::Pause))
    };

    // Z1 4 – 6 and Z2 5 – 7 overlap at 5 – 6, where the holder stands. A robot
    // coming from B meets Z2 first.
    let mut core = core_on(vec![
        square_zone("Z1", 4.0, 6.0),
        square_zone("Z2", 5.0, 7.0),
    ]);
    core.routes.insert(robot, vec!["B".into(), "A".into()]);
    let verdicts = core.gate_traffic(&[
        input(holder, 5.5, 0.0, false),
        input(robot, 10.0, 0.0, false),
    ]);
    assert!(
        paused(&verdicts, robot),
        "the second zone the holder stands in is held too"
    );
    let states = core.zone_states(&[(holder, 5.5, 0.0)]);
    assert_eq!(states.len(), 2, "{states:?}");
    assert!(states.iter().all(|s| s.occupants == vec![holder]));

    // The robot in Z1 ∩ Z2 heading to B asks for Z3 ahead, which another holds.
    let mut core = core_on(vec![
        square_zone("Z1", 4.0, 6.0),
        square_zone("Z2", 5.0, 7.0),
        square_zone("Z3", 8.0, 9.0),
    ]);
    core.routes.insert(robot, vec!["A".into(), "B".into()]);
    let verdicts = core.gate_traffic(&[
        input(robot, 5.5, 0.0, false),
        input(holder, 8.5, 0.0, false),
    ]);
    assert!(
        paused(&verdicts, robot),
        "held out of the zone ahead, not let on for one it stands in"
    );
}

/// A door's zone carries its outline for the console, which has no overlay
/// zone to draw it from; the site's own zones do not.
#[test]
fn a_door_zone_carries_its_outline() {
    let mut core = FleetCore::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(door_graph())),
        Box::new(BasicTrafficManager::new()),
    );
    core.install_world(door_world("RF"));
    let states = core.zone_states(&[(Uuid::new_v4(), 11.0, 0.0)]);
    let door = states
        .iter()
        .find(|s| s.zone_id == "door:DOOR-1")
        .expect("the robot holds the door");
    let outline = door.polygon.as_ref().expect("an outline");
    assert_eq!(outline.len(), 4);
    assert!(
        states
            .iter()
            .filter(|s| !s.zone_id.starts_with("door:"))
            .all(|s| s.polygon.is_none())
    );
}

fn holds_still(verdicts: &[InterruptIntent], robot: Uuid) -> bool {
    verdicts
        .iter()
        .any(|v| v.robot_id == robot && matches!(v.interrupt, Interrupt::Pause | Interrupt::Resume))
}

/// A robot that drives by releases is let go up to the node short of a
/// zone another robot holds, and on through it once the zone is free, each
/// release with the next number, never paused. Released into the zone, it
/// holds it: another robot asking for it is held out.
#[test]
fn a_release_stops_short_of_a_held_zone_and_grows_once_it_is_free() {
    let graph = line_graph(10, None);
    let mut core = core_on_line(&graph, vec![square_zone("Z", 6.5, 7.5)]);
    let (robot, holder, other, task) = (
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
    );
    hold_release(&mut core, robot, task, line_route(10), 1);
    let at = releasing(robot, 0.5, 1, task);

    let verdicts = core.gate_traffic(&[at.clone(), input(holder, 7.0, 0.0, false)]);
    assert_eq!(
        released(&verdicts, robot),
        [(1, 6)],
        "short of the held zone"
    );
    assert!(!holds_still(&verdicts, robot), "traffic does not pause it");

    let verdicts = core.gate_traffic(std::slice::from_ref(&at));
    assert_eq!(
        released(&verdicts, robot),
        [(2, 8)],
        "once free, through it to the node past it"
    );

    let verdicts = core.gate_traffic(std::slice::from_ref(&at));
    assert!(
        released(&verdicts, robot).is_empty(),
        "nothing more to let go"
    );

    core.routes
        .insert(other, (5..10).map(|i| format!("N{i}")).collect());
    let verdicts = core.gate_traffic(&[at, input(other, 5.0, 0.0, false)]);
    assert!(
        verdicts
            .iter()
            .any(|v| v.robot_id == other && matches!(v.interrupt, Interrupt::Pause)),
        "the zone released into is the robot's: {verdicts:?}"
    );
}

/// A robot that says it holds less than released is sent the latest again,
/// a second after it first says so and once a second after, not before;
/// once it holds it, no more.
#[test]
fn a_release_the_robot_did_not_get_is_sent_again() {
    let graph = line_graph(10, None);
    let mut core = core_on_line(&graph, Vec::new());
    let (robot, task) = (Uuid::new_v4(), Uuid::new_v4());
    hold_release(&mut core, robot, task, line_route(10), 7);
    core.releases.get_mut(&robot).expect("held").revision = 2;
    let mut short = releasing(robot, 0.5, 1, task);
    short.release = Some(ReleaseHeld::dispatched(3));

    assert!(
        core.resend_releases(std::slice::from_ref(&short), &[])
            .is_empty()
    );
    core.clock.advance(HOLD_RESEND_EVERY_MS - 1).unwrap();
    assert!(
        core.resend_releases(std::slice::from_ref(&short), &[])
            .is_empty()
    );
    core.clock.advance(1).unwrap();
    let again = core.resend_releases(std::slice::from_ref(&short), &[]);
    assert_eq!(
        released(&again, robot),
        [(2, 7)],
        "the latest, its number kept"
    );
    assert!(
        core.resend_releases(std::slice::from_ref(&short), &[])
            .is_empty()
    );

    let mut holding = short;
    holding.release = Some(ReleaseHeld::dispatched(7));
    core.clock.advance(HOLD_RESEND_EVERY_MS).unwrap();
    assert!(core.resend_releases(&[holding], &[]).is_empty());
}

/// A robot is held to have the release by how far it reaches, whatever number it
/// echoes: one that echoes a higher number for less is sent the latest again,
/// one that echoes an older number for all of it is not, and what is sent again
/// names the route.
#[test]
fn a_release_is_held_by_its_reach_and_not_by_its_number() {
    let graph = line_graph(10, None);
    let mut core = core_on_line(&graph, Vec::new());
    let (robot, task) = (Uuid::new_v4(), Uuid::new_v4());
    hold_release(&mut core, robot, task, line_route(10), 7);
    let sent = core.releases.get_mut(&robot).expect("held");
    sent.revision = 2;
    sent.route_hash = "4277c6d141ae8379".to_owned();
    let echoing = |revision, until| {
        let mut input = releasing(robot, 0.5, 1, task);
        input.release = Some(ReleaseHeld {
            revision,
            until,
            beyond_mm: 0,
        });
        input
    };

    let short = echoing(9, 3);
    assert!(
        core.resend_releases(std::slice::from_ref(&short), &[])
            .is_empty()
    );
    core.clock.advance(HOLD_RESEND_EVERY_MS).unwrap();
    let again = core.resend_releases(std::slice::from_ref(&short), &[]);
    assert_eq!(
        released(&again, robot),
        [(2, 7)],
        "a higher number held less"
    );
    assert!(
        again.iter().all(|sent| matches!(
            &sent.interrupt,
            Interrupt::Release { released_beyond_mm: 0, route_hash, .. }
                if route_hash == "4277c6d141ae8379"
        )),
        "{again:?}"
    );

    core.clock.advance(HOLD_RESEND_EVERY_MS).unwrap();
    assert!(
        core.resend_releases(&[echoing(0, 7)], &[]).is_empty(),
        "an older number held all of it"
    );
}

/// A drive to a robot that drives by releases goes out released only short
/// of the first zone ahead, traffic not having judged it yet; a robot of
/// another contract is given none.
#[test]
fn a_drive_goes_out_released_short_of_the_first_zone() {
    let dispatch_to = |contract: u32| {
        let graph = door_graph();
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        );
        core.install_world(door_world("RF"));
        let (mission, task) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        let mut robot = input(Uuid::new_v4(), 0.0, 0.0, true);
        robot.capabilities.add(capability::PIO_RF);
        let mut robot = announcing(robot, "b1");
        robot.handover.announce.as_mut().unwrap().contract_version = contract;
        robot.handover.announce.as_mut().unwrap().capabilities = vec![capability::PIO_RF.into()];
        let tick = core.begin_tick(&[robot]);
        let held_name = core.releases.values().next().map(|r| r.route_hash.clone());
        tick.dispatches
            .into_iter()
            .find(|d| d.task_uuid == task)
            .map(|d| (d.spec, held_name))
    };
    let (spec, held_name) = dispatch_to(CONTRACT_VERSION).expect("the drive goes out");
    assert_eq!(spec.route, vec!["A", "D1", "D2", "B"]);
    assert_eq!(spec.released_until, Some(0), "short of the door's zone");
    assert_eq!(spec.released_beyond_mm, 0);
    // Every release of the route names it as the dispatch's own bytes do.
    let name = probe_fleet_interface::route_hash(
        spec.layout.as_ref(),
        spec.starts_on_link,
        spec.rejoin,
        &spec.route,
    );
    assert_eq!(name.len(), 16);
    assert_eq!(
        held_name,
        Some(name),
        "the release names the dispatched route"
    );
    assert!(
        dispatch_to(CONTRACT_VERSION - 1).is_none(),
        "a robot of another contract is given no work"
    );
}

/// Outside any zone a release still stops at the node short of the nodes
/// another robot holds: those a robot ahead was released to and has not
/// passed, and the node an idle robot stands at.
#[test]
fn a_release_stops_short_of_the_nodes_another_robot_holds() {
    let graph = line_graph(10, None);
    let mut core = core_on_line(&graph, Vec::new());
    let (robot, ahead, task, ahead_task) = (
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
    );
    hold_release(&mut core, robot, task, line_route(10), 1);
    hold_release(&mut core, ahead, ahead_task, line_route(10), 6);
    let verdicts = core.gate_traffic(&[
        releasing(robot, 0.5, 1, task),
        releasing(ahead, 4.5, 5, ahead_task),
    ]);
    assert_eq!(
        released(&verdicts, robot),
        [(1, 3)],
        "short of N4, the node the robot ahead last left"
    );

    let (other, idle, other_task) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    hold_release(&mut core, other, other_task, line_route(10), 0);
    core.routes.remove(&robot);
    core.routes.remove(&ahead);
    let verdicts = core.gate_traffic(&[
        releasing(other, 0.0, 1, other_task),
        input(idle, 2.0, 0.0, true),
    ]);
    assert_eq!(
        released(&verdicts, other),
        [(1, 1)],
        "short of the idle robot"
    );
}

/// A robot holds with its node the nodes that interfere with it: on a line
/// of nodes 1 m apart, robots 2.1 m long with a 0.3 m field margin reach
/// two nodes either way, so a release stops two nodes further short of an
/// idle robot than the node it stands at. A robot's own partners do not
/// hold it back, and a robot whose footprint is not entered holds only its
/// node. See ADR-105.
#[test]
fn a_release_stops_short_of_the_nodes_that_interfere_with_a_held_one() {
    let carrier = crate::node_pairs::Footprint {
        length_m: 2.1,
        width_m: 1.3,
        field_side_margin_m: 0.3,
        field_front_margin_m: 0.3,
    };
    let release_past = |footprint: Option<crate::node_pairs::Footprint>, idle_at: Option<f64>| {
        let graph = line_graph(10, None);
        let mut core = core_on_line(&graph, Vec::new());
        let (robot, idle, task) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        hold_release(&mut core, robot, task, line_route(10), 0);
        let mut inputs = vec![releasing(robot, 0.0, 1, task)];
        inputs.extend(idle_at.map(|x| input(idle, x, 0.0, true)));
        for input in &mut inputs {
            input.footprint = footprint;
        }
        released(&core.gate_traffic(&inputs), robot)
    };
    assert_eq!(release_past(None, Some(6.0)), [(1, 5)], "short of N6 only");
    assert_eq!(
        release_past(Some(carrier), Some(6.0)),
        [(1, 3)],
        "short of N4, N6's partner"
    );
    assert_eq!(
        release_past(Some(carrier), None),
        release_past(None, None),
        "its own partners hold nobody back"
    );
}

/// A robot beside a node holds it only against the robots it would
/// interfere with there: a carrier standing at N6 reaches another carrier
/// at N4, 2 m off, but not a small robot there, so the small one is let on
/// to N4 and the carrier only to N3. See ADR-105.
#[test]
fn a_node_beside_a_robot_is_held_against_the_robots_it_would_reach() {
    let footprint = |length_m, width_m| crate::node_pairs::Footprint {
        length_m,
        width_m,
        field_side_margin_m: 0.3,
        field_front_margin_m: 0.3,
    };
    let release_past = |mover: crate::node_pairs::Footprint| {
        let graph = line_graph(10, None);
        let mut core = core_on_line(&graph, Vec::new());
        let (robot, idle, task) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        hold_release(&mut core, robot, task, line_route(10), 0);
        let mut going = releasing(robot, 0.0, 1, task);
        going.footprint = Some(mover);
        let mut standing = input(idle, 6.0, 0.0, true);
        standing.footprint = Some(footprint(2.1, 1.3));
        released(&core.gate_traffic(&[going, standing]), robot)
    };
    assert_eq!(release_past(footprint(2.1, 1.3)), [(1, 3)], "a carrier");
    assert_eq!(release_past(footprint(0.8, 0.6)), [(1, 4)], "a small robot");
}

/// A robot held short of a node is not let stand beside it either, or it
/// would hold the node it waits for: two rows driven opposite ways, joined
/// by a two-way lane `N49`–`N50`, and `N60` beside the corner `N50`. With
/// `a` standing at `N49`, the lane's other end, `b` coming to go down the
/// lane waits at `N69`, not `N60`; once `a` has work through `N50` it is let
/// out that way. Stood at `N60`, `b` would hold `N50` while waiting for the
/// lane `a` holds to leave by it. See ADR-105.
#[test]
fn a_robot_held_short_of_a_node_is_not_let_stand_beside_it() {
    let nodes = vec![
        node("N40", 0.0, 4.0),
        node("N50", 3.0, 4.0),
        node("N60", 5.5, 4.0),
        node("N69", 8.0, 4.0),
        node("N39", 0.0, 0.0),
        node("N49", 3.0, 0.0),
        node("N59", 5.5, 0.0),
    ];
    let mut links = vec![
        link("L69", "N69", "N60"),
        link("L60", "N60", "N50"),
        link("L50", "N50", "N40"),
        link("L39", "N39", "N49"),
        link("L49", "N49", "N59"),
    ];
    links.extend(two_way("C", "N49", "N50"));
    let graph = RouteGraph::from_nodes_and_links(nodes, &links);
    let down: Vec<String> = ["N69", "N60", "N50", "N49", "N59"]
        .map(str::to_owned)
        .to_vec();
    let out: Vec<String> = ["N49", "N50", "N40"].map(str::to_owned).to_vec();
    let at = |robot, (x, y): (f64, f64), next, task| {
        let mut input = handed_over(input(robot, x, y, false), CONTRACT_VERSION, &[]);
        input.route_next = Some(next);
        input.reported_executing = Some(task);
        input
    };
    let run = |sized: fn(RobotInput) -> RobotInput| {
        let mut core = core_on_line(&graph, Vec::new());
        let (a, b, a_task, b_task) = (
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
        );
        hold_release(&mut core, b, b_task, down.clone(), 0);
        let b_at = sized(at(b, (8.0, 4.0), 1, b_task));
        let standing = sized(input(a, 3.0, 0.0, true));
        let b_released = released(&core.gate_traffic(&[standing, b_at.clone()]), b);
        hold_release(&mut core, a, a_task, out.clone(), 0);
        let a_at = sized(at(a, (3.0, 0.0), 1, a_task));
        let a_released = released(&core.gate_traffic(&[a_at, b_at]), a);
        (b_released, a_released)
    };
    let (b_released, _) = run(|i| i);
    assert_eq!(b_released, [(1, 1)], "without footprints, to N60");
    let (b_released, a_released) = run(carrier);
    assert!(b_released.is_empty(), "held at N69: {b_released:?}");
    assert_eq!(a_released, [(1, 2)], "a leaves through N50");

    // Already stood at N60 (a release is never taken back), `b` and `a` wait
    // in a ring; a way round for `a` keeps off N60 and the N50 `b` holds
    // beside it, not N60 alone, which `a` does not drive through.
    let mut core = core_on_line(&graph, Vec::new());
    let (a, b, a_task, b_task) = (
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
    );
    hold_release(&mut core, b, b_task, down.clone(), 1);
    hold_release(&mut core, a, a_task, out.clone(), 0);
    let inputs = [
        carrier(at(a, (3.0, 0.0), 1, a_task)),
        carrier(at(b, (5.5, 4.0), 2, b_task)),
    ];
    core.traffic(&inputs);
    assert!(core.same_ring(a, b), "a ring: {:?}", core.node_waits);
    let off = core
        .standing_in_the_way(a, &inputs)
        .expect("b stands in a's way");
    assert_eq!(off, off_at(&["N50", "N60"]));

    // A drive for `b` goes out held at N69 as well, and planning counts
    // N59, beside the corner `a` stands at, among the nodes `a` keeps.
    let first_release = |sized: fn(RobotInput) -> RobotInput| {
        let mut core = core_on_line(&graph, Vec::new());
        let (mission, task) = nav_mission_to("N59");
        core.submit_mission(mission).unwrap();
        let mut b_at = announcing(input(b, 8.0, 4.0, true), "b1");
        b_at.handover.announce.as_mut().unwrap().contract_version = CONTRACT_VERSION;
        let inputs = [sized(b_at), sized(input(a, 3.0, 0.0, false))];
        let spec = core
            .begin_tick(&inputs)
            .dispatches
            .into_iter()
            .find(|d| d.task_uuid == task)
            .expect("the drive goes out")
            .spec;
        (spec.released_until, core.standing_nodes(b, &inputs))
    };
    assert_eq!(
        first_release(|i| i).0,
        Some(1),
        "without footprints, to N60"
    );
    let (until, standing) = first_release(carrier);
    assert_eq!(until, Some(0), "held at N69");
    assert!(standing.contains("N59"), "{standing:?}");
}

/// A robot let into a zone is let on to the first node past it, and is not
/// let in while another robot holds that node: let in, it could not leave,
/// and the robot at the node could not come in. The one held out is kept
/// with the node for the stall alarm.
#[test]
fn a_robot_is_let_into_a_zone_only_with_its_way_out() {
    let graph = line_graph(10, None);
    let mut core = core_on_line(&graph, vec![square_zone("Z", 3.5, 5.5)]);
    let (robot, waiter, task) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    hold_release(&mut core, robot, task, line_route(10), 1);
    let at = releasing(robot, 0.5, 1, task);

    let verdicts = core.gate_traffic(&[at.clone(), input(waiter, 6.0, 0.0, true)]);
    assert_eq!(released(&verdicts, robot), [(1, 3)], "short of the zone");
    let wait = core.node_waits.get(&robot).expect("kept with the node");
    assert_eq!(wait.node, "N6");
    assert_eq!(wait.holders, [waiter]);
    assert!(!wait.kind.lane());

    let verdicts = core.gate_traffic(std::slice::from_ref(&at));
    assert_eq!(released(&verdicts, robot), [(2, 7)], "through, past N6");
    assert!(core.node_waits.is_empty());
}

/// Of two robots in a row at a zone's edge, the one behind does not ask for
/// the zone, whichever is judged first: it cannot drive to the node short of
/// it, where the one ahead stands, and granted it would hold the zone while
/// that one waits to come in.
#[test]
fn a_robot_behind_another_at_a_zone_does_not_ask_for_it() {
    let graph = line_graph(10, None);
    let mut core = core_on_line(&graph, vec![square_zone("Z", 3.5, 5.5)]);
    let (behind, ahead, behind_task, ahead_task) = (
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
    );
    hold_release(&mut core, behind, behind_task, line_route(10), 2);
    hold_release(&mut core, ahead, ahead_task, line_route(10), 3);
    let verdicts = core.gate_traffic(&[
        releasing(behind, 1.5, 2, behind_task),
        releasing(ahead, 3.0, 4, ahead_task),
    ]);
    assert_eq!(released(&verdicts, ahead), [(1, 9)], "into the zone and on");
    assert!(released(&verdicts, behind).is_empty(), "{verdicts:?}");
    assert!(
        !core.traffic_waits.contains_key(&behind),
        "it asked for nothing"
    );
    let wait = core.node_waits.get(&behind).expect("kept with the node");
    assert_eq!(wait.node, "N3");
    assert_eq!(wait.holders, [ahead]);
}

/// A robot whose way out of a zone another robot stands on does not ask
/// for the zone, whichever is judged first: granted, it would hold the zone
/// while it could not go in, and keep out one whose way out is clear.
#[test]
fn a_robot_with_its_way_out_held_does_not_ask_for_the_zone() {
    let mut nodes: Vec<RouteNode> = (0..10)
        .map(|i| node(&format!("N{i}"), f64::from(i), 0.0))
        .collect();
    nodes.push(node("S0", 4.0, -6.0));
    nodes.push(node("S1", 4.0, 6.0));
    let mut links: Vec<RouteLink> = (1..10)
        .map(|i| link(&format!("L{i}"), &format!("N{}", i - 1), &format!("N{i}")))
        .collect();
    links.push(link("LS0", "S0", "N4"));
    links.push(link("LS1", "N4", "S1"));
    let graph = RouteGraph::from_nodes_and_links(nodes, &links);
    let mut core = core_on_line(&graph, vec![square_zone("Z", 3.5, 5.5)]);
    let (held, across, idle) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    let (held_task, across_task) = (Uuid::new_v4(), Uuid::new_v4());
    hold_release(&mut core, held, held_task, line_route(10), 1);
    let across_route = ["S0", "N4", "S1"].map(str::to_owned).to_vec();
    hold_release(&mut core, across, across_task, across_route, 0);
    let mut across_at = releasing(across, 4.0, 1, across_task);
    across_at.position = (4.0, -6.0);
    let verdicts = core.gate_traffic(&[
        releasing(held, 0.5, 1, held_task),
        across_at,
        input(idle, 6.0, 0.0, true),
    ]);
    assert_eq!(released(&verdicts, across), [(1, 2)], "through the zone");
    assert_eq!(released(&verdicts, held), [(1, 3)], "short of the zone");
    let wait = core.node_waits.get(&held).expect("kept with its way out");
    assert_eq!(wait.node, "N6");
    assert_eq!(wait.holders, [idle]);
}

/// A robot's way out of a zone is judged once a tick, with what the robots
/// judged before it were let drive to that tick: one whose way out another
/// was just let onto, to stand there once done, neither asks for the zone
/// nor is granted it, and one let in first keeps its way out from the robot
/// after it.
#[test]
fn a_way_out_let_to_another_robot_this_tick_holds_the_zone_back() {
    let mut nodes: Vec<RouteNode> = (0..10)
        .map(|i| node(&format!("N{i}"), f64::from(i), 0.0))
        .collect();
    nodes.push(node("R", 6.0, -6.0));
    nodes.push(node("S", 6.0, 6.0));
    let mut links: Vec<RouteLink> = (1..10)
        .map(|i| link(&format!("L{i}"), &format!("N{}", i - 1), &format!("N{i}")))
        .collect();
    links.push(link("LR", "R", "N6"));
    links.push(link("LS", "N6", "S"));
    let graph = RouteGraph::from_nodes_and_links(nodes, &links);
    let (into, past) = (Uuid::new_v4(), Uuid::new_v4());
    let (into_task, past_task) = (Uuid::new_v4(), Uuid::new_v4());
    let past_route = ["R", "N6"].map(str::to_owned).to_vec();
    let past_at = || {
        let mut at = releasing(past, 6.0, 1, past_task);
        at.position = (6.0, -6.0);
        at
    };
    let core_with_both = || {
        let mut core = core_on_line(&graph, vec![square_zone("Z", 3.5, 5.5)]);
        hold_release(&mut core, into, into_task, line_route(10), 1);
        hold_release(&mut core, past, past_task, past_route.clone(), 0);
        core
    };

    // Held short of `N6` the tick before, `past` has waited longer and is
    // taken first.
    let mut core = core_with_both();
    core.node_waits.insert(
        past,
        NodeWait {
            node: "N6".to_owned(),
            holders: Vec::new(),
            kind: WaitKind::Node,
        },
    );
    let verdicts = core.gate_traffic(&[past_at(), releasing(into, 0.5, 1, into_task)]);
    assert_eq!(released(&verdicts, past), [(1, 1)], "onto N6");
    assert_eq!(released(&verdicts, into), [(1, 3)], "short of the zone");
    assert!(!core.last_grant.contains_key(&into), "not granted the zone");
    let wait = core.node_waits.get(&into).expect("kept with its way out");
    assert_eq!(wait.node, "N6");
    assert_eq!(wait.holders, [past]);

    let mut core = core_with_both();
    let verdicts = core.gate_traffic(&[releasing(into, 0.5, 1, into_task), past_at()]);
    assert_eq!(released(&verdicts, into), [(1, 7)], "through, past N6");
    assert!(released(&verdicts, past).is_empty(), "{verdicts:?}");
    let wait = core.node_waits.get(&past).expect("kept with the node");
    assert_eq!(wait.node, "N6");
    assert_eq!(wait.holders, [into]);
}

/// A line `N0` to `N9`, and a link from `B` merging into it at `N4`.
fn merging_line() -> RouteGraph {
    let mut nodes: Vec<RouteNode> = (0..10)
        .map(|i| node(&format!("N{i}"), f64::from(i), 0.0))
        .collect();
    nodes.push(node("B", 4.0, -6.0));
    let mut links: Vec<RouteLink> = (1..10)
        .map(|i| link(&format!("L{i}"), &format!("N{}", i - 1), &format!("N{i}")))
        .collect();
    links.push(link("LB", "B", "N4"));
    RouteGraph::from_nodes_and_links(nodes, &links)
}

/// A robot held short of `N4`, standing at `N3`, and one held short of it
/// at `B` after it, while a robot stands on `N4`: the first keeps its place
/// through a tick it is not judged waiting, as when its report lags, and
/// takes `N4` first once the robot standing there has gone. See ADR-103.
#[test]
fn a_robot_keeps_its_place_for_a_node_through_a_tick_it_is_not_judged_waiting() {
    let graph = merging_line();
    let (held, coming, standing) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    let (held_task, coming_task) = (Uuid::new_v4(), Uuid::new_v4());
    let mut core = core_on_line(&graph, Vec::new());
    hold_release(&mut core, held, held_task, line_route(10), 3);
    let coming_route = ["B", "N4", "N5"].map(str::to_owned).to_vec();
    hold_release(&mut core, coming, coming_task, coming_route, 0);
    let coming_at = || {
        let mut at = releasing(coming, 4.0, 1, coming_task);
        at.position = (4.0, -6.0);
        at
    };
    let tick = |core: &mut FleetCore, standing_at: (f64, f64)| {
        core.gate_traffic(&[
            coming_at(),
            releasing(held, 3.0, 4, held_task),
            input(standing, standing_at.0, standing_at.1, true),
        ])
    };
    core.node_waits.insert(
        held,
        NodeWait {
            node: "N4".to_owned(),
            holders: vec![standing],
            kind: WaitKind::Node,
        },
    );
    tick(&mut core, (4.0, 0.0));
    core.node_waits.remove(&held);
    tick(&mut core, (4.0, 0.0));
    let verdicts = tick(&mut core, (20.0, 20.0));
    assert!(!released(&verdicts, held).is_empty(), "{verdicts:?}");
    assert!(released(&verdicts, coming).is_empty(), "{verdicts:?}");
}

/// A robot held short of a merging node `N4` the tick before is taken
/// before one coming to it from `B`, whatever order they come in: taken in
/// that order alone, the one from `B` would take the node first, and one
/// that meets a steady stream there would wait as long as it lasts. With no
/// wait before, they are taken as they come. See ADR-103.
#[test]
fn a_robot_held_short_of_a_merging_node_takes_it_before_one_coming_to_it() {
    let graph = merging_line();
    let (held, coming) = (Uuid::new_v4(), Uuid::new_v4());
    let (held_task, coming_task) = (Uuid::new_v4(), Uuid::new_v4());
    let coming_at = || {
        let mut at = releasing(coming, 4.0, 1, coming_task);
        at.position = (4.0, -6.0);
        at
    };
    let core_with_both = || {
        let mut core = core_on_line(&graph, Vec::new());
        hold_release(&mut core, held, held_task, line_route(10), 3);
        let coming_route = ["B", "N4"].map(str::to_owned).to_vec();
        hold_release(&mut core, coming, coming_task, coming_route, 0);
        core
    };

    let mut core = core_with_both();
    let verdicts = core.gate_traffic(&[coming_at(), releasing(held, 3.0, 4, held_task)]);
    assert_eq!(released(&verdicts, coming), [(1, 1)], "as they come");
    assert!(released(&verdicts, held).is_empty(), "{verdicts:?}");

    let mut core = core_with_both();
    core.node_waits.insert(
        held,
        NodeWait {
            node: "N4".to_owned(),
            holders: Vec::new(),
            kind: WaitKind::Node,
        },
    );
    let verdicts = core.gate_traffic(&[coming_at(), releasing(held, 3.0, 4, held_task)]);
    assert!(!released(&verdicts, held).is_empty(), "{verdicts:?}");
    assert!(released(&verdicts, coming).is_empty(), "{verdicts:?}");
    let wait = core.node_waits.get(&coming).expect("held short of N4");
    assert_eq!(wait.node, "N4");
    assert_eq!(wait.holders, [held]);
}

/// A route that first touches a zone at a node on its edge leaves the zone
/// past the nodes inside, not at that node: a robot is not let in while
/// another holds the node it truly leaves by, so it never waits inside.
#[test]
fn a_zone_entered_at_a_node_on_its_edge_is_left_past_its_inner_nodes() {
    let nodes: Vec<RouteNode> = (0..10)
        .map(|i| node(&format!("N{i}"), f64::from(i), 0.0))
        .collect();
    let links: Vec<RouteLink> = (1..10)
        .map(|i| link(&format!("L{i}"), &format!("N{i}"), &format!("N{}", i - 1)))
        .collect();
    let graph = RouteGraph::from_nodes_and_links(nodes, &links);
    // N6 lies on the zone's far edge, which reads as outside it.
    let mut core = core_on_line(&graph, vec![square_zone("Z", 3.0, 6.0)]);
    let route: Vec<String> = (0..10).rev().map(|i| format!("N{i}")).collect();
    let (robot, idle, task) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    hold_release(&mut core, robot, task, route, 1);
    let verdicts =
        core.gate_traffic(&[releasing(robot, 8.5, 1, task), input(idle, 2.0, 0.0, true)]);
    assert_eq!(
        released(&verdicts, robot),
        [(1, 2)],
        "short of the zone at N7"
    );
    let wait = core.node_waits.get(&robot).expect("kept with the node");
    assert_eq!(wait.node, "N2", "the way out");
    assert_eq!(wait.holders, [idle]);
}

/// A lane a robot drives one way is let go the same way only: a robot
/// behind follows it in, one coming the other way is held short of the
/// node the lane starts at, and kept with it for the stall alarm.
#[test]
fn a_lane_is_driven_one_way_at_a_time() {
    let graph = lane_graph();
    let mut core = core_on_line(&graph, Vec::new());
    let (a, b, c) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    let (a_task, b_task, c_task) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    let ahead: Vec<String> = (2..13).map(|i| format!("N{i}")).collect();
    let back: Vec<String> = std::iter::once("S".to_owned())
        .chain((0..13).rev().map(|i| format!("N{i}")))
        .collect();
    hold_release(&mut core, a, a_task, ahead, 1);
    hold_release(&mut core, b, b_task, back, 0);
    hold_release(
        &mut core,
        c,
        c_task,
        (0..13).map(|i| format!("N{i}")).collect(),
        0,
    );
    let mut b_at = handed_over(input(b, 12.0, -1.0, false), CONTRACT_VERSION, &[]);
    b_at.route_next = Some(1);
    b_at.reported_executing = Some(b_task);

    let verdicts = core.gate_traffic(&[
        b_at,
        releasing(a, 2.5, 1, a_task),
        releasing(c, 0.0, 1, c_task),
    ]);
    assert!(released(&verdicts, b).is_empty(), "{verdicts:?}");
    assert_eq!(released(&verdicts, a), [(1, 7)]);
    assert_eq!(released(&verdicts, c), [(1, 1)], "behind a, the same way");
    let wait = core.node_waits.get(&b).expect("kept with the lane");
    assert!(wait.kind.lane());
    assert_eq!(wait.node, "N12");
    assert!(wait.holders.contains(&a));
}

/// A robot let drive no further than the node before a switched-off link
/// brakes to stop there: within its stopping way of that node it is not
/// taken to drive on over the link, so its passing is not noted, and its
/// work is cancelled once it stands there.
#[test]
fn a_robot_braking_to_where_its_release_ends_is_not_noted_passing_a_switched_off_link() {
    let mut core = detour_core();
    let robot = Uuid::new_v4();
    let start = handed_over(input(robot, 0.0, 0.0, true), CONTRACT_VERSION, &[]);
    let task = driving_to_c(&mut core, robot, &start);
    core.releases.get_mut(&robot).expect("released").until = 2;
    core.set_overrides(Overrides::from_wire([("link", "BC", false)]));
    core.take_events();

    // Heading for B, 0.5 m short of it at 0.7 m/s: inside its stopping way.
    let braking = RobotInput {
        route_next: Some(2),
        reported_executing: Some(task),
        drive: crate::drive_shadow::DriveNow {
            speed: 0.7,
            decel: Some(0.5),
            ..crate::drive_shadow::DriveNow::default()
        },
        ..handed_over(input(robot, 19.5, 0.0, false), CONTRACT_VERSION, &[])
    };
    let decision = core.begin_tick(std::slice::from_ref(&braking));
    assert!(!cancels(&decision, robot), "{:?}", decision.interrupts);
    core.finish_tick();
    assert!(
        !core.take_events().iter().any(|e| matches!(
            e,
            ProbeEvent::AlarmRaised { alarm_code, .. } if alarm_code == SWITCHED_OFF_PASSED_CODE
        )),
        "it stops at B and never drives onto B → C"
    );

    let standing = RobotInput {
        route_next: Some(3),
        reported_executing: Some(task),
        ..handed_over(input(robot, 20.0, 0.0, false), CONTRACT_VERSION, &[])
    };
    let decision = core.begin_tick(std::slice::from_ref(&standing));
    assert!(cancels(&decision, robot), "{:?}", decision.interrupts);
}

/// A robot holding a move that stands past the limit raises the stall alarm,
/// and lowers it once it moves. Jitter is no progress; a turn on the spot is.
#[test]
fn a_robot_holding_a_move_that_stands_past_the_limit_is_alarmed() {
    let (mut core, robot) = stall_core();
    let limit = ticks_in_limit();
    let standing = input(robot, 1.0, 0.0, false);

    stall_ticks(&mut core, std::slice::from_ref(&standing), limit - 1);
    assert!(
        !alarm_on(&core, DRIVE_STALLED_CODE, robot),
        "inside the limit"
    );
    stall_ticks(&mut core, std::slice::from_ref(&standing), 2);
    assert!(alarm_on(&core, DRIVE_STALLED_CODE, robot), "past the limit");
    let alarm = core
        .active_alarms()
        .find(|a| a.code.as_str() == DRIVE_STALLED_CODE)
        .expect("the alarm");
    assert_eq!(alarm.grade, AlarmGrade::Warning);
    assert_eq!(alarm.params.get("limit_s").map(String::as_str), Some("1"));
    assert!(!alarm.params.contains_key("variant"), "{:?}", alarm.params);

    let jitter = input(robot, 1.01, 0.0, false);
    stall_ticks(&mut core, std::slice::from_ref(&jitter), 1);
    assert!(
        alarm_on(&core, DRIVE_STALLED_CODE, robot),
        "a centimetre is jitter"
    );
    let moved = input(robot, 1.05, 0.0, false);
    stall_ticks(&mut core, std::slice::from_ref(&moved), 1);
    assert!(!alarm_on(&core, DRIVE_STALLED_CODE, robot), "it moved");

    stall_ticks(&mut core, std::slice::from_ref(&moved), limit + 1);
    assert!(alarm_on(&core, DRIVE_STALLED_CODE, robot), "stands again");
    let turned = RobotInput {
        theta: 0.05,
        ..moved
    };
    stall_ticks(&mut core, &[turned], 1);
    assert!(
        !alarm_on(&core, DRIVE_STALLED_CODE, robot),
        "turning is driving"
    );
}

/// No stall is counted while the robot works at a place, is faulted, raises
/// an alarm that refuses work or is silent; once that ends, the count starts
/// afresh. A route that ends lowers the alarm.
#[test]
fn a_stop_something_else_names_is_not_counted() {
    let limit = ticks_in_limit();
    let refusing = ReportedAlarm {
        code: "brake_fault".to_owned(),
        grade: WireAlarmGrade::Critical,
        message: String::new(),
        recovery: WireAlarmRecovery::Manual,
        blocks_work: Some(true),
        category: None,
        params: std::collections::BTreeMap::new(),
    };
    let excluded: [fn(RobotInput, &ReportedAlarm) -> RobotInput; 4] = [
        |i, _| RobotInput {
            run_state: RobotRunState::Working,
            ..i
        },
        |i, _| RobotInput {
            reported_fault: RobotFaultState::Fault,
            ..i
        },
        |i, alarm| RobotInput {
            reported_alarms: vec![alarm.clone()],
            ..i
        },
        |i, _| RobotInput { silent: true, ..i },
    ];
    for (k, exclude) in excluded.into_iter().enumerate() {
        let (mut core, robot) = stall_core();
        let standing = input(robot, 1.0, 0.0, false);
        let held = exclude(standing.clone(), &refusing);
        stall_ticks(&mut core, &[held], limit * 3);
        assert!(!alarm_on(&core, DRIVE_STALLED_CODE, robot), "case {k}");
        stall_ticks(&mut core, std::slice::from_ref(&standing), limit - 1);
        assert!(
            !alarm_on(&core, DRIVE_STALLED_CODE, robot),
            "case {k} counts afresh"
        );
    }

    let (mut core, robot) = stall_core();
    let standing = input(robot, 1.0, 0.0, false);
    stall_ticks(&mut core, std::slice::from_ref(&standing), limit + 1);
    assert!(alarm_on(&core, DRIVE_STALLED_CODE, robot));
    core.clear_route(robot);
    stall_ticks(&mut core, std::slice::from_ref(&standing), 1);
    assert!(
        !alarm_on(&core, DRIVE_STALLED_CODE, robot),
        "the move ended"
    );
}

/// A wait traffic holds a robot in is counted, and the alarm names the zone
/// it waits for and the robot standing in it.
#[test]
fn a_robot_traffic_holds_past_the_limit_is_alarmed_with_what_holds_it() {
    let (mut core, robot) = stall_core();
    let holder = Uuid::new_v4();
    let inputs = [
        input(robot, 3.0, 0.0, false),
        with_serial(input(holder, 5.0, 0.0, true), "AMR-2"),
    ];
    stall_ticks(&mut core, &inputs, ticks_in_limit() + 1);
    assert!(core.paused.contains(&robot), "traffic holds it");
    let alarm = core
        .active_alarms()
        .find(|a| a.code.as_str() == DRIVE_STALLED_CODE)
        .expect("the alarm");
    assert_eq!(alarm.source, robot.to_string());
    assert_eq!(
        alarm.params.get("variant").map(String::as_str),
        Some("traffic")
    );
    assert_eq!(alarm.params.get("zones").map(String::as_str), Some("Z"));
    assert_eq!(
        alarm.params.get("holders").map(String::as_str),
        Some("AMR-2")
    );
}

/// Held for a zone no one stands in but another robot was let into, a
/// robot's stall alarm names that robot, so a deadlock's waits can be
/// followed through it.
#[test]
fn a_robot_held_for_a_zone_another_was_let_into_names_that_robot() {
    let (mut core, robot) = stall_core();
    let let_in = Uuid::new_v4();
    core.take_route(
        let_in,
        Uuid::new_v4(),
        vec!["A".into(), "B".into()],
        (0.0, 0.0),
    );
    // First asked, first let in; neither moves.
    let inputs = [
        with_serial(input(let_in, 3.0, 0.0, false), "AMR-2"),
        input(robot, 3.0, 0.0, false),
    ];
    stall_ticks(&mut core, &inputs, ticks_in_limit() + 1);
    assert!(core.paused.contains(&robot), "traffic holds it");
    assert!(!core.paused.contains(&let_in), "the other was let in");
    let alarm = core
        .active_alarms()
        .find(|a| a.code.as_str() == DRIVE_STALLED_CODE && a.source == robot.to_string())
        .expect("the alarm");
    assert_eq!(
        alarm.params.get("variant").map(String::as_str),
        Some("traffic_reserved")
    );
    assert_eq!(alarm.params.get("zones").map(String::as_str), Some("Z"));
    assert_eq!(
        alarm.params.get("holders").map(String::as_str),
        Some("AMR-2")
    );
}

/// The limit set is the one judged by, and a new task starts the count
/// again.
#[test]
fn the_stall_limit_set_is_judged_by_and_a_new_task_counts_afresh() {
    let (mut core, robot) = stall_core();
    let limit = ticks_in_limit();
    core.set_drive_stall_timeout_ms(2_000);
    let standing = input(robot, 1.0, 0.0, false);
    stall_ticks(&mut core, std::slice::from_ref(&standing), limit + 1);
    assert!(
        !alarm_on(&core, DRIVE_STALLED_CODE, robot),
        "under two seconds"
    );
    stall_ticks(&mut core, std::slice::from_ref(&standing), limit);
    assert!(
        alarm_on(&core, DRIVE_STALLED_CODE, robot),
        "past two seconds"
    );

    core.take_route(
        robot,
        Uuid::new_v4(),
        vec!["A".into(), "B".into()],
        (1.0, 0.0),
    );
    stall_ticks(&mut core, std::slice::from_ref(&standing), 1);
    assert!(!alarm_on(&core, DRIVE_STALLED_CODE, robot), "a new task");
}

/// A door a robot left open stands as the door's alarm, once however many
/// ticks repeat the report, through the end of the task that left it; the
/// next task through the door that ends without such a report clears it.
#[test]
fn a_door_left_open_stands_against_the_door_until_a_robot_closes_it() {
    let mut core = FleetCore::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(door_graph())),
        Box::new(BasicTrafficManager::new()),
    );
    core.install_world(door_world("RF"));
    let robot_id = Uuid::new_v4();
    let door_robot = |x: f64| {
        let mut robot = input(robot_id, x, 0.0, true);
        robot.capabilities.add(capability::PIO_RF);
        let mut robot = announcing(robot, "b1");
        robot.handover.announce.as_mut().unwrap().contract_version = CONTRACT_VERSION;
        robot.handover.announce.as_mut().unwrap().capabilities = vec![capability::PIO_RF.into()];
        robot
    };
    let standing = |core: &FleetCore| {
        core.active_alarms()
            .filter(|a| a.code.as_str() == DOOR_LEFT_OPEN_CODE && a.source == "DOOR-1")
            .count()
    };
    let drive = |core: &mut FleetCore, to: &str, x: f64| {
        let (mission, task) = nav_mission_to(to);
        core.submit_mission(mission).unwrap();
        let tick = core.begin_tick(&[door_robot(x)]);
        assert!(
            tick.dispatches
                .iter()
                .any(|d| d.task_uuid == task && !d.spec.doors.is_empty())
        );
        core.confirm_dispatch(task, robot_id);
        core.finish_tick();
        task
    };

    let first = drive(&mut core, "B", 0.0);
    let mut past = door_robot(14.0);
    past.doors_left_open = vec![probe_fleet_interface::DoorLeftOpen {
        task_id: first,
        equipment_id: "DOOR-1".to_owned(),
        stage: 5,
    }];
    for _ in 0..2 {
        core.begin_tick(std::slice::from_ref(&past));
        core.finish_tick();
    }
    assert_eq!(standing(&core), 1);
    let raised = core
        .event_log()
        .events()
        .iter()
        .filter(|e| {
            matches!(e, ProbeEvent::AlarmRaised { alarm_code, .. }
                if alarm_code == DOOR_LEFT_OPEN_CODE)
        })
        .count();
    assert_eq!(raised, 1, "a repeated report is taken once");

    let mut arrived = door_robot(22.0);
    arrived.task_events.push(RobotTaskEvent::TaskCompleted {
        robot_id,
        task_id: first,
    });
    core.begin_tick(&[arrived]);
    core.finish_tick();
    assert_eq!(
        standing(&core),
        1,
        "the robot that left it open closed nothing"
    );

    let second = drive(&mut core, "A", 22.0);
    let mut back = door_robot(0.0);
    back.task_events.push(RobotTaskEvent::TaskCompleted {
        robot_id,
        task_id: second,
    });
    core.begin_tick(&[back]);
    core.finish_tick();
    assert_eq!(standing(&core), 0, "the next robot through closed it");
    assert!(cleared(&core, DOOR_LEFT_OPEN_CODE));
}

/// A door left open stays so across a restart: its alarm stands again in
/// the new process, the robot's repeated report of it is not taken twice,
/// and a person who sees it closed clears it there.
#[test]
fn a_door_left_open_stays_left_open_across_a_restart() {
    let fresh = || {
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(door_graph())),
            Box::new(BasicTrafficManager::new()),
        );
        core.install_world(door_world("RF"));
        core
    };
    let standing = |core: &FleetCore| {
        core.active_alarms()
            .filter(|a| a.code.as_str() == DOOR_LEFT_OPEN_CODE && a.source == "DOOR-1")
            .count()
    };
    let robot_id = Uuid::new_v4();
    let mut robot = input(robot_id, 14.0, 0.0, true);
    robot.doors_left_open = vec![probe_fleet_interface::DoorLeftOpen {
        task_id: Uuid::new_v4(),
        equipment_id: "DOOR-1".to_owned(),
        stage: 5,
    }];
    let mut before = fresh();
    before.begin_tick(std::slice::from_ref(&robot));
    before.finish_tick();
    assert_eq!(standing(&before), 1);

    let mut core = fresh();
    core.restore(through_the_ledger(&before, &[]));
    assert_eq!(standing(&core), 1, "it stands again");
    core.begin_tick(std::slice::from_ref(&robot));
    core.finish_tick();
    let raised = core
        .event_log()
        .events()
        .iter()
        .filter(|e| {
            matches!(e, ProbeEvent::AlarmRaised { alarm_code, .. }
                if alarm_code == DOOR_LEFT_OPEN_CODE)
        })
        .count();
    assert_eq!(raised, 1, "the repeated report is taken once");
    assert_eq!(core.confirm_door_closed("DOOR-1"), Ok(()));
    assert_eq!(standing(&core), 0);
}

/// A robot keeps its turn at a zone while what lies behind the zone changes what
/// it asks for with it; waiting for another zone first, it waits anew.
#[test]
fn a_turn_at_a_zone_outlives_the_zones_behind_it() {
    use super::super::{ReleaseStep, TrafficTurn};
    let (first, second) = (Uuid::new_v4(), Uuid::new_v4());
    let turn = |robot: Uuid, zones: &[&str]| {
        TrafficTurn::Release(ReleaseStep {
            robot,
            stays: false,
            held: Vec::new(),
            window: 3,
            row: false,
            first: Some((0, zones.iter().map(|z| (*z).to_owned()).collect())),
            exit: 3,
            beyond: None,
        })
    };
    let mut core = core_with_world();
    let mut order = |turns: Vec<TrafficTurn>| -> Vec<Uuid> {
        core.by_wait(turns, &HashMap::new())
            .iter()
            .map(TrafficTurn::robot)
            .collect()
    };
    order(vec![turn(first, &["Z1"])]);
    // On one link the zones are listed as the world lists them, not as met.
    for zones in [&["Z1", "Z2"][..], &["Z2", "Z1"], &["Z1"]] {
        assert_eq!(
            order(vec![turn(second, &["Z1"]), turn(first, zones)]),
            [first, second]
        );
    }
    assert_eq!(
        order(vec![turn(second, &["Z1"]), turn(first, &["Z2"])]),
        [second, first]
    );
    // The bundle of the tick before is what counts: a zone let go of and asked
    // for again is waited for anew, and one that joined the bundle is not.
    order(vec![turn(first, &["Z1", "Z2"])]);
    order(vec![turn(first, &["Z2"]), turn(second, &["Z1"])]);
    assert_eq!(
        order(vec![turn(first, &["Z1"]), turn(second, &["Z1"])]),
        [second, first]
    );
    order(vec![turn(first, &["Z1"])]);
    order(vec![turn(first, &["Z1", "Z2"]), turn(second, &["Z2"])]);
    assert_eq!(
        order(vec![turn(second, &["Z2"]), turn(first, &["Z2"])]),
        [first, second]
    );
}

/// A robot standing on the link `A` → `B`, off every node and facing `B`, that
/// joins links or not, and another standing at `other_at`, out of service:
/// `A` → `B` → `C`, and `D` → `B`, with `zones`.
pub(in super::super) fn mid_link(
    joins: bool,
    other_at: (f64, f64),
    zones: Vec<Zone>,
) -> (FleetCore, [RobotInput; 2]) {
    let graph = RouteGraph::from_nodes_and_links(
        vec![
            node("A", 0.0, 0.0),
            node("B", 10.0, 0.0),
            node("C", 20.0, 0.0),
            node("D", 10.0, 4.0),
        ],
        &[
            link("AB", "A", "B"),
            link("BC", "B", "C"),
            link("DB", "D", "B"),
        ],
    );
    let core = core_on_line(&graph, zones);
    let mut on_link = announcing_drive(input(Uuid::new_v4(), 5.0, 0.0, true), false);
    if let Some(drive) = on_link
        .handover
        .announce
        .as_mut()
        .and_then(|a| a.drive.as_mut())
    {
        drive.joins_links = joins;
    }
    let other = handed_over(
        input(Uuid::new_v4(), other_at.0, other_at.1, false),
        CONTRACT_VERSION,
        &[],
    );
    (core, [on_link, other])
}

/// A robot sent on from the middle of a link that is no link of its route keeps others off
/// the nodes beside the rest of that link, and off none it has passed. The lane it is on is
/// not entered against it either, past the node it leaves it by.
#[test]
fn a_robot_sent_from_mid_link_holds_the_nodes_beside_the_rest_of_it() {
    let graph = RouteGraph::from_nodes_and_links(
        vec![
            node("A", 0.0, 0.0),
            node("B", 30.0, 0.0),
            node("C", 50.0, 0.0),
            node("D", 30.0, 20.0),
            node("P", 4.0, 1.4),
            node("P+", 4.0, 20.0),
            node("Q", 16.0, 1.4),
            node("Q+", 16.0, 20.0),
        ],
        &[
            two_way("AB", "A", "B"),
            two_way("BC", "B", "C"),
            two_way("BD", "B", "D"),
            two_way("PP", "P", "P+"),
            two_way("QQ", "Q", "Q+"),
        ]
        .concat(),
    );
    let mut core = core_on_line(&graph, Vec::new());
    let (robot, task, other) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    let on_way = |x: f64| {
        let at = announcing_drive(input(robot, x, 0.0, false), false);
        [
            carrier(RobotInput {
                reported_executing: Some(task),
                ..at
            }),
            carrier(input(other, 50.0, 0.0, false)),
        ]
    };
    let route = ["B", "C"].map(str::to_owned).to_vec();
    core.take_route(robot, task, route, (8.0, 0.0));
    core.releases.insert(
        robot,
        RouteRelease {
            task,
            attempt: 0,
            until: 1,
            revision: 0,
            floor: 0,
            doors: Vec::new(),
            short_since: None,
            route_hash: String::new(),
        },
    );
    for (x, beside) in [(8.0, true), (16.0, true), (22.0, false)] {
        for said in [None, Some(0)] {
            let mut inputs = on_way(x);
            inputs[0].route_next = said;
            let holds = core.holds_of_others(other, &inputs);
            let case = format!("at {x}, says {said:?}");
            assert!(holds.holders_of("P", other).is_empty(), "{case}");
            assert_eq!(!holds.holders_of("Q", other).is_empty(), beside, "{case}");
            let world = core.world.as_ref().expect("a world");
            let against = ["D", "B", "A"].map(str::to_owned);
            let held = holds.first_held(&against, 0, 2, other, world);
            assert_eq!(held.map(|held| held.holders), Some(vec![robot]), "{case}");
        }
    }
}

/// A robot is at a node that was switched off under it all the same: it stands there and not
/// on a link, and turning there it faces along none of the links drawn. So is one not
/// believed at the node it says it is at.
#[test]
fn a_robot_at_a_switched_off_node_stands_at_it() {
    for off in [false, true] {
        let mut core = core_with_world();
        if off {
            core.set_overrides(Overrides::from_wire([("node", "M", false)]));
        }
        let robot = Uuid::new_v4();
        let mut at = input(robot, 10.0, 0.0, true);
        assert!(!core.only_stands_on_a_link(&at), "switched off: {off}");
        let stood_on = core.nodes_stood_on(std::slice::from_ref(&at));
        assert!(stood_on.contains("M"), "switched off: {off}");
        let world = core.world.as_ref().expect("a world");
        assert!(!world.turning_on_a_node(&at), "switched off: {off}");
        at.theta = 2.0;
        assert!(world.turning_on_a_node(&at), "switched off: {off}");

        at.localized = false;
        at.last_place = Some((0.0, 0.0));
        at.placing.unsure = Some((10.0, 0.0));
        let stood_on = core.nodes_stood_on(&[at]);
        assert!(stood_on.contains("A") && stood_on.contains("M"), "{off}");
    }
}

/// Work for a robot standing on a link goes out only once the zones on the way
/// to the link's end are free: no release holds it short of that node.
#[test]
fn a_robot_on_a_link_is_not_sent_on_into_a_zone_another_stands_in() {
    for joins in [true, false] {
        let (mut core, mut robots) =
            mid_link(joins, (10.0, 4.0), vec![square_zone("Z", 8.0, 12.0)]);
        let (mission, _) = nav_mission_to("C");
        core.submit_mission(mission).unwrap();
        for _ in 0..3 {
            let held = core.begin_tick(&robots);
            assert!(held.dispatches.is_empty(), "joins {joins}: {held:?}");
            core.finish_tick();
        }
        robots[1].position = (30.0, 4.0);
        let sent = core.begin_tick(&robots);
        assert_eq!(sent.dispatches.len(), 1, "joins {joins}: {sent:?}");
    }
}

/// [`a_robot_on_a_link_is_not_sent_on_into_a_zone_another_stands_in`] with the
/// other robot standing at the link's end.
#[test]
fn a_robot_on_a_link_is_not_sent_on_onto_a_node_another_stands_at() {
    for joins in [true, false] {
        let (mut core, mut robots) = mid_link(joins, (10.0, 0.0), Vec::new());
        let (mission, _) = nav_mission_to("C");
        core.submit_mission(mission).unwrap();
        for _ in 0..3 {
            let held = core.begin_tick(&robots);
            assert!(held.dispatches.is_empty(), "joins {joins}: {held:?}");
            core.finish_tick();
        }
        robots[1].position = (30.0, 0.0);
        let sent = core.begin_tick(&robots);
        assert_eq!(sent.dispatches.len(), 1, "joins {joins}: {sent:?}");
    }
}

/// A robot whose work waits for the way off its link says so once the stall
/// limit has passed, naming the robot at the link's end.
#[test]
fn a_robot_that_cannot_set_off_along_its_link_stands_under_the_stall_alarm() {
    for (at, zones, variant) in [
        ((10.0, 0.0), Vec::new(), "traffic_node"),
        ((10.0, 4.0), vec![square_zone("Z", 8.0, 12.0)], "traffic"),
    ] {
        let (mut core, mut robots) = mid_link(true, at, zones);
        robots[1].serial_number = Some("OTHER".to_owned());
        let (mission, _) = nav_mission_to("C");
        core.submit_mission(mission).unwrap();
        core.drive_stall_timeout_ms = 1_000;
        for _ in 0..ticks_in_limit() + 2 {
            core.begin_tick(&robots);
            core.finish_tick();
        }
        let alarm = standing(&core, DRIVE_STALLED_CODE, robots[0].robot_id)
            .unwrap_or_else(|| panic!("{variant}: no stall alarm"));
        assert_eq!(alarm.params["variant"], variant);
        assert_eq!(alarm.params["holders"], "OTHER");
    }
}

/// An idle robot standing at the end of the link a robot is to set off along is
/// moved aside, and the robot sent on once it has gone.
#[test]
fn an_idle_robot_at_the_end_of_the_link_a_robot_sets_off_along_is_moved_aside() {
    let (mut core, mut robots) = mid_link(true, (10.0, 0.0), Vec::new());
    core.site.work_done = WorkDone::Stay;
    robots[1].available = true;
    robots[1].capabilities = probe_fleet_interface::Capabilities::default();
    let (mission, task) = nav_mission_to("B");
    core.submit_mission(mission).unwrap();
    let moved = (0..4).any(|_| {
        let d = core.begin_tick(&robots);
        core.finish_tick();
        assert!(
            !d.dispatches.iter().any(|sent| sent.task_uuid == task),
            "{d:?}"
        );
        d.dispatches
            .iter()
            .any(|sent| sent.robot_id == robots[1].robot_id)
    });
    assert!(moved, "the idle robot is moved aside");
}

/// Two robots stopped on two links that end at one node do not keep each other
/// from setting off: one goes, and the other waits for it.
#[test]
fn of_two_robots_stopped_on_links_to_one_node_one_sets_off() {
    let (mut core, mut robots) = mid_link(true, (10.0, 2.0), Vec::new());
    robots[1] = RobotInput {
        robot_id: robots[1].robot_id,
        position: (10.0, 2.0),
        theta: -std::f64::consts::FRAC_PI_2,
        ..robots[0].clone()
    };
    for target in ["C", "B"] {
        let (mission, _) = nav_mission_to(target);
        core.submit_mission(mission).unwrap();
    }
    let sent = core.begin_tick(&robots);
    core.finish_tick();
    assert_eq!(sent.dispatches.len(), 1, "one sets off: {sent:?}");
}

/// A robot waiting to set off along its link for `B`, and one at `B` whose work
/// drives back along that link, wait for each other: the one with a route gives
/// way.
#[test]
fn a_robot_waiting_to_set_off_and_one_waiting_for_it_are_a_ring_that_gives_way() {
    let graph = RouteGraph::from_nodes_and_links(
        vec![
            node("A", 0.0, 0.0),
            node("B", 10.0, 0.0),
            node("C", 20.0, 0.0),
            node("W", 10.0, 6.0),
        ],
        &[
            two_way("AB", "A", "B"),
            two_way("BC", "B", "C"),
            two_way("BW", "B", "W"),
        ]
        .concat(),
    );
    let mut core = core_on_line(&graph, Vec::new());
    let (setting_off, facing) = (Uuid::new_v4(), Uuid::new_v4());
    let (mission, back) = nav_mission_to("A");
    core.submit_mission(mission).unwrap();
    hold_release(&mut core, facing, back, vec!["B".into(), "A".into()], 0);
    core.confirm_dispatch(back, facing);
    let (mission, _) = nav_mission_to("C");
    core.submit_mission(mission).unwrap();
    let mut robots = [
        handed_over(input(setting_off, 5.0, 0.0, true), CONTRACT_VERSION, &[]),
        releasing_at(facing, (10.0, 0.0), 1, back),
    ];
    robots[1].release = Some(ReleaseHeld::dispatched(0));
    robots[1].run_state = RobotRunState::Navigating;
    let asked = (0..4).any(|_| {
        let d = core.begin_tick(&robots);
        core.finish_tick();
        assert!(
            d.dispatches.iter().all(|sent| sent.robot_id != setting_off),
            "not sent onto B while the other stands there: {d:?}"
        );
        cancels(&d, facing)
    });
    assert!(asked, "the robot at B gives way");
    assert_eq!(core.yield_cancels[&back].node, "W");
}

/// [`detour_core`] with a zone `Z` tagged `tag`, drawn switched off, over the
/// straight way from x `x0` to `x1`, and a robot that drives by releases sent
/// from `A` to `C` by `M` and `B`, with its task.
fn sent_through_a_zone_off(tag: ZoneTaxonomy, x0: f64, x1: f64) -> (FleetCore, Uuid, Uuid) {
    let graph = detour_core().world.as_ref().expect("a world").graph.clone();
    let zone = Zone {
        enabled: false,
        polygon: Polygon::new(vec![[x0, -1.0], [x1, -1.0], [x1, 1.0], [x0, 1.0]]),
        tags: vec![tag],
        ..square_zone("Z", 0.0, 0.0)
    };
    let mut core = core_on_line(&graph, vec![zone]);
    let robot = Uuid::new_v4();
    let start = handed_over(input(robot, 0.0, 0.0, true), CONTRACT_VERSION, &[]);
    let task = driving_to_c(&mut core, robot, &start);
    (core, robot, task)
}

/// `robot` on `task` at `x`, driving to the route node at `next`, let go to
/// `until`.
fn let_go_to(
    core: &mut FleetCore,
    (robot, task): (Uuid, Uuid),
    x: f64,
    next: usize,
    until: usize,
) -> RobotInput {
    core.releases.get_mut(&robot).expect("released").until = until;
    RobotInput {
        release: Some(ReleaseHeld::dispatched(u32::try_from(until).unwrap())),
        ..releasing_at(robot, (x, 0.0), next, task)
    }
}

/// A zone switched on that routes keep out of closes the way of a robot already
/// on a route through it as a link switched off does: the robot is let no further
/// than the node before it, is turned there, and its work goes out again round
/// the zone.
#[test]
fn a_zone_switched_on_ahead_of_a_robot_sends_its_work_round_it() {
    for tag in [ZoneTaxonomy::Safety, ZoneTaxonomy::Restricted] {
        let (mut core, robot, task) = sent_through_a_zone_off(tag, 22.0, 28.0);
        core.set_overrides(Overrides::from_wire([("zone", "Z", true)]));
        let on_the_way = let_go_to(&mut core, (robot, task), 5.0, 1, 1);
        let decision = core.begin_tick(&[on_the_way]);
        core.finish_tick();
        assert!(!cancels(&decision, robot), "{:?}", decision.interrupts);
        assert!(core.releases[&robot].until <= 2, "never into the zone");

        let at_b = let_go_to(&mut core, (robot, task), 20.0, 3, 2);
        let decision = core.begin_tick(&[at_b]);
        core.finish_tick();
        assert!(cancels(&decision, robot), "{:?}", decision.interrupts);
        let mut answer = handed_over(input(robot, 20.0, 0.0, true), CONTRACT_VERSION, &[]);
        let idle = answer.clone();
        answer.task_events = vec![RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: robot,
            task_id: task,
            error: probe_fleet_interface::CANCELLED.into(),
            handshake: None,
            attempt: 0,
        }];
        let again = [answer, idle].iter().find_map(|tick| {
            let decision = core.begin_tick(std::slice::from_ref(tick));
            core.finish_tick();
            let sent = decision
                .dispatches
                .into_iter()
                .find(|d| d.task_uuid == task);
            sent.map(|d| d.spec.route)
        });
        assert_eq!(again.expect("goes out again"), ["B", "M", "P", "C"]);
        let because = [
            ("variant", "zone"),
            ("from", "B"),
            ("to", "C"),
            ("zone", "Z"),
        ];
        assert_eq!(
            noted(&core, ROUTE_CHANGED_CODE, robot),
            [alarm_params(because.map(|(k, v)| (k, v.to_owned())))]
        );
    }
}

/// A robot is not turned off a route a zone in force lets it drive: one whose
/// work lies in a restricted zone, one that stands in the zone and drives out of
/// it, and one behind which the zone lies.
#[test]
fn a_zone_switched_on_that_lets_the_route_through_turns_no_robot() {
    let cases = [
        (
            ZoneTaxonomy::Restricted,
            22.0,
            32.0,
            20.0,
            3,
            "its work is in it",
        ),
        (
            ZoneTaxonomy::Restricted,
            12.0,
            28.0,
            20.0,
            3,
            "it stands in it",
        ),
        (
            ZoneTaxonomy::Safety,
            12.0,
            28.0,
            20.0,
            3,
            "it drives out of it",
        ),
        (ZoneTaxonomy::Safety, 2.0, 8.0, 20.0, 3, "it is behind"),
    ];
    for (tag, x0, x1, x, next, why) in cases {
        let (mut core, robot, task) = sent_through_a_zone_off(tag, x0, x1);
        core.set_overrides(Overrides::from_wire([("zone", "Z", true)]));
        let at_b = let_go_to(&mut core, (robot, task), x, next, 2);
        for _ in 0..3 {
            let decision = core.begin_tick(std::slice::from_ref(&at_b));
            core.finish_tick();
            assert!(!cancels(&decision, robot), "{why}: {decision:?}");
        }
        assert_eq!(core.releases[&robot].until, 3, "{why}: let on");
    }
}

/// A robot on the way into a zone as it is switched on drives on, too near to
/// stop, and the timeline says which zone.
#[test]
fn a_robot_driving_into_a_zone_as_it_is_switched_on_is_noted() {
    let (mut core, robot, task) = sent_through_a_zone_off(ZoneTaxonomy::Safety, 22.0, 28.0);
    core.set_overrides(Overrides::from_wire([("zone", "Z", true)]));
    core.take_events();
    let mut on_it = let_go_to(&mut core, (robot, task), 21.0, 3, 3);
    on_it.drive.speed = 1.0;
    let decision = core.begin_tick(&[on_it]);
    core.finish_tick();
    assert!(!cancels(&decision, robot), "{:?}", decision.interrupts);
    let zones: Vec<_> = core
        .take_events()
        .into_iter()
        .filter_map(|e| match e {
            ProbeEvent::AlarmRaised {
                alarm_code, params, ..
            } if alarm_code == SWITCHED_OFF_PASSED_CODE => params.get("zone").cloned(),
            _ => None,
        })
        .collect();
    assert_eq!(zones, ["Z"]);
}

/// A move to a wait node a zone switched on closes is let go, and none goes out
/// without a route: the robot is sent to another.
#[test]
fn a_move_to_a_wait_node_a_zone_closes_goes_to_another() {
    let mut nodes: Vec<RouteNode> = detour_core()
        .world
        .as_ref()
        .expect("a world")
        .graph
        .nodes()
        .cloned()
        .collect();
    for node in nodes.iter_mut().filter(|n| n.id == "C" || n.id == "P") {
        node.service_point = true;
    }
    let links = [
        two_way("AM", "A", "M"),
        two_way("MB", "M", "B"),
        two_way("BC", "B", "C"),
        two_way("MP", "M", "P"),
    ]
    .concat();
    let zone = Zone {
        enabled: false,
        tags: vec![ZoneTaxonomy::Safety],
        ..square_zone("Z", 28.0, 32.0)
    };
    let mut core = core_on_line(&RouteGraph::from_nodes_and_links(nodes, &links), vec![zone]);
    let robot = Uuid::new_v4();
    let at_b = handed_over(input(robot, 20.0, 0.0, true), CONTRACT_VERSION, &[]);
    let sent = core.begin_tick(std::slice::from_ref(&at_b));
    core.finish_tick();
    assert_eq!(sent.dispatches[0].spec.route, ["B", "C"]);
    let task = sent.dispatches[0].task_uuid;
    core.confirm_dispatch(task, robot);
    core.set_overrides(Overrides::from_wire([("zone", "Z", true)]));
    let held = let_go_to(&mut core, (robot, task), 20.0, 1, 0);
    let decision = core.begin_tick(&[held]);
    core.finish_tick();
    assert!(cancels(&decision, robot), "{:?}", decision.interrupts);
    let mut answer = at_b.clone();
    answer.task_events = vec![RobotTaskEvent::TaskFailed {
        door: None,
        robot_id: robot,
        task_id: task,
        error: probe_fleet_interface::CANCELLED.into(),
        handshake: None,
        attempt: 0,
    }];
    let mut routes = Vec::new();
    for tick in [answer, at_b.clone(), at_b] {
        let decision = core.begin_tick(&[tick]);
        core.finish_tick();
        routes.extend(decision.dispatches.into_iter().map(|d| d.spec.route));
    }
    assert!(!routes.is_empty());
    assert!(
        routes.iter().all(|route| *route == ["B", "M", "P"]),
        "{routes:?}"
    );
}

/// A line `A`-`M`-`B`-`C` with a wait node at `C`.
fn line_to_a_wait_node() -> FleetCore {
    let mut nodes: Vec<RouteNode> = [("A", 0.0), ("M", 10.0), ("B", 20.0), ("C", 30.0)]
        .map(|(id, x)| node(id, x, 0.0))
        .into();
    nodes[3].service_point = true;
    let links = [
        two_way("AM", "A", "M"),
        two_way("MB", "M", "B"),
        two_way("BC", "B", "C"),
    ]
    .concat();
    core_on_line(&RouteGraph::from_nodes_and_links(nodes, &links), Vec::new())
}

/// A robot that names a boot it has not announced is sent on no drive, neither
/// work nor a move of the fleet's own: what it speaks is not known, and sent with
/// no release it would be let go to the end of its route, through whatever stands
/// there. Announced, it is sent, let go short of the robot on its way.
#[test]
fn a_robot_that_has_not_announced_its_boot_is_sent_on_no_drive() {
    let at_a = input(Uuid::new_v4(), 0.0, 0.0, true);
    let said = handed_over(at_a.clone(), CONTRACT_VERSION, &[]);
    let in_the_way = handed_over(
        input(Uuid::new_v4(), 10.0, 0.0, false),
        CONTRACT_VERSION,
        &[],
    );
    let unsaid = on_boot(at_a, "b1", Some("b1"));
    let rebooted = on_boot(said.clone(), "b2", Some("b2"));
    for waits in [unsaid, rebooted] {
        let mut core = line_to_a_wait_node();
        for work in [false, true] {
            if work {
                let (mission, _) = nav_mission_to("B");
                core.submit_mission(mission).unwrap();
            }
            for _ in 0..3 {
                let held = core.begin_tick(&[waits.clone(), in_the_way.clone()]);
                core.finish_tick();
                assert!(held.dispatches.is_empty(), "work {work}: {held:?}");
            }
        }
        let sent = core.begin_tick(&[said.clone(), in_the_way.clone()]);
        assert_eq!(sent.dispatches.len(), 1, "{sent:?}");
        assert_eq!(sent.dispatches[0].spec.released_until, Some(0));
    }
}

/// A robot on another contract stops short of nothing but a zone, by a Pause: it
/// is sent out only once no other robot holds any of its route, and holds all of
/// it from then on.
#[test]
fn a_robot_on_another_contract_is_sent_only_on_a_route_no_other_holds() {
    let mut core = line_to_a_wait_node();
    let (older, other) = (Uuid::new_v4(), Uuid::new_v4());
    let at = |robot: Uuid, x: f64, contract: u32| {
        handed_over(
            input(robot, x, 0.0, contract != CONTRACT_VERSION),
            contract,
            &[],
        )
    };
    let on_a = at(older, 0.0, CONTRACT_VERSION - 1);
    for x in [10.0, 20.0] {
        for _ in 0..3 {
            let held = core.begin_tick(&[on_a.clone(), at(other, x, CONTRACT_VERSION)]);
            core.finish_tick();
            assert!(held.dispatches.is_empty(), "{held:?}");
        }
    }
    let elsewhere = at(other, -100.0, CONTRACT_VERSION);
    let sent = core.begin_tick(&[on_a.clone(), elsewhere]);
    core.finish_tick();
    let [sent] = sent.dispatches.as_slice() else {
        panic!("{sent:?}");
    };
    assert_eq!(sent.spec.route, ["A", "M", "B", "C"]);
    assert_eq!(sent.spec.released_until, None);
    core.confirm_dispatch(sent.task_uuid, older);
    let mut driving = at(older, 0.0, CONTRACT_VERSION - 1);
    driving.available = false;
    driving.reported_executing = Some(sent.task_uuid);
    driving.route_next = Some(1);
    let holds = core.holds_of_others(other, &[driving]);
    for node in ["M", "B", "C"] {
        assert_eq!(holds.holders_of(node, other), [older], "{node}");
    }
}

/// A robot that drives on a release for a task the fleet does not hold, or one another robot
/// has, is a person's to see to. Until it stands, what it may still drive is its own.
#[test]
fn a_zone_ahead_of_a_robot_on_work_the_fleet_does_not_hold_is_not_given_to_another() {
    for others in [false, true] {
        let (mut core, other, crossing) = line_crossed_in_a_zone();
        let robot = Uuid::new_v4();
        let (mission, theirs) = nav_mission_to("N9");
        core.submit_mission(mission).unwrap();
        core.task_robot.insert(theirs, Uuid::new_v4());
        let task = if others { theirs } else { Uuid::new_v4() };
        let what = core.reported_task_variant(robot, task);
        assert_eq!(what, Some(if others { "taken" } else { "unknown" }));
        let mut at = releasing(robot, 4.5, 5, task);
        at.release = Some(ReleaseHeld::dispatched(7));
        at.drive.speed = 1.0;

        let verdicts = core.gate_traffic(&[at.clone(), crossing.clone()]);
        assert!(
            released(&verdicts, other).is_empty(),
            "{what:?}: let into a zone the robot may drive on into: {verdicts:?}"
        );

        at.reported_executing = None;
        at.release = None;
        at.drive.speed = 0.0;
        let verdicts = core.gate_traffic(&[at, crossing]);
        assert_eq!(released(&verdicts, other), [(1, 1)], "{what:?}: it stands");
    }
}
