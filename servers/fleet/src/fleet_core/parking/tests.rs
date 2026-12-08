use super::super::tests::{
    carrier, charge_input, core_on_line, core_with_service_points, core_with_world, input, link,
    node, on_its_way, square_zone, two_way, wait_core, with_serial, work_wait_core,
};
use super::super::{
    DEFAULT_TICK_DT_MS, FleetCore, Interrupt, RobotInput, RouteGraph, TaskBinding, TickDecision,
    UpdateReadySignal, Uuid, WAIT_RETRY_MS,
};
use probe_fleet_interface::RobotTaskEvent;
use probe_host_interface::HostSystem;
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::{RouteLink, RouteNode};

/// With no wait node to go to, the idle robot stays and the robot on its way
/// waits.
#[test]
fn an_idle_robot_with_no_wait_node_to_go_to_stays() {
    let (mut core, going) = on_its_way(core_with_world(), "B");
    let idle = Uuid::new_v4();
    let d = core.begin_tick(&[input(going, 0.0, 0.0, false), input(idle, 10.0, 0.0, true)]);
    assert!(d.dispatches.is_empty(), "{:?}", d.dispatches);
    assert!(
        d.interrupts
            .iter()
            .any(|i| i.robot_id == going && matches!(i.interrupt, Interrupt::Pause))
    );
}

fn of_model(model: Option<&str>, input: RobotInput) -> RobotInput {
    RobotInput {
        model_id: model.map(str::to_owned),
        ..input
    }
}

fn wait_target(d: &TickDecision, robot: Uuid) -> Option<String> {
    d.dispatches
        .iter()
        .find(|d| d.robot_id == robot)
        .and_then(|d| d.spec.target.as_ref())
        .map(|t| t.place().to_owned())
}

/// A wait node chosen as one reached without passing another robot's
/// route end is driven to that way too: the move keeps off the end it was
/// chosen keeping off, though the way through it is shorter. See ADR-103
/// D5.
#[test]
fn a_wait_move_keeps_off_the_route_end_its_node_was_chosen_keeping_off() {
    let nodes = vec![
        node("S", 0.0, 0.0),
        node("E", 10.0, 0.0),
        node("W", 20.0, 0.0),
        node("X", 10.0, 10.0),
        node("Y", 0.0, -10.0),
    ];
    let graph = RouteGraph::from_nodes_and_links(
        nodes,
        &[
            two_way("SE", "S", "E"),
            two_way("EW", "E", "W"),
            two_way("SX", "S", "X"),
            two_way("XW", "X", "W"),
            two_way("YE", "Y", "E"),
        ]
        .concat(),
    );
    let mut wait = square_zone("ZW", 15.0, 25.0);
    wait.tags = vec![probe_world::ZoneTaxonomy::Wait];
    let mut core = FleetCore::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(graph.clone())),
        Box::new(BasicTrafficManager::new()),
    )
    .with_world(graph, vec![wait]);
    let (done, going) = (Uuid::new_v4(), Uuid::new_v4());
    core.routes.insert(going, vec!["Y".into(), "E".into()]);

    let d = core.begin_tick(&[input(done, 0.0, 0.0, true), input(going, 0.0, -10.0, false)]);
    assert_eq!(wait_target(&d, done).as_deref(), Some("W"));
    let route = d
        .dispatches
        .iter()
        .find(|d| d.robot_id == done)
        .map(|d| d.spec.parameters["route"].clone());
    assert_eq!(
        route,
        Some(serde_json::json!(["S", "X", "W"])),
        "not through E, where the other robot's route ends"
    );
}

/// A robot done with its work goes to a wait node: the one set aside for
/// its model before a nearer one any model may use, and a robot whose model
/// a node's list leaves out, or whose model is not known, only to open
/// nodes. A robot already on a wait node it may use stays. See ADR-104.
#[test]
fn a_robot_done_with_its_work_goes_to_a_wait_node_its_model_may_use() {
    let mut core = work_wait_core();
    let (lift, other, unknown) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    let d = core.begin_tick(&[of_model(Some("lift"), input(lift, 20.0, 0.0, true))]);
    assert_eq!(
        wait_target(&d, lift).as_deref(),
        Some("A"),
        "its own, though M is nearer"
    );
    let d = core.begin_tick(&[of_model(Some("other"), input(other, 20.0, 0.0, true))]);
    assert_eq!(wait_target(&d, other).as_deref(), Some("M"));
    let d = core.begin_tick(&[input(unknown, 20.0, 0.0, true)]);
    assert_eq!(
        wait_target(&d, unknown).as_deref(),
        Some("C"),
        "M is being sent to"
    );

    let mut core = work_wait_core();
    let d = core.begin_tick(&[of_model(Some("other"), input(other, 10.0, 0.0, true))]);
    assert!(d.dispatches.is_empty(), "on M already: {:?}", d.dispatches);
    let d = core.begin_tick(&[of_model(Some("other"), input(other, 0.0, 0.0, true))]);
    assert_eq!(
        wait_target(&d, other).as_deref(),
        Some("M"),
        "A is not its model's to wait on"
    );
}

/// The free wait node a robot is sent to is the nearest by route, whatever
/// lies nearer in a straight line: `W1` is nearest straight but a long way
/// round, `W2` is a straight run, and `W3`, farthest straight, is reached
/// by a link whose own cost is less than its length, the cheapest route.
#[test]
fn the_free_wait_node_is_the_nearest_by_route_not_in_a_straight_line() {
    let waits = |id: &str, x: f64, y: f64| RouteNode {
        service_point: true,
        ..node(id, x, y)
    };
    let nodes = vec![
        node("B", 0.0, 0.0),
        node("X", 0.0, 10.0),
        node("Y", 2.0, 10.0),
        waits("W1", 2.0, 0.0),
        waits("W2", 6.0, 0.0),
        waits("W3", 20.0, 0.0),
    ];
    let mut links = vec![
        link("BX", "B", "X"),
        link("XY", "X", "Y"),
        link("YW1", "Y", "W1"),
        link("BW2", "B", "W2"),
        link("BW3", "B", "W3"),
    ];
    let core_with = |links: &[RouteLink]| {
        let graph = RouteGraph::from_nodes_and_links(nodes.clone(), links);
        FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, Vec::new())
    };
    let robot = input(Uuid::new_v4(), 0.0, 0.0, true);
    let core = core_with(&links);
    assert_eq!(
        core.free_wait_node(&robot, std::slice::from_ref(&robot))
            .as_deref(),
        Some("W2"),
        "the straight run, not the long way round to W1"
    );
    links[4].cost = Some(3.0);
    let core = core_with(&links);
    assert_eq!(
        core.free_wait_node(&robot, std::slice::from_ref(&robot))
            .as_deref(),
        Some("W3"),
        "the link that costs less than its length"
    );
}

/// A robot done with its work that finds no free wait node frees one: an
/// idle robot of another model on a node its model may wait on, with a free
/// node of its own elsewhere, is sent there, and the robot takes the node it
/// left once it looks again. A robot of its own model is not moved, nor one
/// with nowhere else to go. See ADR-104.
#[test]
fn a_robot_with_no_free_wait_node_has_one_freed_by_a_robot_that_can_wait_elsewhere() {
    let mut core = work_wait_core();
    let (robot, lift, same) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    let robot_at_b = || of_model(Some("other"), input(robot, 20.0, 0.0, true));
    let d = core.begin_tick(&[
        robot_at_b(),
        of_model(Some("lift"), input(lift, 10.0, 0.0, true)),
        of_model(Some("other"), input(same, 35.0, 0.0, true)),
    ]);
    assert_eq!(
        wait_target(&d, lift).as_deref(),
        Some("A"),
        "the lift's own"
    );
    assert_eq!(wait_target(&d, same), None, "of its own model");
    assert_eq!(wait_target(&d, robot), None, "M is still stood on");
    let aside = d.dispatches.iter().find(|d| d.robot_id == lift).unwrap();
    core.confirm_dispatch(aside.task_uuid, lift);

    let ticks = WAIT_RETRY_MS / DEFAULT_TICK_DT_MS;
    let sent = (0..=ticks + 1).find_map(|_| {
        let d = core.begin_tick(&[
            robot_at_b(),
            of_model(Some("lift"), input(lift, 0.0, 0.0, false)),
            of_model(Some("other"), input(same, 35.0, 0.0, true)),
        ]);
        wait_target(&d, robot)
    });
    assert_eq!(sent.as_deref(), Some("M"), "the node the lift left");

    // The lift's own node taken: it has nowhere else, and stays.
    let mut core = work_wait_core();
    let on_a = Uuid::new_v4();
    let d = core.begin_tick(&[
        robot_at_b(),
        of_model(Some("lift"), input(lift, 10.0, 0.0, true)),
        of_model(Some("other"), input(same, 35.0, 0.0, true)),
        of_model(Some("lift"), input(on_a, 0.0, 0.0, true)),
    ]);
    assert!(d.dispatches.is_empty(), "{:?}", d.dispatches);
}

/// A robot that finds no free wait node stays, and looks again only after
/// the retry spell, not every tick. See ADR-104.
#[test]
fn a_robot_with_no_free_wait_node_looks_again_after_a_spell() {
    let mut core = work_wait_core();
    let (robot, on_m, on_c) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    let robot_at_b = || of_model(Some("other"), input(robot, 20.0, 0.0, true));
    let d = core.begin_tick(&[
        robot_at_b(),
        input(on_m, 10.0, 0.0, true),
        input(on_c, 35.0, 0.0, true),
    ]);
    assert!(d.dispatches.is_empty(), "{:?}", d.dispatches);

    // `on_c` takes work away: C is free, yet the robot waits out its spell.
    let ticks = WAIT_RETRY_MS / DEFAULT_TICK_DT_MS;
    let mut sent = None;
    for tick in 1..=ticks + 1 {
        let d = core.begin_tick(&[robot_at_b(), input(on_m, 10.0, 0.0, true)]);
        if let Some(node) = wait_target(&d, robot) {
            sent = Some((tick, node));
            break;
        }
    }
    let (tick, node) = sent.expect("sent once the spell is over");
    assert_eq!(node, "C");
    assert!(tick >= ticks - 1, "looked again too soon, at tick {tick}");
}

/// A wait node another robot stands on is passed over for the next nearest;
/// with none free the robot stays on its charger, and no alarm stands.
#[test]
fn a_wait_node_another_robot_stands_on_is_passed_over() {
    let mut core = wait_core();
    let (robot, at_m, at_a) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    let d = core.begin_tick(&[
        charge_input(robot, 20.0, 0.0, true, 0.95, vec![]),
        charge_input(at_m, 10.0, 0.0, true, 0.95, vec![]),
    ]);
    assert_eq!(d.dispatches.len(), 1, "{:?}", d.dispatches);
    assert_eq!(
        d.dispatches[0].spec.target.as_ref().map(TaskBinding::place),
        Some("A")
    );

    let mut core = wait_core();
    let d = core.begin_tick(&[
        charge_input(robot, 20.0, 0.0, true, 0.95, vec![]),
        charge_input(at_m, 10.0, 0.0, true, 0.95, vec![]),
        charge_input(at_a, 0.0, 0.0, true, 0.95, vec![]),
    ]);
    assert!(d.dispatches.is_empty(), "{:?}", d.dispatches);
    assert_eq!(core.active_alarms().count(), 0);
}

/// A wait node beside one another robot stands on is no freer than that
/// one: the robot would stand short of it while the other stays. Without
/// footprints the two do not interfere. See ADR-105.
#[test]
fn a_wait_node_beside_one_another_robot_stands_on_is_passed_over() {
    let mut nodes = vec![
        node("W1", 0.0, 0.0),
        node("W2", 2.0, 0.0),
        node("B", 20.0, 0.0),
        node("C", 45.0, 0.0),
    ];
    for n in &mut nodes {
        n.service_point = n.id != "B";
    }
    let graph = RouteGraph::from_nodes_and_links(
        nodes,
        &[
            two_way("W12", "W1", "W2"),
            two_way("W2B", "W2", "B"),
            two_way("BC", "B", "C"),
        ]
        .concat(),
    );
    let mut core = core_on_line(&graph, Vec::new());
    let (robot, on_w2) = (Uuid::new_v4(), Uuid::new_v4());
    let free = |core: &mut FleetCore, sized: fn(RobotInput) -> RobotInput| {
        let inputs = [
            sized(input(robot, 20.0, 0.0, true)),
            sized(input(on_w2, 2.0, 0.0, true)),
        ];
        core.refresh_node_pairs(&inputs);
        core.free_wait_node(&inputs[0], &inputs)
    };
    assert_eq!(free(&mut core, |i| i).as_deref(), Some("W1"));
    assert_eq!(
        free(&mut core, carrier).as_deref(),
        Some("C"),
        "W1 stands beside W2"
    );
}

/// When a robot reaches its service point and is held, the tick emits an
/// update-ready signal for Solution — **once**. No signal while it is still
/// driving there, and none repeated while its hold task waits to be confirmed.
#[test]
fn a_parked_robot_signals_solution_once() {
    use probe_host_interface::{HostOrder, OrderIntent};

    let mut core = core_with_service_points();
    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host.clone()));
    host.submit(HostOrder::from_intent(
        "SW-SIG",
        OrderIntent::SoftwareUpdate {
            release_id: "rel-9".to_owned(),
            robots: vec!["AMR-1".to_owned()],
        },
    ));

    let r1 = Uuid::new_v4();
    // Tick 1: driving to the service point — not parked yet, so no signal.
    let d1 = core.begin_tick(&[with_serial(input(r1, 0.0, 0.0, true), "AMR-1")]);
    assert!(
        d1.signals.is_empty(),
        "no signal until the robot has parked"
    );
    let nav_task = d1.dispatches[0].task_uuid;
    core.confirm_dispatch(nav_task, r1);

    // Tick 2: arrived (nav started then completed) → hold dispatched → signal.
    let d2 = core.begin_tick(&[with_serial(
        {
            let mut i = input(r1, -10.0, 0.0, true);
            i.task_events = vec![
                RobotTaskEvent::TaskStarted {
                    robot_id: r1,
                    task_id: nav_task,
                },
                RobotTaskEvent::TaskCompleted {
                    robot_id: r1,
                    task_id: nav_task,
                },
            ];
            i
        },
        "AMR-1",
    )]);
    assert_eq!(
        d2.signals,
        vec![UpdateReadySignal {
            robot_serial: "AMR-1".to_owned(),
            release_id: "rel-9".to_owned(),
            hold_ticket: d2.dispatches[0].task_uuid,
        }],
        "the ticket is the hold task's id"
    );

    // Tick 3: the hold task is still pending (never confirmed), so it is
    // offered again — but the readiness must not be announced twice.
    let d3 = core.begin_tick(&[with_serial(input(r1, -10.0, 0.0, true), "AMR-1")]);
    assert!(
        d3.signals.is_empty(),
        "the readiness is signalled once, not every tick the hold waits"
    );
}
