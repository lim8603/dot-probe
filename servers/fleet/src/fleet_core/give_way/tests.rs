use super::super::tests::{
    RefusingCharger, back_without, core_on_line, core_with_world, crossing, crossing_with,
    full_fidelity, hold_release, input, link, nav_mission_to, node, push_core, refusal, releasing,
    square_zone, tick, two_way,
};
use super::super::tests::{named_off, off_at};
use super::super::{
    Aside, BTreeMap, BTreeSet, Barred, BarredThen, CourseChange, FIELD_STOP_PUSH_AFTER_MS,
    FleetCore, GiveWay, GiveWayTo, HashSet, HeldFrom, Interrupt, NodeWait, Overrides,
    RobotFaultState, RobotInput, RouteGraph, RouteSent, STOPPED_AFTER_MS, UnheardWay, Uuid,
    WaitKind, WaysTried, ZoneWait, node_constraint,
};
use crate::place_check::PlaceMotion;
use probe_fleet_interface::{AlarmGrade, AlarmRecovery, ReportedAlarm, RobotTaskEvent};
use probe_fleet_interface::{Capabilities, capability};
use probe_host_interface::{HostRejectionReason, HostSystem};
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::{RouteLink, RouteNode, Zone};

/// A way aside that sets off too close to the way a robot of the ring was let on is
/// held where it stands, as one onto a node that robot holds is.
#[test]
fn a_way_aside_across_the_way_another_of_the_ring_was_let_on_is_held() {
    let (mut core, [a, b], inputs) = crossing(-6.0, false);
    tick(&mut core, &inputs);
    let way = ["A0", "A1"].map(str::to_owned);
    assert!(core.way_out_held_by(a, &way, &inputs, &[a, b]));
    assert!(!core.way_out_held_by(a, &way, &inputs, &[a, Uuid::new_v4()]));
}

/// A robot standing with no route on a link across the way a robot asks
/// for holds it short of it, and stands in its way: the way round keeps
/// off that link and the one the robot stands on, not the nodes at their ends. One held
/// short of a node another stands at waits for the node, as before.
#[test]
fn a_robot_standing_on_a_link_across_the_way_stands_in_it() {
    let (mut core, [a, b], inputs) = crossing(1.0, true);
    core.begin_tick(&inputs);
    let wait = &core.node_waits[&a];
    assert!(matches!(wait.kind, WaitKind::Shadow(_)), "{wait:?}");
    assert_eq!(wait.holders, [b]);
    let off = core.standing_in_the_way(a, &inputs).expect("in the way");
    assert_eq!(
        named_off(&off),
        ["A0-A1", "B0-B1"],
        "the links, not their ends"
    );

    let (mut core, [a, _], mut inputs) = crossing(-6.0, false);
    let at_a1 = Uuid::new_v4();
    inputs.push(RobotInput {
        footprint: inputs[0].footprint,
        ..input(at_a1, 20.0, 0.0, true)
    });
    core.begin_tick(&inputs);
    assert_eq!(core.node_waits[&a].kind, WaitKind::Node, "the node first");
}

/// One at a node beside the way that was switched off under it stands in that way as one at
/// a node in use does: there is a way round it as well.
#[test]
fn a_robot_at_a_switched_off_node_beside_the_way_stands_in_it() {
    for off in [false, true] {
        let beside = vec![node("C", 5.0, 0.9), node("C+", 5.0, 9.0)];
        let (mut core, [a, b], mut inputs) =
            crossing_with(-6.0, true, beside, vec![link("CC", "C", "C+")]);
        inputs[1].position = (5.0, 0.9);
        inputs[1].available = false;
        if off {
            core.set_overrides(Overrides::from_wire([("node", "C", false)]));
        }
        core.begin_tick(&inputs);
        assert_eq!(core.node_waits[&a].holders, [b], "switched off: {off}");
        let round = core.standing_in_the_way(a, &inputs);
        let round = round.unwrap_or_default();
        let round = named_off(&round);
        assert!(round.contains(&"C".to_owned()), "off: {off}, {round:?}");
    }
}

/// The legs of one mission cannot be split across robots, so a fleet that
/// holds the two capabilities in two different robots holds neither.
#[test]
fn one_robot_must_field_the_whole_sequence() {
    let mut core = core_with_world();
    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host.clone()));
    let mut order = probe_host_interface::HostOrder::new("MES-SPLIT", "M", "B", "pallet");
    order.steps = vec![probe_host_interface::HostOrderStep::new(
        probe_host_interface::HostStepKind::Pick,
        "M",
    )];
    host.submit(order);

    let driver = input(Uuid::new_v4(), 0.0, 0.0, true);
    let mut lifter = input(Uuid::new_v4(), 0.0, 0.0, true);
    lifter.capabilities = Capabilities::new();
    lifter.capabilities.add(capability::LOAD_HANDLING);

    core.begin_tick(&[driver, lifter]);

    assert_eq!(
        refusal(&host, "MES-SPLIT"),
        HostRejectionReason::NoCapableRobot
    );
}

/// `named` stands at M in the way of `waiting`, with an order naming it that goes
/// out only with a charge that lets it. The site's one charger takes no robot.
fn a_named_robot_in_the_way(soc: f64) -> (FleetCore, [RobotInput; 2]) {
    a_named_robot_in_the_way_with(soc, Box::new(RefusingCharger(far_charger())))
}

fn far_charger() -> probe_charger::StubCharger {
    probe_charger::StubCharger::new("far", (900.0, 900.0), 7_000.0)
}

fn a_named_robot_in_the_way_with(
    soc: f64,
    charger: Box<dyn probe_charger::ChargerPort>,
) -> (FleetCore, [RobotInput; 2]) {
    use probe_host_interface::HostOrder;
    let mut core = push_core()
        .with_charger(charger)
        .with_energy_policy(0.3, 0.9);
    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host.clone()));
    let (waiting, named) = (Uuid::new_v4(), Uuid::new_v4());
    host.submit(HostOrder::moving("NAMED", "B").pinned_to(Some("AMR-1".to_owned())));
    let robots = [
        input(waiting, 0.0, 0.0, false),
        RobotInput {
            serial_number: Some("AMR-1".to_owned()),
            battery: soc,
            battery_said: soc.is_finite(),
            ..input(named, 10.0, 0.0, true)
        },
    ];
    core.begin_tick(&robots);
    core.finish_tick();
    hold_behind(&mut core, waiting, named);
    (core, robots)
}

/// `waiting`, on its way to B, is held short of M, where `holder` stands.
fn hold_behind(core: &mut FleetCore, waiting: Uuid, holder: Uuid) {
    core.routes
        .insert(waiting, ["A", "M", "B"].map(str::to_owned).to_vec());
    core.node_waits.insert(
        waiting,
        NodeWait {
            node: "M".to_owned(),
            holders: vec![holder],
            kind: WaitKind::Node,
        },
    );
}

/// A robot whose only work waits for its charge is moved out of the way as an idle
/// one is; one whose work can go out is left to it.
#[test]
fn a_robot_whose_work_waits_for_its_charge_is_moved_out_of_the_way() {
    for (soc, moved) in [(f64::NAN, true), (0.2, true), (0.85, false)] {
        let (mut core, robots) = a_named_robot_in_the_way(soc);
        core.push_idle_blockers(&robots, &HashSet::new());
        let named = robots[1].robot_id;
        assert_eq!(core.wait_moves.contains_key(&named), moved, "{soc}");
    }
}

/// A move aside already sent is kept while the robot has yet to answer it: another
/// in its place would leave the first one's answer, and its drive, to nobody.
#[test]
fn a_robot_already_being_moved_aside_is_not_sent_another_way() {
    let (mut core, robots) = a_named_robot_in_the_way(f64::NAN);
    let named = robots[1].robot_id;
    core.push_idle_blockers(&robots, &HashSet::new());
    let first = core.wait_moves[&named].task;
    core.push_idle_blockers(&robots, &HashSet::new());
    assert_eq!(core.wait_moves[&named].task, first);
    core.confirm_dispatch(first, named);
    assert!(core.wait_moves[&named].accepted, "the late answer counts");
}

/// A low robot on its way to a charger leaves the way by that: it is not sent
/// aside from it.
#[test]
fn a_low_robot_on_its_way_to_a_charger_is_not_moved_aside() {
    let (mut core, robots) = a_named_robot_in_the_way_with(0.2, Box::new(far_charger()));
    let named = robots[1].robot_id;
    assert!(core.charge_assignments.contains_key(&named));
    core.push_idle_blockers(&robots, &HashSet::new());
    assert!(!core.wait_moves.contains_key(&named));
}

/// Work sent and not answered yet may be the robot's already, whatever its charge
/// reads by now: it is not moved aside.
#[test]
fn a_robot_that_has_yet_to_answer_its_work_is_not_moved_aside() {
    let (mut core, mut robots) = a_named_robot_in_the_way(0.85);
    let named = robots[1].robot_id;
    robots[1].battery = f64::NAN;
    robots[1].battery_said = false;
    let sent: Vec<Uuid> = core
        .missions
        .iter()
        .flat_map(|m| m.dag().tasks())
        .map(|t| t.id().as_uuid())
        .collect();
    core.set_awaited_answers(sent.iter().map(|task| (*task, named)).collect());
    core.push_idle_blockers(&robots, &HashSet::new());
    assert!(!core.wait_moves.contains_key(&named), "its answer is due");

    core.set_awaited_answers([].into());
    core.dispatch_unanswered(sent[0], named);
    core.push_idle_blockers(&robots, &HashSet::new());
    assert!(!core.wait_moves.contains_key(&named), "no answer came");
}

/// Once its charge reads again, a robot being moved aside is called back for the
/// order naming it, and that order takes it out of the way: it goes out as soon as
/// the move is let go.
#[test]
fn a_robot_whose_charge_reads_again_leaves_the_way_on_its_own_work() {
    let (mut core, mut robots) = a_named_robot_in_the_way(f64::NAN);
    let named = robots[1].robot_id;
    core.push_idle_blockers(&robots, &HashSet::new());
    let aside = core.wait_moves[&named].task;
    core.confirm_dispatch(aside, named);
    robots[1].battery = 0.85;
    robots[1].battery_said = true;
    let called = core.begin_tick(&robots);
    core.finish_tick();
    let let_go = called
        .interrupts
        .iter()
        .any(|i| i.robot_id == named && i.interrupt == Interrupt::CancelTask { task_id: aside });
    assert!(let_go, "{:?}", called.interrupts);

    robots[1].task_events = vec![RobotTaskEvent::TaskFailed {
        robot_id: named,
        task_id: aside,
        error: probe_fleet_interface::CANCELLED.to_owned(),
        handshake: None,
        door: None,
        attempt: 0,
    }];
    hold_behind(&mut core, robots[0].robot_id, named);
    let next = core.begin_tick(&robots);
    let own = next
        .dispatches
        .iter()
        .find(|d| d.robot_id == named)
        .expect("its own work goes out");
    assert_eq!(own.spec.route.last().map(String::as_str), Some("B"));
    assert!(
        !core.wait_moves.contains_key(&named),
        "not moved aside again"
    );
}

/// An idle robot at the node a held robot's release stops short of is
/// moved to a wait node, as one standing in a zone it waits for is.
#[test]
fn an_idle_robot_at_the_node_a_release_stops_short_of_is_moved() {
    let mut core = push_core();
    let (waiting, idle) = (Uuid::new_v4(), Uuid::new_v4());
    core.routes
        .insert(waiting, ["A", "M", "B"].map(str::to_owned).to_vec());
    core.node_waits.insert(
        waiting,
        NodeWait {
            node: "M".to_owned(),
            holders: vec![idle],
            kind: WaitKind::Node,
        },
    );
    core.push_idle_blockers(
        &[
            input(waiting, 0.0, 0.0, false),
            input(idle, 10.0, 0.0, true),
        ],
        &HashSet::new(),
    );
    assert_eq!(
        core.wait_moves.get(&idle).map(|m| m.node.as_str()),
        Some("W1")
    );
}

/// A robot on its way from `A` turns north at `M` (5, 0) for `N` (5, 5);
/// past the turn the line goes on to the wait node `B` (9, 0), and from
/// there up to the wait node `W` (9, 6). `R` (-4, 0) lies behind `A`.
fn field_core() -> FleetCore {
    field_core_with(false, Vec::new())
}

/// [`field_core`], with the wait node `C` (10, 0) past `B` on the line
/// if `past_b`, and `zones`.
fn field_core_with(past_b: bool, zones: Vec<Zone>) -> FleetCore {
    let wait = |id, x, y| RouteNode {
        service_point: true,
        wait_models: Vec::new(),
        ..node(id, x, y)
    };
    let mut nodes = vec![
        node("R", -4.0, 0.0),
        node("A", 0.0, 0.0),
        node("M", 5.0, 0.0),
        node("N", 5.0, 5.0),
        wait("B", 9.0, 0.0),
        wait("W", 9.0, 6.0),
    ];
    let mut links = [
        two_way("RA", "R", "A"),
        two_way("AM", "A", "M"),
        two_way("MN", "M", "N"),
        two_way("MB", "M", "B"),
        two_way("BW", "B", "W"),
    ]
    .concat();
    if past_b {
        nodes.push(wait("C", 10.0, 0.0));
        links.extend(two_way("BC", "B", "C"));
    }
    let graph = RouteGraph::from_nodes_and_links(nodes, &links);
    FleetCore::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(graph.clone())),
        Box::new(BasicTrafficManager::new()),
    )
    .with_world(graph, zones)
}

/// The robot on its way at (3, 0), stopped on its protective field with
/// its route on through `M` to `N`, facing back the way it came: it
/// reverses, and its field reaches the way it drives, not the way it faces.
fn stopped_on_its_field(core: &mut FleetCore) -> RobotInput {
    let (stopped, task) = (Uuid::new_v4(), Uuid::new_v4());
    let mut input = input(stopped, 3.0, 0.0, false);
    core.take_route(
        stopped,
        task,
        ["A", "M", "N"].map(str::to_owned).to_vec(),
        input.position,
    );
    input.reported_executing = Some(task);
    input.route_next = Some(1);
    input.theta = std::f64::consts::PI;
    input.field_violation = true;
    input
}

/// A robot traffic holds waiting for a robot stopped on its protective
/// field, standing nearest it, closes a ring with it once the field has
/// held long enough: the ring is found, and the waiting robot gives way to
/// a wait node, as the stopped one drives on only once it has gone. Small
/// robots 2 m apart stand farther off than the field reaches, and close
/// none. See ADR-105.
#[test]
fn a_robot_waiting_inside_the_field_of_the_robot_it_waits_for_gives_way() {
    let carrier = crate::node_pairs::Footprint {
        length_m: 2.1,
        width_m: 1.3,
        field_side_margin_m: 0.3,
        field_front_margin_m: 0.3,
    };
    let scene = |footprint: crate::node_pairs::Footprint| {
        let mut core = field_core();
        let (mission, task) = nav_mission_to("R");
        core.submit_mission(mission).unwrap();
        let waiting = Uuid::new_v4();
        let at_m = |available| RobotInput {
            footprint: Some(footprint),
            ..input(waiting, 5.0, 0.0, available)
        };
        let d = core.begin_tick(&[at_m(true)]);
        assert!(d.dispatches.iter().any(|d| d.task_uuid == task), "{d:?}");
        core.confirm_dispatch(task, waiting);
        let mut stopped = stopped_on_its_field(&mut core);
        stopped.footprint = Some(footprint);
        let mut held = at_m(false);
        held.reported_executing = Some(task);
        held.route_next = Some(1);
        core.node_waits.insert(
            waiting,
            NodeWait {
                node: "A".to_owned(),
                holders: vec![stopped.robot_id],
                kind: WaitKind::Node,
            },
        );
        core.field_stopped_since
            .insert(stopped.robot_id, core.clock.sim_time_ms());
        (core, [stopped, held], task)
    };

    let (mut core, inputs, task) = scene(carrier);
    let (stopped, waiting) = (inputs[0].robot_id, inputs[1].robot_id);
    core.find_wait_rings(&inputs);
    assert!(
        !core.same_ring(stopped, waiting),
        "before the field has held long enough"
    );
    core.clock.advance(FIELD_STOP_PUSH_AFTER_MS).unwrap();
    core.find_wait_rings(&inputs);
    assert!(core.same_ring(stopped, waiting), "{:?}", core.traffic_rings);
    let cancels = core.give_way(&inputs);
    assert_eq!(cancels.len(), 1, "{cancels:?}");
    assert_eq!(cancels[0].robot_id, waiting);
    assert!(
        matches!(cancels[0].interrupt, Interrupt::CancelTask { task_id } if task_id == task),
        "{cancels:?}"
    );

    let small = crate::node_pairs::Footprint {
        length_m: 0.4,
        width_m: 0.3,
        field_side_margin_m: 0.3,
        field_front_margin_m: 0.3,
    };
    let (mut core, inputs, _) = scene(small);
    core.clock.advance(FIELD_STOP_PUSH_AFTER_MS).unwrap();
    core.find_wait_rings(&inputs);
    assert!(core.traffic_rings.is_empty(), "past the field's reach");
}

/// On a curve, the strip ahead of a robot stopped on its field runs the
/// way it drives there, along the curve, as its fields reach: not toward
/// the node the curve ends at. A third of the way round the half circle
/// `S`–`E`, that node lies off to the side.
#[test]
fn the_strip_ahead_on_a_curve_runs_along_it() {
    let half_circle =
        probe_world::nurbs::Nurbs::arc([95.0, 5.0], 0.0, [95.0, 9.0]).expect("a half circle");
    let graph = RouteGraph::from_nodes_and_links(
        vec![node("S", 95.0, 5.0), node("E", 95.0, 9.0)],
        &[RouteLink {
            trajectory: Some(half_circle),
            ..link("SE", "S", "E")
        }],
    );
    let mut core = FleetCore::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(graph.clone())),
        Box::new(BasicTrafficManager::new()),
    )
    .with_world(graph, Vec::new());
    let (robot, task) = (Uuid::new_v4(), Uuid::new_v4());
    let round = 30_f64.to_radians();
    let at = (
        2.0_f64.mul_add(round.sin(), 95.0),
        2.0_f64.mul_add(-round.cos(), 7.0),
    );
    core.take_route(robot, task, vec!["S".to_owned(), "E".to_owned()], at);
    let mut stopped = input(robot, at.0, at.1, false);
    stopped.reported_executing = Some(task);
    stopped.route_next = Some(1);
    let strip = core.field_ahead(&stopped).expect("a strip");
    assert!(
        (strip.way.0 - round.cos()).abs() < 0.05 && (strip.way.1 - round.sin()).abs() < 0.05,
        "{strip:?}"
    );
}

/// An idle robot standing ahead of a robot stopped on its protective field
/// for long enough, off its route past the turn, is moved to a wait node
/// out of the strip ahead of it; not before.
#[test]
fn an_idle_robot_ahead_of_a_robot_stopped_on_its_field_is_moved_out_of_it() {
    let mut core = field_core();
    let stopped = stopped_on_its_field(&mut core);
    let idle = Uuid::new_v4();
    let robots = [stopped.clone(), input(idle, 9.0, 0.0, true)];
    core.push_idle_blockers(&robots, &HashSet::new());
    core.clock.advance(FIELD_STOP_PUSH_AFTER_MS - 1).unwrap();
    core.push_idle_blockers(&robots, &HashSet::new());
    assert!(core.wait_moves.is_empty(), "moved before its time");
    core.clock.advance(1).unwrap();
    core.push_idle_blockers(&robots, &HashSet::new());
    assert_eq!(
        core.wait_moves.get(&idle).map(|m| m.node.as_str()),
        Some("W")
    );
}

/// With the other wait node taken and the site stepping aside to wait nodes
/// only, the idle robot in the field stays: the stopped one is named for it,
/// with the link it drives.
#[test]
fn a_robot_stopped_on_its_field_behind_an_idle_robot_that_cannot_move_is_named() {
    let mut core = field_core();
    core.site.give_way_to = GiveWayTo::WaitNode;
    let stopped = stopped_on_its_field(&mut core);
    let robots = [
        stopped.clone(),
        input(Uuid::new_v4(), 9.0, 0.0, true),
        input(Uuid::new_v4(), 9.0, 6.0, true),
    ];
    core.push_idle_blockers(&robots, &HashSet::new());
    assert_eq!(core.traffic_case(stopped.robot_id), None, "not long yet");
    core.clock.advance(FIELD_STOP_PUSH_AFTER_MS).unwrap();
    core.push_idle_blockers(&robots, &HashSet::new());
    let params = core.with_stall_values(stopped.robot_id, BTreeMap::new());
    assert_eq!(params["case"], "TC-30");
    assert_eq!(params["link"], "A → M");
}

/// Left where they are: an idle robot behind the stopped one; one past a
/// robot with work, or one no longer localized, that stands nearer ahead, which is
/// waited for; any
/// robot ahead of one stopped on its field with no route, or of one whose
/// field came clear in between and so has stood on it too short a time.
#[test]
fn only_the_nearest_robot_ahead_idle_is_moved_out_of_a_field() {
    let after = |robots: &[RobotInput], clear_between: bool| {
        let mut core = field_core();
        core.take_route(
            robots[0].robot_id,
            robots[0].reported_executing.expect("its task"),
            ["A", "M", "N"].map(str::to_owned).to_vec(),
            robots[0].position,
        );
        core.push_idle_blockers(robots, &HashSet::new());
        core.clock.advance(FIELD_STOP_PUSH_AFTER_MS / 2).unwrap();
        if clear_between {
            let mut clear = robots.to_vec();
            clear[0].field_violation = false;
            core.push_idle_blockers(&clear, &HashSet::new());
        }
        core.clock.advance(FIELD_STOP_PUSH_AFTER_MS / 2).unwrap();
        core.push_idle_blockers(robots, &HashSet::new());
        core.wait_moves
    };
    let stopped = stopped_on_its_field(&mut field_core());
    let (idle, other) = (Uuid::new_v4(), Uuid::new_v4());
    let behind = [stopped.clone(), input(idle, -4.0, 0.0, true)];
    assert!(after(&behind, false).is_empty(), "behind");
    let past_one_with_work = [
        stopped.clone(),
        input(other, 6.0, 0.0, false),
        input(idle, 9.0, 0.0, true),
    ];
    assert!(after(&past_one_with_work, false).is_empty(), "past work");
    let mut past_a_lost_one = past_one_with_work.clone();
    past_a_lost_one[1].last_place = past_a_lost_one[1].place();
    past_a_lost_one[1].localized = false;
    assert!(after(&past_a_lost_one, false).is_empty(), "past a lost one");
    let ahead = [stopped.clone(), input(idle, 9.0, 0.0, true)];
    assert!(after(&ahead, true).is_empty(), "cleared in between");
    assert_eq!(after(&ahead, false).len(), 1, "the scene itself");

    // Facing the idle robot, as only its route would turn it the other way.
    let mut no_route = ahead.clone();
    no_route[0].theta = 0.0;
    no_route[0].route_next = None;
    let mut core = field_core();
    core.push_idle_blockers(&no_route, &HashSet::new());
    core.clock.advance(FIELD_STOP_PUSH_AFTER_MS).unwrap();
    core.push_idle_blockers(&no_route, &HashSet::new());
    assert!(core.wait_moves.is_empty(), "no route");
}

/// A robot that has gone silent on a breached field moves nothing: its
/// report is the last heard. Heard again, it counts its time afresh.
#[test]
fn a_silent_field_report_does_not_move_another_robot() {
    let mut core = field_core();
    let stopped = stopped_on_its_field(&mut core);
    let idle = Uuid::new_v4();
    let mut robots = [stopped, input(idle, 9.0, 0.0, true)];
    core.push_idle_blockers(&robots, &HashSet::new());

    robots[0].silent = true;
    core.clock.advance(FIELD_STOP_PUSH_AFTER_MS).unwrap();
    core.push_idle_blockers(&robots, &HashSet::new());
    assert!(core.wait_moves.is_empty(), "silent");

    robots[0].silent = false;
    core.push_idle_blockers(&robots, &HashSet::new());
    assert!(core.wait_moves.is_empty(), "a fresh time once heard again");
    core.clock.advance(FIELD_STOP_PUSH_AFTER_MS).unwrap();
    core.push_idle_blockers(&robots, &HashSet::new());
    assert_eq!(
        core.wait_moves.get(&idle).map(|m| m.node.as_str()),
        Some("W")
    );
}

/// The next node a robot reports for its previous task does not point
/// the strip ahead along a newer route: nothing is moved until it reports
/// the task the route is for, and the time it has stood on its field runs
/// on across the change.
#[test]
fn a_previous_tasks_next_node_does_not_pick_the_field_direction() {
    let mut core = field_core();
    let mut stopped = stopped_on_its_field(&mut core);
    let old = stopped.reported_executing.expect("its task");
    core.take_route(
        stopped.robot_id,
        old,
        ["R", "A", "M", "N"].map(str::to_owned).to_vec(),
        stopped.position,
    );
    stopped.route_next = Some(2);
    let idle = Uuid::new_v4();
    let mut robots = [stopped, input(idle, 5.0, 5.0, true)];
    core.field_stopped(&robots);
    core.clock.advance(FIELD_STOP_PUSH_AFTER_MS).unwrap();
    assert!(
        core.field_stopped(&robots).is_empty(),
        "east, the way it drives, holds nobody"
    );

    let new = Uuid::new_v4();
    core.take_route(
        robots[0].robot_id,
        new,
        ["A", "M", "N"].map(str::to_owned).to_vec(),
        robots[0].position,
    );
    assert!(
        core.field_stopped(&robots).is_empty(),
        "the old task's index"
    );

    robots[0].reported_executing = Some(new);
    robots[0].route_next = Some(1);
    robots[1].position = (9.0, 0.0);
    assert_eq!(core.field_stopped(&robots).len(), 1, "the new task's");
}

/// An idle robot both in the zone a robot waits for and ahead of one
/// stopped on its field goes where it clears both: not to the nearer
/// wait node `C` out of the zone but in the strip ahead. The zone is
/// waited for by the robot stopped on its field, or by another robot
/// judged before it.
#[test]
fn a_robot_in_two_holds_goes_where_it_clears_both() {
    for same in [true, false] {
        let mut core = field_core_with(true, vec![square_zone("Z", 4.5, 9.5)]);
        let stopped = stopped_on_its_field(&mut core);
        let idle = Uuid::new_v4();
        let before = Uuid::nil();
        let robots = [
            stopped,
            input(idle, 9.0, 0.0, true),
            input(before, -4.0, 0.0, false),
        ];
        core.field_stopped(&robots);
        core.clock.advance(FIELD_STOP_PUSH_AFTER_MS).unwrap();
        let in_the_zone = vec![ZoneWait {
            zone: "Z".to_owned(),
            standing: vec![idle],
            granted: Vec::new(),
        }];
        let waiting = if same { robots[0].robot_id } else { before };
        core.traffic_waits.insert(waiting, in_the_zone);
        core.push_idle_blockers(&robots, &HashSet::new());
        assert_eq!(
            core.wait_moves.get(&idle).map(|m| m.node.as_str()),
            Some("W"),
            "out of both the zone and the strip, same {same}"
        );
    }
}

/// A robot giving way that took its move to the wait node and came back
/// without it, as after a restart, is sent the move again under a new id
/// once a claim window has passed: the move does not stand taken for good,
/// keeping back the work the robot let go. The work goes out again once
/// the new move ends.
#[test]
fn a_lost_give_way_move_is_sent_again() {
    let mut core = core_with_world();
    core.set_claim_window_ms(1_000);
    let (mission, work) = nav_mission_to("M");
    core.submit_mission(mission).unwrap();
    let robot = Uuid::new_v4();
    let at = full_fidelity(robot, 0.0);
    tick(&mut core, std::slice::from_ref(&at));
    core.confirm_dispatch(work, robot);
    let attempt = core.find_task_mut(work).unwrap().attempt();
    core.yield_cancels.insert(
        work,
        GiveWay {
            node: "B".to_owned(),
            off: BTreeSet::new(),
        },
    );
    assert!(core.give_way_answer(
        &at,
        &RobotTaskEvent::TaskFailed {
            robot_id: robot,
            task_id: work,
            attempt,
            error: probe_fleet_interface::CANCELLED.to_owned(),
            door: None,
            handshake: None,
        }
    ));
    let aside = core.wait_moves[&robot].task;
    core.confirm_dispatch(aside, robot);
    let back = back_without(robot, aside, 0.0);
    tick(&mut core, std::slice::from_ref(&back));
    assert_eq!(core.wait_moves[&robot].task, aside, "within the window");
    core.clock.advance(2_000).unwrap();
    let mut sent = tick(&mut core, std::slice::from_ref(&back)).dispatches;
    sent.extend(tick(&mut core, std::slice::from_ref(&back)).dispatches);
    let again = core.wait_moves[&robot].task;
    assert_ne!(again, aside, "sent again under a new id");
    assert!(core.wait_moves[&robot].aside, "still giving way");
    assert!(
        sent.iter()
            .any(|d| d.robot_id == robot && d.task_uuid == again),
        "{sent:?}"
    );
    assert!(core.held_for_giving_way(work), "held until the move ends");

    core.confirm_dispatch(again, robot);
    core.apply_robot_event(&RobotTaskEvent::TaskCompleted {
        robot_id: robot,
        task_id: again,
    });
    assert!(!core.held_for_giving_way(work));
    let on_b = full_fidelity(robot, 20.0);
    let resumed = tick(&mut core, std::slice::from_ref(&on_b));
    assert!(
        resumed
            .dispatches
            .iter()
            .any(|d| d.robot_id == robot && d.task_uuid == work),
        "{resumed:?}"
    );
}

/// A line `P`, `E`, `G` driven both ways, with a way round `E` by `O`. Off `E`
/// lie `F`, the contact node of a dock, and `S`. `behind`, at `P`, is on its way over
/// `E` to `G` and let on no further yet.
fn before_a_dock(behind: Uuid) -> (FleetCore, RobotInput, Uuid) {
    let round = [two_way("PO", "P", "O"), two_way("OG", "O", "G")].concat();
    before_a_dock_round_by(behind, round)
}

/// [`before_a_dock`] with `round` for the links of the way round.
fn before_a_dock_round_by(behind: Uuid, round: Vec<RouteLink>) -> (FleetCore, RobotInput, Uuid) {
    let graph = RouteGraph::from_nodes_and_links(
        vec![
            node("P", 0.0, 0.0),
            node("E", 10.0, 0.0),
            node("G", 20.0, 0.0),
            node("O", 10.0, -10.0),
            node("S", 16.0, 10.0),
            RouteNode {
                constraints: vec![node_constraint::DOCK.to_owned()],
                ..node("F", 10.0, 10.0)
            },
        ],
        &[
            two_way("PE", "P", "E").to_vec(),
            two_way("EG", "E", "G").to_vec(),
            two_way("EF", "E", "F").to_vec(),
            two_way("ES", "E", "S").to_vec(),
            round,
        ]
        .concat(),
    );
    let mut core = core_on_line(&graph, Vec::new());
    let (mission, work) = nav_mission_to("G");
    core.submit_mission(mission).unwrap();
    let way = ["P", "E", "G"].map(str::to_owned).to_vec();
    hold_release(&mut core, behind, work, way, 0);
    core.confirm_dispatch(work, behind);
    (core, releasing(behind, 0.0, 1, work), work)
}

/// Whether `core` cancels `work` to send its robot round, up to `ms` after it first hears
/// `robots`, which stay as they are.
fn sent_round_within(core: &mut FleetCore, robots: &[RobotInput], work: Uuid, ms: u64) -> bool {
    let cancel = Interrupt::CancelTask { task_id: work };
    let until = core.clock.sim_time_ms() + ms;
    loop {
        core.read_spots(robots);
        core.detect_off_network(robots);
        core.traffic(robots);
        let sent = core.clear_the_way(robots);
        if sent.iter().any(|i| i.interrupt == cancel) {
            return true;
        }
        if core.clock.sim_time_ms() >= until {
            return false;
        }
        core.clock.advance(1_000).unwrap();
    }
}

/// A robot that has stopped is gone round by all it holds, wherever it stands itself: the
/// entry node of the dock it stands in with its work, and a node it says it is at and is
/// not believed at.
#[test]
fn a_stopped_robot_is_gone_round_by_every_node_it_holds() {
    let (behind, stopped) = (Uuid::new_v4(), Uuid::new_v4());
    for in_a_dock in [true, false] {
        let (mut core, waits, work) = before_a_dock(behind);
        let (mission, task) = nav_mission_to("F");
        core.submit_mission(mission).unwrap();
        core.confirm_dispatch(task, stopped);
        let mut robot = RobotInput {
            position: (16.0, 10.0),
            reported_fault: RobotFaultState::EmergencyStop,
            ..releasing(stopped, 10.0, 2, task)
        };
        if in_a_dock {
            let way = ["E", "F"].map(str::to_owned).to_vec();
            hold_release(&mut core, stopped, task, way, 1);
            robot.position = (10.0, 10.0);
        } else {
            (robot.reported_executing, robot.route_next) = (None, None);
            (robot.localized, robot.last_place) = (false, Some(robot.position));
            robot.position = (10.0, 0.0);
            robot.placing.unsure = Some(robot.position);
        }
        // It has stopped by when the other comes up to it.
        core.stopped_since.insert(stopped, core.clock.sim_time_ms());
        core.clock.advance(STOPPED_AFTER_MS).unwrap();
        let round = sent_round_within(&mut core, &[waits, robot], work, 5_000);
        let wait = core.node_waits.get(&behind).map(|w| w.kind.clone());
        assert_eq!(wait, Some(WaitKind::Lane), "in a dock: {in_a_dock}");
        assert!(round, "in a dock: {in_a_dock}: {:?}", core.no_way_round);
    }
}

/// It is not gone round where the only way round runs through an idle robot with nowhere to
/// go: work is kept off that as well, so the drive would go out over the stopped one again,
/// without end. The robot waits, and counts as one with no way round.
#[test]
fn a_stopped_robot_is_not_gone_round_through_an_idle_one_with_nowhere_to_go() {
    let [behind, stopped, idle] = std::array::from_fn(|_| Uuid::new_v4());
    for idle_there in [false, true] {
        // Driven one way, so that the idle robot is in no lane the other waits for.
        let round = vec![link("PO", "P", "O"), link("OG", "O", "G")];
        let (mut core, waits, work) = before_a_dock_round_by(behind, round);
        let (mission, task) = nav_mission_to("F");
        core.submit_mission(mission).unwrap();
        core.confirm_dispatch(task, stopped);
        let robot = RobotInput {
            reported_fault: RobotFaultState::EmergencyStop,
            ..releasing(stopped, 10.0, 2, task)
        };
        core.stopped_since.insert(stopped, core.clock.sim_time_ms());
        core.clock.advance(STOPPED_AFTER_MS).unwrap();
        let mut robots = vec![waits, robot];
        if idle_there {
            robots.push(input(idle, 10.0, -10.0, true));
            core.wait_retry.insert(idle, u64::MAX);
        }
        let round = sent_round_within(&mut core, &robots, work, 5_000);
        assert_eq!(round, !idle_there);
        assert_eq!(core.no_way_round.contains(&behind), idle_there);
    }
}

/// Two ways lead on from `P`, by `E` and by `O`, and each is held by a robot that stands
/// elsewhere with nothing to do: it was let drive onto the node and never said that it did
/// not. The robot at `P`, sent round the one, is not sent back over it once it meets the
/// other: it counts as one with no way round. Once the one it was sent round first lets go,
/// or has work and drives on, it is sent that way. So it is where an idle robot stands there
/// that can be moved: that one is moved only for a robot it is in the way of. Waited for in
/// vain already, it is not gone back to, unless another held the node then, or that one could
/// not be moved then and can be now, or the robot waited there on other work.
#[test]
fn a_robot_is_not_sent_to_and_fro_between_two_ways_that_are_both_held() {
    const IN_VAIN: &str = "was waited for in vain";
    let [behind, first, second] = std::array::from_fn(|_| Uuid::new_v4());
    let elsewhere = |robot: Uuid| {
        let mut robot = input(robot, 60.0, -60.0, false);
        robot.localized = false;
        robot.placing.unsure = Some(robot.position);
        robot
    };
    let kept = |node: &str| UnheardWay {
        task: Uuid::new_v4(),
        behind: None,
        route: vec![node.to_owned()],
        until: 0,
        attempt: 0,
        sent: RouteSent::default(),
    };
    for (first_does, sent_back) in [
        ("holds", false),
        ("let go", true),
        ("drives on", true),
        ("can be moved", true),
        (IN_VAIN, false),
        ("could not be moved when it was waited for", true),
        ("was not the one waited for there", true),
        ("was waited for in vain on other work", true),
    ] {
        // Driven one way, so that whoever holds `E` is in no lane the robot waits for.
        let round = vec![link("PO", "P", "O"), link("OG", "O", "G")];
        let (mut core, waits, work) = before_a_dock_round_by(behind, round);
        core.site.give_way_to = GiveWayTo::FreeNode;
        // Sent round `E` already, and on its way by `O`.
        let way = ["P", "O", "G"].map(str::to_owned).to_vec();
        hold_release(&mut core, behind, work, way, 0);
        core.confirm_dispatch(work, behind);
        core.reroutes.insert(work, off_at(&["E"]));
        core.unheard_ways.insert(second, kept("O"));
        match first_does {
            "holds" => {
                core.unheard_ways.insert(first, kept("E"));
            }
            "drives on" => {
                let (mission, task) = nav_mission_to("S");
                core.submit_mission(mission).unwrap();
                let way = ["E", "S"].map(str::to_owned).to_vec();
                hold_release(&mut core, first, task, way, 1);
                core.confirm_dispatch(task, first);
            }
            _ => {}
        }
        let holds = matches!(first_does, "holds" | "let go" | "drives on");
        let robots = if holds {
            [waits, elsewhere(first), elsewhere(second)]
        } else {
            [waits, input(first, 10.0, 0.0, true), elsewhere(second)]
        };
        if !holds && first_does != "can be moved" {
            let now = core.could_move_aside(&robots[1], &robots, &HashSet::new());
            assert!(now, "it can be moved now");
            let (task, who, aside) = match first_does {
                IN_VAIN => (work, first, Aside::Somewhere),
                "could not be moved when it was waited for" => (work, first, Aside::Nowhere),
                "was not the one waited for there" => (work, Uuid::new_v4(), Aside::Somewhere),
                _ => (Uuid::new_v4(), first, Aside::Somewhere),
            };
            let held_from = HeldFrom::from([(who, BarredThen { aside, held: None })]);
            let in_vain = BTreeMap::from([(Barred::Node("E".to_owned()), held_from)]);
            let tried = WaysTried {
                task,
                in_vain,
                ..WaysTried::default()
            };
            core.ways_tried.insert(behind, tried);
        }
        let round = sent_round_within(&mut core, &robots, work, 5_000);
        let wait = core.node_waits.get(&behind).map(|wait| &wait.node);
        assert_eq!(round, sent_back, "{first_does}: short of {wait:?}");
        let none = core.no_way_round.contains(&behind);
        assert_eq!(none, !sent_back, "{first_does}");
    }
}

/// Gone back to where the idle robot could be moved, and held there all the same as the place
/// was taken since, the robot leaves with that remembered as it was this time: nowhere to move
/// that one to, and what it held the robot for.
#[test]
fn a_way_gone_back_to_in_vain_is_remembered_as_it_was_this_time() {
    let [behind, idle] = std::array::from_fn(|_| Uuid::new_v4());
    let (mut core, waits, work) = before_a_dock(behind);
    core.site.give_way_to = GiveWayTo::WaitNode;
    let e = Barred::Node("E".to_owned());
    let before = BarredThen {
        aside: Aside::Somewhere,
        held: None,
    };
    let tried = WaysTried {
        task: work,
        in_vain: BTreeMap::from([(e.clone(), HeldFrom::from([(idle, before)]))]),
        ..WaysTried::default()
    };
    core.ways_tried.insert(behind, tried);
    core.reroutes.insert(work, off_at(&["S"]));
    let robots = [waits, input(idle, 10.0, 0.0, true)];
    let leaves = (0..50).any(|_| {
        core.begin_tick(&robots);
        core.finish_tick();
        core.ways_to_try.contains_key(&work)
    });
    assert!(leaves, "it is sent round");
    let now = &core.ways_to_try[&work].in_vain[&e][&idle];
    assert_eq!(now.aside, Aside::Nowhere);
    let held = now.held.as_ref().expect("what it was held for");
    assert_eq!(held.holds.len(), 1);
    assert_eq!(held.holds[0].waiting, behind);
    assert_eq!(held.holds[0].route, ["P", "E", "G"]);
    assert_eq!(named_off(&held.off), ["P"]);
}

/// So is a robot with nothing to do that is not believed where it says it is, though it
/// has not stopped: it holds that node as well.
#[test]
fn a_robot_that_is_not_believed_is_gone_round_where_it_says_it_is() {
    let (behind, idle) = (Uuid::new_v4(), Uuid::new_v4());
    let (mut core, waits, work) = before_a_dock(behind);
    let mut robot = input(idle, 10.0, 0.0, true);
    (robot.localized, robot.last_place) = (false, Some((16.0, 10.0)));
    robot.placing.unsure = Some((10.0, 0.0));
    assert!(sent_round_within(&mut core, &[waits, robot], work, 2_000));
}

/// A robot that is lost and says that it drives and not how fast is taken to have stopped
/// once it has been lost for the drive-stall limit: it is let no further, whatever it does.
/// One whose place is known, or that says its speed, drives.
#[test]
fn a_robot_long_lost_that_says_it_drives_is_gone_round() {
    const LIMIT_MS: u64 = 30_000;
    let (behind, ahead) = (Uuid::new_v4(), Uuid::new_v4());
    for fault in [RobotFaultState::None, RobotFaultState::Fault] {
        for (lost, says_speed, within_ms, round) in [
            (true, false, LIMIT_MS + STOPPED_AFTER_MS + 1_000, true),
            (true, false, LIMIT_MS + STOPPED_AFTER_MS - 1_000, false),
            (true, true, 3 * LIMIT_MS, false),
            (false, false, 3 * LIMIT_MS, false),
        ] {
            let (mut core, waits, work) = before_a_dock(behind);
            core.set_drive_stall_timeout_ms(LIMIT_MS);
            let (mission, task) = nav_mission_to("F");
            core.submit_mission(mission).unwrap();
            core.confirm_dispatch(task, ahead);
            let way = ["E", "F"].map(str::to_owned).to_vec();
            hold_release(&mut core, ahead, task, way, 1);
            let mut robot = releasing(ahead, 10.0, 1, task);
            (robot.localized, robot.last_place) = (!lost, Some(robot.position));
            robot.reported_fault = fault;
            robot.drive.speed = 3.0;
            if !says_speed {
                robot.placing.motion = PlaceMotion::MovesUnsaid;
            }
            let sent = sent_round_within(&mut core, &[waits, robot], work, within_ms);
            assert_eq!(sent, round, "{fault:?} {lost} {says_speed} {within_ms}");
        }
    }
}

/// A robot giving way that does not know where it is for a moment as its move is to go out
/// still gives way: the work it let go waits until it has, and is not sent out again where
/// the robots face each other. A move no route takes it on is let go, and the work goes out.
#[test]
fn a_robot_giving_way_keeps_its_move_until_it_can_go() {
    for (to, kept) in [("B", true), ("NOWHERE", false)] {
        let mut core = core_with_world();
        let (mission, work) = nav_mission_to("M");
        core.submit_mission(mission).unwrap();
        let robot = Uuid::new_v4();
        let at = full_fidelity(robot, 0.0);
        tick(&mut core, std::slice::from_ref(&at));
        core.confirm_dispatch(work, robot);
        let attempt = core.find_task_mut(work).unwrap().attempt();
        let give_way = GiveWay {
            node: to.to_owned(),
            off: off_at(&["Z"]),
        };
        core.yield_cancels.insert(work, give_way);
        let let_go = RobotTaskEvent::TaskFailed {
            robot_id: robot,
            task_id: work,
            attempt,
            error: probe_fleet_interface::CANCELLED.to_owned(),
            door: None,
            handshake: None,
        };
        let mut hears = RobotInput {
            localized: !kept,
            last_place: at.place(),
            task_events: vec![let_go],
            ..at.clone()
        };
        for _ in 0..if kept { 3 } else { 1 } {
            let sent = tick(&mut core, std::slice::from_ref(&hears));
            assert!(sent.dispatches.is_empty(), "{to}: {:?}", sent.dispatches);
            assert_eq!(core.held_for_giving_way(work), kept, "{to}");
            hears.task_events.clear();
        }
        let sent = tick(&mut core, std::slice::from_ref(&at));
        let sent: Vec<Uuid> = sent.dispatches.iter().map(|d| d.task_uuid).collect();
        if kept {
            assert_eq!(sent, [core.wait_moves[&robot].task], "it gives way");
            assert!(core.reroutes.contains_key(&sent[0]), "off the others' ways");
        } else {
            assert_eq!(sent, [work], "{to}");
        }
    }
}

/// A robot in the protective field of one stopped on it is asked to give way only at the
/// end of what it was let drive, not on the link there, and there whatever its last change
/// of course was. Stopped on its own field on the way, it comes to no such end: the ring is
/// one no robot can give way in, and is named as such at once.
#[test]
fn a_robot_in_the_field_of_another_gives_way_from_a_node() {
    let carrier = crate::node_pairs::Footprint {
        length_m: 2.1,
        width_m: 1.3,
        field_side_margin_m: 0.3,
        field_front_margin_m: 0.3,
    };
    for (x, turned, on_its_field, asked, named) in [
        (6.4, false, false, false, false),
        (6.4, false, true, false, true),
        (5.0, false, false, true, false),
        (5.0, true, false, true, false),
        (5.0, false, true, true, false),
    ] {
        let mut core = field_core();
        let near = Uuid::new_v4();
        let (mission, work) = nav_mission_to("R");
        core.submit_mission(mission).unwrap();
        let (halted, trip) = (Uuid::new_v4(), Uuid::new_v4());
        let way = ["A", "M", "N"].map(str::to_owned).to_vec();
        hold_release(&mut core, halted, trip, way, 1);
        let mut stopped = releasing(halted, 3.0, 1, trip);
        stopped.footprint = Some(carrier);
        stopped.field_violation = true;
        let way = ["B", "M", "A", "R"].map(str::to_owned).to_vec();
        hold_release(&mut core, near, work, way, 1);
        core.confirm_dispatch(work, near);
        let mut held = releasing(near, x, 1, work);
        held.footprint = Some(carrier);
        held.theta = std::f64::consts::PI;
        held.field_violation = on_its_field;
        let now = core.clock.sim_time_ms();
        if turned {
            let change = CourseChange {
                node: "M".to_owned(),
                since: now,
                theta: 0.0,
                by: None,
                why: None,
            };
            core.changed_at.insert(near, change);
        }
        core.node_waits.insert(
            near,
            NodeWait {
                node: "A".to_owned(),
                holders: vec![stopped.robot_id],
                kind: WaitKind::Node,
            },
        );
        for robot in [&stopped, &held] {
            if robot.field_violation {
                core.field_stopped_since.insert(robot.robot_id, now);
            }
        }
        core.clock.advance(FIELD_STOP_PUSH_AFTER_MS).unwrap();
        let robots = [stopped, held];
        core.find_wait_rings(&robots);
        assert!(core.same_ring(robots[0].robot_id, near));
        let asks = core.give_way(&robots);
        let case = format!("{x} {turned} {on_its_field}");
        assert_eq!(asks.iter().any(|i| i.robot_id == near), asked, "{case}");
        let ring = &core.traffic_rings[&near];
        let stands = core.rings_with_no_way_aside.contains(ring);
        assert_eq!(stands, named, "{case}");
    }
}

/// What else stops a robot that stands on its protective field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Besides {
    Nothing,
    /// Its own alarm for the field, grown to the grade that refuses work.
    ItsFieldAlarm,
    AnotherAlarm,
    Fault,
    Manual,
    Tripped,
    Silent,
    OffNetwork,
}

/// A robot in the protective field of the one it waits for is asked to give way however
/// long that one has stood there by then: the field alone keeps it from driving on, and it
/// does once the other has gone. It is not where the robot on its field stands for a reason
/// that outlasts the breach: the other would make way for one that does not drive on.
#[test]
fn a_robot_is_asked_out_of_a_field_however_long_it_has_been_breached() {
    let carrier = crate::node_pairs::Footprint {
        length_m: 2.1,
        width_m: 1.3,
        field_side_margin_m: 0.3,
        field_front_margin_m: 0.3,
    };
    for (besides, stands_after_ms, held_after_ms, asked_at) in [
        (Besides::Nothing, 0, 0, Some(10_000)),
        (Besides::Nothing, 1_000, 0, Some(10_000)),
        (Besides::Nothing, 1_000, 15_000, Some(15_000)),
        (Besides::ItsFieldAlarm, 0, 15_000, Some(15_000)),
        (Besides::AnotherAlarm, 0, 15_000, None),
        (Besides::Fault, 0, 15_000, None),
        (Besides::Manual, 0, 15_000, None),
        (Besides::Tripped, 0, 15_000, None),
        (Besides::Silent, 0, 15_000, None),
        (Besides::OffNetwork, 0, 15_000, None),
    ] {
        let case = format!("{besides:?} {stands_after_ms} {held_after_ms}");
        let mut core = field_core();
        let (mission, task) = nav_mission_to("R");
        core.submit_mission(mission).unwrap();
        let waiting = Uuid::new_v4();
        let at_m = |available| RobotInput {
            footprint: Some(carrier),
            ..input(waiting, 5.0, 0.0, available)
        };
        core.begin_tick(&[at_m(true)]);
        core.confirm_dispatch(task, waiting);
        let mut stopped = stopped_on_its_field(&mut core);
        stopped.footprint = Some(carrier);
        let alarm = |code: &str| ReportedAlarm {
            code: code.to_owned(),
            grade: AlarmGrade::Danger,
            message: String::new(),
            recovery: AlarmRecovery::Auto,
            blocks_work: None,
            category: None,
            params: BTreeMap::new(),
        };
        match besides {
            Besides::Nothing => {}
            Besides::ItsFieldAlarm => {
                stopped.reported_alarms = vec![alarm("SAFETY_FIELD_SW_PROTECTIVE")];
            }
            Besides::AnotherAlarm => stopped.reported_alarms = vec![alarm("MOTOR_HOT")],
            Besides::Fault => stopped.reported_fault = RobotFaultState::Fault,
            Besides::Manual => stopped.automatic = false,
            Besides::Tripped => stopped.tripped = true,
            Besides::Silent => stopped.silent = true,
            Besides::OffNetwork => {
                core.off_graph.insert(stopped.robot_id);
            }
        }
        let mut held = at_m(false);
        held.reported_executing = Some(task);
        held.route_next = Some(1);
        let began = core.clock.sim_time_ms();
        let mut asked = None;
        for _ in 0..200 {
            let at = core.clock.sim_time_ms() - began;
            stopped.drive.speed = if at < stands_after_ms { 0.5 } else { 0.0 };
            let robots = [stopped.clone(), held.clone()];
            core.node_waits.clear();
            if at >= held_after_ms {
                let wait = NodeWait {
                    node: "A".to_owned(),
                    holders: vec![stopped.robot_id],
                    kind: WaitKind::Node,
                };
                core.node_waits.insert(waiting, wait);
            }
            core.field_stopped(&robots);
            core.find_wait_rings(&robots);
            let cancels = core.clear_the_way(&robots);
            if !cancels.is_empty() {
                assert!(cancels.iter().all(|c| c.robot_id == waiting), "{case}");
                asked = Some(at);
                break;
            }
            core.clock.advance(200).unwrap();
        }
        assert_eq!(asked, asked_at, "{case}");
        // One not heard has no present breach, so its ring is none.
        let ring = core.traffic_rings.get(&waiting);
        assert_eq!(ring.is_none(), besides == Besides::Silent, "{case}");
        let named = ring.is_some_and(|ring| core.rings_with_no_way_aside.contains(ring));
        assert_eq!(named, ring.is_some() && asked_at.is_none(), "{case}");
    }
}
