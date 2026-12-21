use super::super::tests::{
    alarm_on, cancels, core_with_world, driving, handed_over, input, node, on_boot, release_grew,
    restarted_while_driving, sent_to, through_the_ledger, two_way, with_upstream,
};
use super::super::{
    CONTRACT_VERSION, FleetCore, HOLD_RESEND_EVERY_MS, HeldRoute, HeldRouteReport, Interrupt,
    ParkMove, RobotInput, RouteAnswer, RouteGraph, TickDecision, Uuid,
};
use crate::fleet_core::DEFAULT_TICK_DT_MS;
use probe_fleet_interface::{CANCELLED, ROUTE_DIFFERS, ReleaseHeld, RobotTaskEvent, route_hash};
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::{RouteLink, RouteNode};

const UNCONFIRMED: &str = "robot_route_unconfirmed";

fn nodes(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|id| (*id).to_owned()).collect()
}

/// What a robot says of the route `nodes` it took on try `attempt`, planned on
/// no layout and starting at its first node.
fn held(attempt: u32, nodes: &[String]) -> HeldRoute {
    HeldRoute {
        attempt,
        hash: route_hash(None, false, false, nodes),
        layout: None,
        starts_on_link: false,
        rejoin: false,
    }
}

/// `at`, saying in its frame that it holds `route`.
fn saying(mut at: RobotInput, route: Option<HeldRoute>) -> RobotInput {
    at.held_route = Some(HeldRouteReport { route });
    at
}

/// `at`, with its answer to a question about its route: `route` of `task`
/// with `nodes`.
fn answering(at: &RobotInput, task: Uuid, route: HeldRoute, nodes: &[String]) -> RobotInput {
    RobotInput {
        route_answers: vec![RouteAnswer {
            task: Some(task),
            route: Some(route),
            nodes: nodes.to_vec(),
        }],
        ..at.clone()
    }
}

fn asked(decision: &TickDecision, robot: Uuid) -> bool {
    sent_to(decision, robot, &Interrupt::SayRoute)
}

fn variant(core: &FleetCore, robot: Uuid) -> Option<String> {
    core.active_alarms()
        .find(|a| a.code.as_str() == UNCONFIRMED && a.source == robot.to_string())
        .map(|a| a.params.get("variant").cloned().unwrap_or_default())
}

fn cause(core: &FleetCore, robot: Uuid) -> Option<String> {
    core.active_alarms()
        .find(|a| a.code.as_str() == UNCONFIRMED && a.source == robot.to_string())
        .and_then(|a| a.params.get("cause").cloned())
}

/// A robot driving `task` on from x = 5 by a release up to node 1, on a fleet
/// restarted with no route recorded for the drive. It holds the route A → M
/// it was sent and says so.
fn restored_with_no_route(robot: Uuid) -> (FleetCore, Uuid, RobotInput, Vec<String>) {
    let (mut core, task, route) = restarted_while_driving(robot);
    core.find_task_mut(task).unwrap().record_route(Vec::new());
    let mut driving_on = handed_over(driving(robot, 5.0, task), CONTRACT_VERSION, &[]);
    driving_on.route_next = Some(1);
    driving_on.release = Some(ReleaseHeld::dispatched(1));
    driving_on.reported_executing = Some(task);
    driving_on.drive.speed = 1.0;
    let driving_on = saying(driving_on, Some(held(1, &route)));
    (core, task, driving_on, route)
}

/// A drive restored with no route recorded, whose robot says what route it
/// holds, is asked for that route rather than held and called off: the robot
/// drives no further than its release, and its answer gives the fleet the
/// very nodes, the release the robot holds and the name every later release
/// carries.
#[test]
fn a_restored_drive_whose_robot_says_its_route_is_asked_and_taken_back() {
    let robot = Uuid::new_v4();
    let (mut core, task, driving_on, route) = restored_with_no_route(robot);

    let first = core.begin_tick(std::slice::from_ref(&driving_on));
    core.finish_tick();
    assert!(asked(&first, robot), "{:?}", first.interrupts);
    assert!(!sent_to(&first, robot, &Interrupt::Pause), "not held");
    assert!(!cancels(&first, robot), "not called off");
    assert!(core.route_of(robot).is_none(), "nothing planned anew");

    let answer = answering(&driving_on, task, held(1, &route), &route);
    let taken = core.begin_tick(std::slice::from_ref(&answer));
    core.finish_tick();
    assert_eq!(core.route_of(robot), Some(route.as_slice()));
    assert!(!sent_to(&taken, robot, &Interrupt::Pause));
    assert!(!cancels(&taken, robot));
    let release = &core.releases[&robot];
    assert_eq!(release.until, 1, "what the robot says it holds");
    let name = route_hash(None, false, false, &route);
    assert_eq!(release.route_hash, name, "every release names the route");
    assert_eq!(core.said_next(&driving_on), Some(1), "its index is read");
    assert_eq!(
        core.find_task_mut(task).unwrap().route(),
        route.as_slice(),
        "kept for the next restart"
    );

    let after = core.begin_tick(std::slice::from_ref(&driving_on));
    assert!(!asked(&after, robot), "the route is known: {after:?}");
    assert!(!alarm_on(&core, UNCONFIRMED, robot));
}

/// The first handover of a drive whose robot is asked for its route does not
/// say it is paused: the robot takes a handover whole, and the fleet holds it
/// in no pause.
#[test]
fn the_handover_of_a_drive_asked_for_its_route_does_not_say_it_is_paused() {
    let robot = Uuid::new_v4();
    let (mut core, _, mut fresh, _) = restored_with_no_route(robot);
    fresh.handover.report.handover_boot_id = None;
    let first = core.begin_tick(std::slice::from_ref(&fresh));
    let init = first
        .inits
        .iter()
        .find(|i| i.robot_id == robot)
        .expect("a handover");
    assert!(!init.paused, "{init:?}");
    assert!(asked(&first, robot));
}

/// A robot asked for its route that says it holds a pause, one the fleet
/// before the restart held it in, is named paused in the first handover: the
/// fleet cannot yet judge what it may drive, and a handover that names no
/// pause lets the robot go on.
#[test]
fn the_handover_of_a_drive_asked_for_its_route_keeps_the_pause_it_holds() {
    let robot = Uuid::new_v4();
    let (mut core, _, mut fresh, _) = restored_with_no_route(robot);
    fresh.handover.report.handover_boot_id = None;
    fresh.paused = true;
    let first = core.begin_tick(std::slice::from_ref(&fresh));
    let init = first
        .inits
        .iter()
        .find(|i| i.robot_id == robot)
        .expect("a handover");
    assert!(init.paused, "{init:?}");
    assert!(asked(&first, robot));
}

/// An answer that does not fit the robot's frame is dropped and the question
/// asked again: nodes that do not hash to the name given, and a late answer
/// about another task.
#[test]
fn an_answer_that_does_not_fit_the_frame_is_dropped_and_asked_again() {
    let robot = Uuid::new_v4();
    let (mut core, task, driving_on, route) = restored_with_no_route(robot);
    core.begin_tick(std::slice::from_ref(&driving_on));
    core.finish_tick();

    let other_nodes = nodes(&["A", "B"]);
    let wrong = answering(&driving_on, task, held(1, &route), &other_nodes);
    let d = core.begin_tick(std::slice::from_ref(&wrong));
    core.finish_tick();
    assert!(core.route_of(robot).is_none(), "nodes of another name");
    assert!(!sent_to(&d, robot, &Interrupt::Pause) && !cancels(&d, robot));

    let earlier = Uuid::new_v4();
    let late = answering(&driving_on, earlier, held(1, &route), &route);
    core.begin_tick(std::slice::from_ref(&late));
    core.finish_tick();
    assert!(core.route_of(robot).is_none(), "about another task");

    let other_try = answering(&driving_on, task, held(2, &route), &route);
    core.begin_tick(std::slice::from_ref(&other_try));
    core.finish_tick();
    assert!(core.route_of(robot).is_none(), "about another try");

    let mut again = false;
    for _ in 0..=(HOLD_RESEND_EVERY_MS / DEFAULT_TICK_DT_MS) {
        let d = core.begin_tick(std::slice::from_ref(&driving_on));
        core.finish_tick();
        again |= asked(&d, robot);
        assert!(!sent_to(&d, robot, &Interrupt::Pause) && !cancels(&d, robot));
    }
    assert!(again, "asked again within the resend interval");
}

/// Nodes the fleet's layout does not hold are not taken as a route, though
/// they hash to the name the robot gives.
#[test]
fn an_answer_naming_a_node_the_layout_lacks_is_not_taken() {
    let robot = Uuid::new_v4();
    let (mut core, task, driving_on, _) = restored_with_no_route(robot);
    let strange = nodes(&["A", "Q"]);
    let says = saying(driving_on, Some(held(1, &strange)));
    core.begin_tick(std::slice::from_ref(&says));
    core.finish_tick();
    core.begin_tick(&[answering(&says, task, held(1, &strange), &strange)]);
    core.finish_tick();
    assert!(core.route_of(robot).is_none());
    for _ in 0..=(10_000 / DEFAULT_TICK_DT_MS) {
        core.begin_tick(std::slice::from_ref(&says));
        core.finish_tick();
    }
    assert_eq!(variant(&core, robot).as_deref(), Some("mismatch"));
}

/// A robot asked for its route that gives no fitting answer within the grace
/// stands the alarm, and is then handled as a robot that does not say its
/// route: held where it is and, once it stands, called off to go out again.
#[test]
fn a_robot_that_does_not_answer_stands_the_alarm_and_is_then_held_and_called_off() {
    let robot = Uuid::new_v4();
    let (mut core, task, driving_on, _) = restored_with_no_route(robot);
    let ticks = 10_000 / DEFAULT_TICK_DT_MS;
    for tick in 0..ticks - 1 {
        let d = core.begin_tick(std::slice::from_ref(&driving_on));
        core.finish_tick();
        assert!(
            !sent_to(&d, robot, &Interrupt::Pause) && !cancels(&d, robot),
            "tick {tick}: within the grace it is only asked"
        );
        assert!(!alarm_on(&core, UNCONFIRMED, robot), "tick {tick}");
    }
    let mut paused = false;
    for _ in 0..4 {
        let d = core.begin_tick(std::slice::from_ref(&driving_on));
        core.finish_tick();
        paused |= sent_to(&d, robot, &Interrupt::Pause);
    }
    assert_eq!(variant(&core, robot).as_deref(), Some("no_answer"));
    assert!(paused, "past the grace it is held where it is");

    let mut stood = driving_on.clone();
    stood.drive.speed = 0.0;
    let d = core.begin_tick(std::slice::from_ref(&stood));
    core.finish_tick();
    assert!(sent_to(&d, robot, &Interrupt::CancelTask { task_id: task }));

    let called_off = RobotInput {
        task_events: vec![RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: robot,
            task_id: task,
            error: CANCELLED.to_owned(),
            handshake: None,
            attempt: 0,
        }],
        reported_task: None,
        reported_executing: None,
        route_next: None,
        release: None,
        ..saying(stood, None)
    };
    core.begin_tick(&[called_off]);
    core.finish_tick();
    assert!(
        !alarm_on(&core, UNCONFIRMED, robot),
        "off the work, cleared"
    );
}

/// A robot that does not say what route it holds is never asked: its restored
/// drive with no route recorded is held and called off as before.
#[test]
fn a_robot_that_does_not_say_its_route_is_never_asked() {
    let robot = Uuid::new_v4();
    let (mut core, _, mut driving_on, _) = restored_with_no_route(robot);
    driving_on.held_route = None;
    let mut paused = false;
    for _ in 0..=(11_000 / DEFAULT_TICK_DT_MS) {
        let d = core.begin_tick(std::slice::from_ref(&driving_on));
        core.finish_tick();
        assert!(!asked(&d, robot), "{:?}", d.interrupts);
        paused |= sent_to(&d, robot, &Interrupt::Pause);
    }
    assert!(paused, "held where it is, as before");
    assert!(!alarm_on(&core, UNCONFIRMED, robot));
}

/// A restart reads the route's start flags and layout back with its nodes, so
/// the name it computes is the one the robot gives: the route is taken back
/// on the first frame with no question, and the release taken back names it.
#[test]
fn a_recorded_route_whose_name_fits_the_robots_is_taken_back_unasked() {
    let robot = Uuid::new_v4();
    let (mut core, task, route) = restarted_while_driving(robot);
    let mut on_the_way = handed_over(driving(robot, 5.0, task), CONTRACT_VERSION, &[]);
    on_the_way.route_next = Some(1);
    on_the_way.release = Some(ReleaseHeld::dispatched(1));
    on_the_way.reported_executing = Some(task);
    let on_the_way = saying(on_the_way, Some(held(1, &route)));
    let d = core.begin_tick(std::slice::from_ref(&on_the_way));
    assert!(!asked(&d, robot), "{:?}", d.interrupts);
    assert_eq!(core.route_of(robot), Some(route.as_slice()));
    assert_eq!(
        core.releases[&robot].route_hash,
        route_hash(None, false, false, &route)
    );
    assert_eq!(core.said_next(&on_the_way), Some(1));
}

/// A recorded route whose name is not the one the robot gives, as a row
/// written before the start flags were kept, is not read as the robot's: the
/// robot is asked, and its answer replaces what was recorded.
#[test]
fn a_recorded_route_whose_name_differs_is_asked_for() {
    let robot = Uuid::new_v4();
    let (mut core, task, route) = restarted_while_driving(robot);
    let mut on_the_way = handed_over(driving(robot, 5.0, task), CONTRACT_VERSION, &[]);
    on_the_way.route_next = Some(1);
    on_the_way.release = Some(ReleaseHeld::dispatched(1));
    on_the_way.reported_executing = Some(task);
    // The robot took the same nodes as a route that starts on a link.
    let on_link = HeldRoute {
        hash: route_hash(None, true, false, &route),
        starts_on_link: true,
        ..held(1, &route)
    };
    let on_the_way = saying(on_the_way, Some(on_link.clone()));
    let d = core.begin_tick(std::slice::from_ref(&on_the_way));
    core.finish_tick();
    assert!(asked(&d, robot), "{:?}", d.interrupts);
    assert!(!sent_to(&d, robot, &Interrupt::Pause) && !cancels(&d, robot));
    assert_eq!(core.said_next(&on_the_way), None, "its index is not read");

    core.begin_tick(&[answering(&on_the_way, task, on_link, &route)]);
    core.finish_tick();
    assert_eq!(core.route_of(robot), Some(route.as_slice()));
    assert_eq!(
        core.releases[&robot].route_hash,
        route_hash(None, true, false, &route)
    );
    assert_eq!(core.said_next(&on_the_way), Some(1));
}

/// What a route's name is computed from is kept with the task and read back,
/// and a task stored before it was kept reads back as a route that names no
/// layout and starts at its first node.
#[test]
fn a_route_is_kept_with_its_start_flags_and_layout() {
    let robot = Uuid::new_v4();
    let mut before = core_with_world();
    let _host = with_upstream(&mut before, "MES-KEPT");
    let sent = before.begin_tick(&[input(robot, 0.0, 0.0, true)]);
    let spec = sent.dispatches[0].spec.clone();
    let task = spec.task_id;
    before.confirm_dispatch(task, robot);
    let inputs = [driving(robot, 0.0, task)];
    before.begin_tick(&inputs);
    let mut after = core_with_world();
    after.restore(through_the_ledger(&before, &inputs));

    let name = route_hash(
        spec.layout.as_ref(),
        spec.starts_on_link,
        spec.rejoin,
        &spec.route,
    );
    let mut on_it = handed_over(driving(robot, 0.0, task), CONTRACT_VERSION, &[]);
    on_it.reported_executing = Some(task);
    on_it.release = Some(ReleaseHeld::dispatched(1));
    let on_it = saying(
        on_it,
        Some(HeldRoute {
            attempt: spec.attempt,
            hash: name.clone(),
            layout: spec.layout.clone(),
            starts_on_link: spec.starts_on_link,
            rejoin: spec.rejoin,
        }),
    );
    let d = after.begin_tick(std::slice::from_ref(&on_it));
    assert!(!asked(&d, robot));
    assert_eq!(after.releases[&robot].route_hash, name);
}

/// A seven-node line, 4 m apart, links both ways.
fn long_line() -> FleetCore {
    let line: Vec<RouteNode> = (0..7)
        .map(|i| node(&format!("N{i}"), 4.0 * f64::from(i), 0.0))
        .collect();
    let links: Vec<RouteLink> = (0..6)
        .flat_map(|i| two_way(&format!("L{i}"), &format!("N{i}"), &format!("N{}", i + 1)))
        .collect();
    let graph = RouteGraph::from_nodes_and_links(line, &links);
    FleetCore::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(graph.clone())),
        Box::new(BasicTrafficManager::new()),
    )
    .with_world(graph, Vec::new())
}

/// The fleet's move to a wait node whose acceptance was lost, as a restart
/// reads it back: not accepted, no route recorded. Its robot took it at N6
/// and drives the route it was sent, now between N4 and N3.
fn lost_acceptance(robot: Uuid) -> (FleetCore, Uuid, RobotInput, Vec<String>) {
    let mut core = long_line();
    let wait = Uuid::new_v4();
    core.wait_moves.insert(
        robot,
        ParkMove {
            task: wait,
            node: "N0".to_owned(),
            accepted: false,
            keeps_off_ends: false,
        },
    );
    let sent: Vec<String> = (0..7).rev().map(|i| format!("N{i}")).collect();
    let mut on_it = handed_over(input(robot, 14.0, 0.0, false), CONTRACT_VERSION, &[]);
    on_it.reported_task = Some(wait);
    on_it.reported_executing = Some(wait);
    on_it.route_next = Some(3);
    on_it.release = Some(ReleaseHeld::dispatched(4));
    on_it.drive.speed = 1.0;
    let on_it = saying(on_it, Some(held(0, &sent)));
    (core, wait, on_it, sent)
}

/// A move of the fleet's own whose acceptance was lost is not sent again
/// under its id on a route planned where the robot now stands: the robot
/// says it runs the move on the route it took, so the move is taken as
/// accepted, the route planned anew is not read as the robot's, and the
/// robot's own route is asked for and taken back.
#[test]
fn a_move_whose_acceptance_was_lost_is_not_routed_anew_under_its_id() {
    let robot = Uuid::new_v4();
    let (mut core, wait, on_it, sent) = lost_acceptance(robot);

    let first = core.begin_tick(std::slice::from_ref(&on_it));
    core.finish_tick();
    assert!(
        !first.dispatches.iter().any(|d| d.task_uuid == wait),
        "not sent again on another route: {:?}",
        first.dispatches
    );
    assert_eq!(core.said_next(&on_it), None, "no route read as the robot's");
    assert!(asked(&first, robot), "{:?}", first.interrupts);
    assert!(!sent_to(&first, robot, &Interrupt::Pause) && !cancels(&first, robot));
    assert!(core.wait_moves[&robot].accepted, "the robot runs it");
    assert_eq!(core.wait_moves[&robot].task, wait, "under the same id");

    core.begin_tick(&[answering(&on_it, wait, held(0, &sent), &sent)]);
    core.finish_tick();
    assert_eq!(core.route_of(robot), Some(sent.as_slice()));
    assert_eq!(core.said_next(&on_it), Some(3));
    assert_eq!(
        core.releases[&robot].route_hash,
        route_hash(None, false, false, &sent)
    );
    assert!(
        core.releases[&robot].until >= 4,
        "from what the robot says it holds"
    );
}

/// A robot that refuses the dispatch of the task it runs because the route
/// differs from the one it holds has taken the work: the refusal is not
/// paced and offered again, the route the fleet planned is let go, and the
/// robot is asked for the route it holds.
#[test]
fn a_dispatch_refused_as_another_route_leads_to_asking_not_to_offering_again() {
    let robot = Uuid::new_v4();
    let (mut core, wait, on_it, sent) = lost_acceptance(robot);
    // The frame the tick read was older than the robot's take: it named no
    // task, so the move went out again.
    let stale = RobotInput {
        reported_task: None,
        reported_executing: None,
        route_next: None,
        release: None,
        ..saying(on_it.clone(), None)
    };
    let first = core.begin_tick(std::slice::from_ref(&stale));
    assert!(first.dispatches.iter().any(|d| d.task_uuid == wait));
    core.refuse_dispatch(wait, robot, ROUTE_DIFFERS);
    core.finish_tick();
    assert!(core.refusals.is_empty(), "not paced as a refusal");
    assert!(
        core.route_of(robot).is_none(),
        "the planned route is let go"
    );
    assert!(core.wait_moves[&robot].accepted, "the robot holds the move");

    let second = core.begin_tick(std::slice::from_ref(&on_it));
    core.finish_tick();
    assert!(!second.dispatches.iter().any(|d| d.task_uuid == wait));
    assert!(asked(&second, robot), "{:?}", second.interrupts);
    core.begin_tick(&[answering(&on_it, wait, held(0, &sent), &sent)]);
    core.finish_tick();
    assert_eq!(core.route_of(robot), Some(sent.as_slice()));
}

/// A robot standing on `task` of a restarted fleet that says it holds no
/// route for it stands the alarm at once and is not asked, as there is
/// nothing to answer with; its drive is called off to go out again, which
/// gives the robot a route. The alarm clears once it is off the task.
fn says_no_route_and_is_called_off(mut core: FleetCore, robot: Uuid, task: Uuid) {
    let mut on_it = handed_over(driving(robot, 5.0, task), CONTRACT_VERSION, &[]);
    on_it.reported_executing = Some(task);
    let on_it = saying(on_it, None);
    let d = core.begin_tick(std::slice::from_ref(&on_it));
    core.finish_tick();
    assert!(!asked(&d, robot), "{:?}", d.interrupts);
    assert_eq!(
        variant(&core, robot).as_deref(),
        Some("none_while_executing"),
        "with no grace: asking cannot settle it"
    );
    assert!(core.route_of(robot).is_none(), "no route read as its own");
    assert!(
        sent_to(&d, robot, &Interrupt::CancelTask { task_id: task }),
        "{:?}",
        d.interrupts
    );

    let off_it = RobotInput {
        reported_task: None,
        reported_executing: None,
        ..on_it
    };
    core.begin_tick(&[off_it]);
    assert!(!alarm_on(&core, UNCONFIRMED, robot), "off the task");
}

/// A robot that says it holds no route for the task it reports is handled the
/// same whether the ledger kept a route for the drive or not.
#[test]
fn a_robot_on_a_task_that_says_it_holds_no_route_is_called_off_with_a_route_recorded() {
    let robot = Uuid::new_v4();
    let (core, task, route) = restarted_while_driving(robot);
    assert!(!route.is_empty());
    says_no_route_and_is_called_off(core, robot, task);
}

#[test]
fn a_robot_on_a_task_that_says_it_holds_no_route_is_called_off_with_none_recorded() {
    let robot = Uuid::new_v4();
    let (mut core, task, _) = restarted_while_driving(robot);
    core.find_task_mut(task).unwrap().record_route(Vec::new());
    says_no_route_and_is_called_off(core, robot, task);
}

/// A robot that says what route it holds and no release has nothing holding
/// what it may reach while it is asked, so asking does not stand in for the
/// handling of a drive with no route: it is asked and, standing, called off
/// as a robot that does not say its route is.
#[test]
fn a_robot_saying_its_route_and_no_release_is_asked_and_still_called_off() {
    let robot = Uuid::new_v4();
    let (mut core, task, mut standing, _) = restored_with_no_route(robot);
    standing.release = None;
    standing.route_next = None;
    standing.drive.speed = 0.0;
    let d = core.begin_tick(std::slice::from_ref(&standing));
    core.finish_tick();
    assert!(asked(&d, robot), "{:?}", d.interrupts);
    assert!(
        sent_to(&d, robot, &Interrupt::CancelTask { task_id: task }),
        "{:?}",
        d.interrupts
    );
}

/// A robot routed where it stood and held by traffic before its boot was
/// announced keeps that route and that hold once the announcement comes,
/// while it says no release: letting the route go would resume it with
/// nothing holding what it may reach. It is asked for its route all the same.
#[test]
fn a_held_robot_saying_no_release_is_not_resumed_when_its_route_is_asked_for() {
    let robot = Uuid::new_v4();
    let (mut core, task, _) = restarted_while_driving(robot);
    core.find_task_mut(task).unwrap().record_route(Vec::new());
    let theirs = nodes(&["A", "M", "B"]);
    let frame = |at: RobotInput| {
        let mut at = saying(at, Some(held(1, &theirs)));
        at.reported_executing = Some(task);
        at.paused = true;
        at
    };
    let unannounced = frame(on_boot(driving(robot, 2.0, task), "b1", Some("b1")));
    // Another robot stands in the zone ahead, so traffic keeps the hold.
    let in_the_zone = input(Uuid::new_v4(), 10.0, 0.0, false);
    core.begin_tick(&[unannounced, in_the_zone.clone()]);
    core.finish_tick();
    let planned = core
        .route_of(robot)
        .expect("routed where it stands")
        .to_vec();
    assert!(core.paused.contains(&robot), "the hold it reports is kept");

    let announced = frame(handed_over(
        driving(robot, 2.0, task),
        CONTRACT_VERSION,
        &[],
    ));
    let mut asked_it = false;
    for _ in 0..3 {
        let d = core.begin_tick(&[announced.clone(), in_the_zone.clone()]);
        core.finish_tick();
        asked_it |= asked(&d, robot);
        assert!(
            !sent_to(&d, robot, &Interrupt::Resume),
            "{:?}",
            d.interrupts
        );
    }
    assert!(asked_it);
    assert_eq!(core.route_of(robot), Some(planned.as_slice()));
    assert_eq!(
        core.said_next(&announced),
        None,
        "judged by where it stands"
    );
}

/// A robot whose answers keep naming another route than its frame does stands
/// the alarm as a mismatch, not as one that gave no answer.
#[test]
fn answers_that_keep_naming_another_route_stand_the_alarm_as_a_mismatch() {
    let robot = Uuid::new_v4();
    let (mut core, task, driving_on, route) = restored_with_no_route(robot);
    let other = nodes(&["A", "B"]);
    let wrong = answering(&driving_on, task, held(1, &other), &other);
    for _ in 0..=(10_000 / DEFAULT_TICK_DT_MS) {
        core.begin_tick(std::slice::from_ref(&wrong));
        core.finish_tick();
        assert!(core.route_of(robot).is_none());
    }
    assert_eq!(variant(&core, robot).as_deref(), Some("mismatch"));
    assert!(!route.is_empty());
}

/// A robot that holds another route of the task than the one the fleet
/// holds does not have its index read into the fleet's: that route is let go
/// and the robot asked for its own.
#[test]
fn a_route_the_robot_names_otherwise_is_let_go_and_asked_for() {
    let robot = Uuid::new_v4();
    let (mut core, task, route) = restarted_while_driving(robot);
    let theirs = nodes(&["A", "M", "B"]);
    let mut on_it = handed_over(driving(robot, 5.0, task), CONTRACT_VERSION, &[]);
    on_it.route_next = Some(1);
    on_it.release = Some(ReleaseHeld::dispatched(2));
    on_it.reported_executing = Some(task);
    let on_it = saying(on_it, Some(held(1, &theirs)));
    let d = core.begin_tick(std::slice::from_ref(&on_it));
    core.finish_tick();
    assert_ne!(
        core.route_of(robot),
        Some(route.as_slice()),
        "not the robot's"
    );
    assert!(asked(&d, robot));
    core.begin_tick(&[answering(&on_it, task, held(1, &theirs), &theirs)]);
    core.finish_tick();
    assert_eq!(core.route_of(robot), Some(theirs.as_slice()));
    assert_eq!(core.releases[&robot].until, 2);
}

/// `core` ticked `n` times on `at`: whether any tick asked the robot for its
/// route, and whether any held or called it off.
fn ticked(core: &mut FleetCore, at: &RobotInput, n: usize) -> (bool, bool) {
    let (mut was_asked, mut handled) = (false, false);
    for _ in 0..n {
        let d = core.begin_tick(std::slice::from_ref(at));
        core.finish_tick();
        was_asked |= asked(&d, at.robot_id);
        handled |= sent_to(&d, at.robot_id, &Interrupt::Pause) || cancels(&d, at.robot_id);
    }
    (was_asked, handled)
}

/// Before the solution's handover is in, the fleet runs on the world it
/// booted with, which may not be the one its routes were planned on: a robot
/// that says its route is neither asked nor has the recorded route's name
/// judged, and an answer is not read. Once the handover is in, a recorded
/// route whose name fits is taken back with no question.
#[test]
fn before_the_handover_a_recorded_route_is_not_judged_and_the_robot_not_asked() {
    let robot = Uuid::new_v4();
    let (mut core, task, route) = restarted_while_driving(robot);
    core.await_handover();
    let mut on_the_way = handed_over(driving(robot, 5.0, task), CONTRACT_VERSION, &[]);
    on_the_way.route_next = Some(1);
    on_the_way.release = Some(ReleaseHeld::dispatched(1));
    on_the_way.reported_executing = Some(task);
    on_the_way.drive.speed = 1.0;
    let on_the_way = saying(on_the_way, Some(held(1, &route)));

    let answer = answering(&on_the_way, task, held(1, &route), &route);
    let (was_asked, handled) = ticked(&mut core, &answer, 3);
    assert!(!was_asked, "not asked on the boot world");
    assert!(
        !handled,
        "nor held or called off: its release holds its reach"
    );
    assert!(
        core.route_of(robot).is_none(),
        "nothing judged or taken yet"
    );
    assert!(!alarm_on(&core, UNCONFIRMED, robot));

    core.end_handover();
    let (was_asked, handled) = ticked(&mut core, &on_the_way, 2);
    assert!(!was_asked && !handled, "the recorded route's name fits");
    assert_eq!(core.route_of(robot), Some(route.as_slice()));
}

/// With no route recorded the question waits for the handover as well, and
/// the wait does not count towards the grace.
#[test]
fn before_the_handover_a_drive_with_no_route_recorded_is_not_asked_for_it() {
    let robot = Uuid::new_v4();
    let (mut core, task, driving_on, route) = restored_with_no_route(robot);
    core.await_handover();
    // The robot takes a handover whole: one saying it is paused would hold it.
    let mut fresh = driving_on.clone();
    fresh.handover.report.handover_boot_id = None;
    let first = core.begin_tick(std::slice::from_ref(&fresh));
    core.finish_tick();
    assert!(first.inits.iter().any(|i| i.robot_id == robot && !i.paused));
    let ticks = usize::try_from(11_000 / DEFAULT_TICK_DT_MS).unwrap();
    let (was_asked, handled) = ticked(&mut core, &driving_on, ticks);
    assert!(!was_asked && !handled);
    assert!(
        !alarm_on(&core, UNCONFIRMED, robot),
        "the grace has not begun"
    );

    core.end_handover();
    let (was_asked, handled) = ticked(&mut core, &driving_on, 1);
    assert!(was_asked && !handled);
    core.begin_tick(&[answering(&driving_on, task, held(1, &route), &route)]);
    core.finish_tick();
    assert_eq!(core.route_of(robot), Some(route.as_slice()));
}

/// A robot on work that was sent with no route says it holds the route with
/// no nodes. The fleet holds none for it either, so there is nothing to ask
/// for, plan anew, hold or call off, whatever the task's target.
#[test]
fn a_robot_holding_the_route_with_no_nodes_is_not_asked_or_routed() {
    let robot = Uuid::new_v4();
    let (mut core, task, _) = restarted_while_driving(robot);
    core.find_task_mut(task).unwrap().record_route(Vec::new());
    let mut at_work = handed_over(driving(robot, 5.0, task), CONTRACT_VERSION, &[]);
    at_work.reported_executing = Some(task);
    let at_work = saying(at_work, Some(held(1, &[])));
    let (was_asked, handled) = ticked(&mut core, &at_work, 5);
    assert!(!was_asked, "the fleet holds no route for it either");
    assert!(!handled);
    assert!(
        core.route_of(robot).is_none(),
        "none planned where it stands"
    );
    assert!(!alarm_on(&core, UNCONFIRMED, robot));
}

/// A robot at `x` past its grace, held and then called off as it stands:
/// the core with its cancel out, the task, the robot standing paused and
/// the route it holds.
fn called_off_past_the_grace(robot: Uuid, x: f64) -> (FleetCore, Uuid, RobotInput, Vec<String>) {
    let (mut core, task, mut driving_on, route) = restored_with_no_route(robot);
    driving_on.position = (x, 0.0);
    let mut held_there = false;
    for _ in 0..(10_000 / DEFAULT_TICK_DT_MS) + 4 {
        let d = core.begin_tick(std::slice::from_ref(&driving_on));
        core.finish_tick();
        held_there |= sent_to(&d, robot, &Interrupt::Pause);
    }
    assert!(held_there, "past the grace it is held where it is");
    let mut stood = driving_on;
    stood.drive.speed = 0.0;
    stood.paused = true;
    let d = core.begin_tick(std::slice::from_ref(&stood));
    core.finish_tick();
    assert!(sent_to(&d, robot, &Interrupt::CancelTask { task_id: task }));
    assert!(core.cancel_out(task));
    (core, task, stood, route)
}

/// Runs a fitting answer that comes after the drive was called off, and
/// checks the robot is not let go before its cancel is answered, then let go
/// and sent its drive again once it is.
fn a_late_answer_keeps_the_pause(x: f64) {
    let robot = Uuid::new_v4();
    let (mut core, task, stood, route) = called_off_past_the_grace(robot, x);

    let late = answering(&stood, task, held(1, &route), &route);
    let d = core.begin_tick(std::slice::from_ref(&late));
    core.finish_tick();
    assert!(core.cancel_out(task), "the cancel is still out");
    assert!(
        !sent_to(&d, robot, &Interrupt::Resume),
        "let go before its cancel is answered: {:?}",
        d.interrupts
    );
    for tick in 0..=(2 * HOLD_RESEND_EVERY_MS / DEFAULT_TICK_DT_MS) {
        let d = core.begin_tick(std::slice::from_ref(&stood));
        core.finish_tick();
        assert!(
            !sent_to(&d, robot, &Interrupt::Resume),
            "tick {tick}: let go before its cancel is answered: {:?}",
            d.interrupts
        );
        assert!(!release_grew(&d, robot), "tick {tick}: {:?}", d.interrupts);
    }
    assert!(core.cancel_out(task));

    let off_the_work = RobotInput {
        reported_task: None,
        reported_executing: None,
        route_next: None,
        release: None,
        ..saying(stood, None)
    };
    let answered = RobotInput {
        task_events: vec![RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: robot,
            task_id: task,
            error: CANCELLED.to_owned(),
            handshake: None,
            attempt: 0,
        }],
        ..off_the_work.clone()
    };
    let idle = RobotInput {
        available: true,
        ..off_the_work
    };
    let mut resumes = 0;
    let mut sent_again = false;
    for input in [answered, idle.clone(), idle] {
        let d = core.begin_tick(std::slice::from_ref(&input));
        core.finish_tick();
        resumes += d
            .interrupts
            .iter()
            .filter(|i| i.robot_id == robot && i.interrupt == Interrupt::Resume)
            .count();
        sent_again |= d
            .dispatches
            .iter()
            .any(|sent| sent.task_uuid == task && sent.robot_id == robot);
    }
    assert!(!core.cancel_out(task), "answered");
    assert_eq!(resumes, 1, "let go once its cancel is answered");
    assert!(sent_again, "the drive goes out again on a route it is sent");
}

/// A fitting answer that comes after the drive was called off does not let
/// the robot go before its cancel is answered, where no zone lies ahead of
/// it: the pause it holds is all that keeps it off its old release.
#[test]
fn a_late_answer_with_no_zone_ahead_does_not_let_a_called_off_robot_go() {
    a_late_answer_keeps_the_pause(7.0);
}

/// Nor where a zone lies ahead of it.
#[test]
fn a_late_answer_with_a_zone_ahead_does_not_let_a_called_off_robot_go() {
    a_late_answer_keeps_the_pause(2.0);
}

/// Whether any of `ticks` ticks on `frame` sends `robot` a Resume.
fn resumed_within(core: &mut FleetCore, frame: &RobotInput, ticks: u64) -> bool {
    let robot = frame.robot_id;
    (0..ticks).any(|_| {
        let d = core.begin_tick(std::slice::from_ref(frame));
        core.finish_tick();
        sent_to(&d, robot, &Interrupt::Resume)
    })
}

/// A fleet restarted while its cancel of a restored drive is out holds the
/// robot in no pause of its own, and the robot still says it holds one: it
/// is not sent a Resume for the mismatch before the cancel is answered, and
/// is sent it once it is.
#[test]
fn a_restart_with_the_cancel_out_does_not_let_the_paused_robot_go() {
    let robot = Uuid::new_v4();
    let (before, task, stood, _) = called_off_past_the_grace(robot, 7.0);
    let mut core = core_with_world();
    core.restore(through_the_ledger(&before, std::slice::from_ref(&stood)));
    assert!(core.cancel_out(task), "the ledger keeps the cancel");
    let ticks = 3 * HOLD_RESEND_EVERY_MS / DEFAULT_TICK_DT_MS;
    assert!(!resumed_within(&mut core, &stood, ticks));
    assert!(core.cancel_out(task));

    let off_the_work = RobotInput {
        reported_task: None,
        reported_executing: None,
        route_next: None,
        release: None,
        ..saying(stood, None)
    };
    let answered = RobotInput {
        task_events: vec![RobotTaskEvent::TaskFailed {
            door: None,
            robot_id: robot,
            task_id: task,
            error: CANCELLED.to_owned(),
            handshake: None,
            attempt: 0,
        }],
        ..off_the_work.clone()
    };
    core.begin_tick(&[answered]);
    core.finish_tick();
    assert!(!core.cancel_out(task), "answered");
    assert!(
        resumed_within(&mut core, &off_the_work, ticks),
        "let go once its cancel is answered"
    );
}

/// A robot asked for its route that says it holds a pause, one the fleet
/// before the restart held it in, is not sent a Resume for the mismatch
/// while the fleet cannot judge yet what it may drive, and is let go as its
/// route is taken back.
#[test]
fn a_paused_robot_asked_for_its_route_is_not_let_go_meanwhile() {
    let robot = Uuid::new_v4();
    let (mut core, task, mut asked_paused, route) = restored_with_no_route(robot);
    asked_paused.position = (7.0, 0.0);
    asked_paused.paused = true;
    asked_paused.drive.speed = 0.0;
    let ticks = 3 * HOLD_RESEND_EVERY_MS / DEFAULT_TICK_DT_MS;
    assert!(!resumed_within(&mut core, &asked_paused, ticks));

    let answer = answering(&asked_paused, task, held(1, &route), &route);
    let taken = core.begin_tick(std::slice::from_ref(&answer));
    core.finish_tick();
    assert_eq!(core.route_of(robot), Some(route.as_slice()));
    assert!(
        sent_to(&taken, robot, &Interrupt::Resume),
        "no zone lies ahead: {:?}",
        taken.interrupts
    );
}

/// The alarm's variant once `frame`, of a robot on the fleet's own move whose
/// acceptance was lost, has gone unsettled past the grace.
fn variant_of_an_own_move_past_the_grace(core: &mut FleetCore, frame: &RobotInput) -> String {
    for _ in 0..(10_000 / DEFAULT_TICK_DT_MS) + 4 {
        core.begin_tick(std::slice::from_ref(frame));
        core.finish_tick();
    }
    variant(core, frame.robot_id).expect("the alarm stands")
}

fn tick_twice(core: &mut FleetCore, frame: &RobotInput) {
    for _ in 0..2 {
        core.begin_tick(std::slice::from_ref(frame));
        core.finish_tick();
    }
}

/// The alarm on a move of the fleet's own says whether the fleet sends the
/// move again, since what the operator is to do differs: a robot heard in
/// full that drives by releases has its move sent again once it stands; any
/// other is left on the move, for a person to see to the robot. Either way
/// the alarm keeps why the route could not be confirmed.
#[test]
fn the_alarm_on_a_move_of_the_fleets_own_says_whether_it_is_sent_again() {
    let robot = Uuid::new_v4();
    let (mut core, _, on_it, _) = lost_acceptance(robot);
    assert_eq!(
        variant_of_an_own_move_past_the_grace(&mut core, &on_it),
        "own_move_left",
        "not heard in full: the move is not sent again"
    );
    assert_eq!(cause(&core, robot).as_deref(), Some("no_answer"));

    let (mut core, wait, mut heard_in_full, _) = lost_acceptance(robot);
    heard_in_full
        .capabilities
        .add(probe_fleet_interface::capability::FULL_FIDELITY_STATE);
    assert_eq!(
        variant_of_an_own_move_past_the_grace(&mut core, &heard_in_full),
        "own_move_resent"
    );
    let mut stood = heard_in_full;
    stood.drive.speed = 0.0;
    tick_twice(&mut core, &stood);
    assert_ne!(
        core.wait_moves[&robot].task, wait,
        "as the alarm says: the move goes out again, under a new id"
    );
}

/// A robot on a move of the fleet's own that says it holds no route for it
/// stands the alarm as a move that is not sent again, not as a mission's
/// drive that is called off to go out again.
#[test]
fn a_move_of_the_fleets_own_with_no_route_held_is_said_not_to_be_sent_again() {
    let robot = Uuid::new_v4();
    let (mut core, wait, on_it, _) = lost_acceptance(robot);
    core.wait_moves.get_mut(&robot).unwrap().accepted = true;
    let holds_none = RobotInput {
        route_next: None,
        release: None,
        ..saying(on_it, None)
    };
    let d = core.begin_tick(std::slice::from_ref(&holds_none));
    core.finish_tick();
    assert_eq!(variant(&core, robot).as_deref(), Some("own_move_left"));
    assert_eq!(cause(&core, robot).as_deref(), Some("none"));
    assert!(!cancels(&d, robot), "{:?}", d.interrupts);
    assert!(
        !d.dispatches.iter().any(|sent| sent.robot_id == robot),
        "{:?}",
        d.dispatches
    );
    assert_eq!(core.wait_moves[&robot].task, wait, "left on the move");
}

/// A robot kept in its pause for a cancel that is never answered does not
/// stand unseen: the Resume it is not sent for the hold mismatch does not
/// count as letting it go, so the drive-stall watch runs on and its alarm
/// stands.
#[test]
fn a_cancel_never_answered_after_a_restart_stands_the_stall_alarm() {
    let robot = Uuid::new_v4();
    let (before, task, stood, _) = called_off_past_the_grace(robot, 7.0);
    let mut core = core_with_world();
    core.restore(through_the_ledger(&before, std::slice::from_ref(&stood)));
    core.set_drive_stall_timeout_ms(3_000);
    let ticks = 6 * HOLD_RESEND_EVERY_MS / DEFAULT_TICK_DT_MS;
    assert!(!resumed_within(&mut core, &stood, ticks));
    assert!(core.cancel_out(task));
    assert!(alarm_on(&core, "robot_drive_stalled", robot));
}
