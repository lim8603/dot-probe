use super::super::keep_off::KeepOff;
use super::super::tests::{
    carrier, charge_input, core_on_line, core_with_service_points, core_with_world, handed_over,
    input, link, nav_mission_to, node, off_link, on_its_way, square_zone, two_way, wait_core,
    with_serial, work_wait_core,
};
use super::super::{
    CHARGE_WAITING_AFTER_MS, CHARGE_WAITING_CODE, CONTRACT_VERSION, DEFAULT_TICK_DT_MS, FleetCore,
    GiveWayTo, Interrupt, ParkMove, RobotInput, RouteGraph, TaskBinding, TickDecision,
    UpdateReadySignal, Uuid, WAIT_RETRY_MS, node_constraint,
};
use super::OthersEnds;
use probe_charger::StubCharger;
use probe_fleet_interface::{Capabilities, ReleaseHeld, RobotTaskEvent};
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
/// driving there, and none repeated on the next tick.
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

    // Tick 2: arrived (nav started then completed) → held → signal.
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
            robot_id: r1,
            release_id: "rel-9".to_owned(),
            hold_ticket: core.missions()[0].dag().tasks()[1].id().as_uuid(),
        }],
        "the ticket is the hold task's id"
    );

    // Tick 3: the robot stands held, and the readiness is not announced twice.
    let d3 = core.begin_tick(&[with_serial(input(r1, -10.0, 0.0, true), "AMR-1")]);
    assert!(
        d3.signals.is_empty(),
        "the readiness is signalled once, not every tick the robot is held"
    );
}

/// A line `A`-`B`-`C` driven both ways with a spur to `S` off `B` and no wait
/// node, an idle robot that can take no work at `B`, and one at `A`.
fn idle_on_the_only_way() -> (FleetCore, [RobotInput; 2]) {
    let graph = RouteGraph::from_nodes_and_links(
        vec![
            node("A", 0.0, 0.0),
            node("B", 10.0, 0.0),
            node("C", 20.0, 0.0),
            node("S", 10.0, 10.0),
        ],
        &[
            two_way("AB", "A", "B"),
            two_way("BC", "B", "C"),
            two_way("BS", "B", "S"),
        ]
        .concat(),
    );
    let idle = RobotInput {
        capabilities: Capabilities::new(),
        ..input(Uuid::new_v4(), 10.0, 0.0, true)
    };
    let going = input(Uuid::new_v4(), 0.0, 0.0, true);
    let robots = [idle, going].map(|robot| handed_over(robot, CONTRACT_VERSION, &[]));
    (core_on_line(&graph, Vec::new()), robots)
}

/// The place the idle robot of [`idle_on_the_only_way`] is sent once an order
/// for the other to drive past it is in, within `ticks` ticks, and whether that
/// order went out.
fn sent_out_of_the_way(core: &mut FleetCore, ticks: usize) -> (Option<String>, bool) {
    let (_, mut robots) = idle_on_the_only_way();
    // The idle robot looks for a wait node before the order comes in.
    core.begin_tick(&robots);
    core.finish_tick();
    let (mission, task) = nav_mission_to("C");
    core.submit_mission(mission).unwrap();
    let mut moved = None;
    for _ in 0..ticks {
        let d = core.begin_tick(&robots);
        for sent in &d.dispatches {
            core.confirm_dispatch(sent.task_uuid, sent.robot_id);
        }
        moved = moved.or(wait_target(&d, robots[0].robot_id));
        if let Some(sent) = d.dispatches.iter().find(|sent| sent.task_uuid == task) {
            robots[1].available = false;
            robots[1].reported_executing = Some(task);
            robots[1].route_next = Some(1);
            robots[1].release = sent.spec.released_until.map(ReleaseHeld::dispatched);
        }
        core.finish_tick();
    }
    (moved, robots[1].reported_executing.is_some())
}

/// An idle robot with no wait node to go to that stands on the only way of a
/// drive steps aside to a plain node, where the site lets robots do so: the
/// drive goes out and is not held behind it. On a site of wait nodes only, the
/// drive is held.
#[test]
fn an_idle_robot_with_no_wait_node_steps_aside_to_a_plain_node_for_a_drive() {
    let (mut core, _) = idle_on_the_only_way();
    assert_eq!(
        sent_out_of_the_way(&mut core, 5),
        (Some("S".to_owned()), true)
    );
    let (mut core, _) = idle_on_the_only_way();
    core.site.give_way_to = GiveWayTo::WaitNode;
    assert_eq!(sent_out_of_the_way(&mut core, 5), (None, false));
}

/// A line `Q`-`P`-`R` with a spur to a dock's entry node `E` off `P`, the dock
/// at `D`, and a wait node `W` past `R`.
fn dock_off_a_junction() -> RouteGraph {
    RouteGraph::from_nodes_and_links(
        vec![
            node("Q", -10.0, 0.0),
            node("P", 0.0, 0.0),
            node("R", 10.0, 0.0),
            node("E", 0.0, 10.0),
            RouteNode {
                constraints: vec![node_constraint::DOCK.to_owned()],
                ..node("D", 0.0, 13.0)
            },
            RouteNode {
                service_point: true,
                ..node("W", 20.0, 0.0)
            },
        ],
        &[
            two_way("QP", "Q", "P"),
            two_way("PR", "P", "R"),
            two_way("RW", "R", "W"),
            two_way("PE", "P", "E"),
            two_way("ED", "E", "D"),
        ]
        .concat(),
    )
}

/// A robot done with its work where robots come and go, a dock's entry node,
/// with every wait node taken, goes to a plain node out of the way, stays there
/// for as long as no wait node frees, and goes to the first that does. On a site
/// of wait nodes only it stays where its work ended.
#[test]
fn a_robot_done_with_its_work_leaves_a_docks_entry_node_for_a_plain_one() {
    let ticks = usize::try_from(2 * WAIT_RETRY_MS / DEFAULT_TICK_DT_MS).unwrap();
    let (robot, on_w) = (Uuid::new_v4(), Uuid::new_v4());
    let waiting = input(on_w, 20.0, 0.0, true);
    let mut core = core_on_line(&dock_off_a_junction(), Vec::new());
    let d = core.begin_tick(&[input(robot, 0.0, 10.0, true), waiting.clone()]);
    assert_eq!(wait_target(&d, robot).as_deref(), Some("P"));
    let task = d.dispatches[0].task_uuid;
    core.confirm_dispatch(task, robot);
    let mut arrived = input(robot, 0.0, 0.0, false);
    arrived.task_events = vec![RobotTaskEvent::TaskCompleted {
        robot_id: robot,
        task_id: task,
    }];
    core.begin_tick(&[arrived, waiting.clone()]);
    for _ in 0..ticks {
        let d = core.begin_tick(&[input(robot, 0.0, 0.0, true), waiting.clone()]);
        assert_eq!(wait_target(&d, robot), None, "it stays: {d:?}");
    }
    let sent = (0..ticks).find_map(|_| {
        let d = core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
        wait_target(&d, robot)
    });
    assert_eq!(sent.as_deref(), Some("W"));

    let mut core = core_on_line(&dock_off_a_junction(), Vec::new());
    core.site.give_way_to = GiveWayTo::WaitNode;
    for _ in 0..ticks {
        let d = core.begin_tick(&[input(robot, 0.0, 10.0, true), waiting.clone()]);
        assert_eq!(wait_target(&d, robot), None);
    }
}

/// The plain node a robot done with its work goes to is one it may be left at:
/// in no traffic zone, which it would keep others out of, inside no lane, which
/// it would close both ways, and off the ways of other robots.
#[test]
fn a_robot_done_with_its_work_rests_off_zones_lanes_and_others_ways() {
    let (robot, on_w, driving) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    let waiting = input(on_w, 20.0, 0.0, true);
    let sent = |core: &mut FleetCore, more: Option<RobotInput>| {
        let mut robots = vec![input(robot, 0.0, 10.0, true), waiting.clone()];
        robots.extend(more);
        let d = core.begin_tick(&robots);
        wait_target(&d, robot)
    };
    // `P` in a zone; `R` inside the lane from `P` to `W`.
    let mut core = core_on_line(&dock_off_a_junction(), vec![square_zone("Z", -2.0, 2.0)]);
    assert_eq!(sent(&mut core, None).as_deref(), Some("Q"));
    // `Q` and `P` on another robot's way.
    let mut core = core_on_line(&dock_off_a_junction(), Vec::new());
    core.routes
        .insert(driving, vec!["Q".into(), "P".into(), "E".into()]);
    let at_q = input(driving, -10.0, 0.0, false);
    assert_eq!(sent(&mut core, Some(at_q)), None);
}

/// A line `Q`-`P`-`R` with a spur to `S` off `P`, and as many chargers as
/// `chargers`, each on a spur off `P`, with no wait node.
fn chargers_off_a_junction(chargers: u32) -> FleetCore {
    let mut nodes = vec![
        node("Q", -10.0, 0.0),
        node("P", 0.0, 0.0),
        node("R", 10.0, 0.0),
        node("S", 0.0, -10.0),
    ];
    let mut links = [
        two_way("QP", "Q", "P"),
        two_way("PR", "P", "R"),
        two_way("PS", "P", "S"),
    ]
    .concat();
    for i in 0..chargers {
        let id = format!("K{i}");
        nodes.push(node(&id, f64::from(i) * 4.0, 8.0));
        links.extend(two_way(&format!("PK{i}"), "P", &id));
    }
    let mut core = core_on_line(&RouteGraph::from_nodes_and_links(nodes, &links), Vec::new())
        .with_energy_policy(0.3, 0.9);
    for i in 0..chargers {
        core = core.with_charger(Box::new(StubCharger::new(
            format!("dock-{i}"),
            (f64::from(i) * 4.0, 8.0),
            7_000.0,
        )));
    }
    core
}

/// A robot done charging with no wait node to go to stays on its charger while
/// nobody needs it, and once a robot low on charge waits for the charger, goes
/// to a plain node off that one's way to it, which is then sent to charge.
#[test]
fn a_charged_robot_leaves_its_charger_for_a_plain_node_once_another_waits_for_it() {
    let mut core = chargers_off_a_junction(1);
    let (done, low) = (Uuid::new_v4(), Uuid::new_v4());
    let on_k = |x, y, available| charge_input(done, x, y, available, 0.95, vec![]);
    let at_q = |battery| charge_input(low, -10.0, 0.0, true, battery, vec![]);
    for _ in 0..3 {
        let d = core.begin_tick(&[on_k(0.0, 8.0, true), at_q(0.8)]);
        core.finish_tick();
        assert_eq!(wait_target(&d, done), None, "nobody waits: {d:?}");
    }
    assert_eq!(core.active_alarms().count(), 0);
    let left = (0..3).find_map(|_| {
        let d = core.begin_tick(&[on_k(0.0, 8.0, true), at_q(0.2)]);
        core.finish_tick();
        for sent in &d.dispatches {
            core.confirm_dispatch(sent.task_uuid, sent.robot_id);
        }
        wait_target(&d, done)
    });
    assert_eq!(left.as_deref(), Some("R"), "not P, on the way of the other");
    let charged = (0..3).any(|_| {
        core.begin_tick(&[on_k(5.0, 0.0, false), at_q(0.2)]);
        core.finish_tick();
        core.charging_robots().contains(&low)
    });
    assert!(charged, "the charger is the other's");
}

/// Of two robots done charging, as many leave as robots wait for a charger.
#[test]
fn one_charged_robot_leaves_for_one_that_waits() {
    let mut core = chargers_off_a_junction(2);
    let (a, b, low) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    let robots = [
        charge_input(a, 0.0, 8.0, true, 0.95, vec![]),
        charge_input(b, 4.0, 8.0, true, 0.95, vec![]),
        charge_input(low, -10.0, 0.0, true, 0.2, vec![]),
    ];
    let mut left = std::collections::BTreeSet::new();
    for _ in 0..5 {
        let d = core.begin_tick(&robots);
        core.finish_tick();
        for sent in &d.dispatches {
            core.confirm_dispatch(sent.task_uuid, sent.robot_id);
            left.insert(sent.robot_id);
        }
    }
    assert_eq!(left.len(), 1, "one leaves");
    assert!(!left.contains(&low));
}

/// A robot done charging with nowhere to go, as on a site of wait nodes only,
/// stays on its charger: the alarm of the robot that waits for a charger names
/// it, and it is the one alarm that stands.
#[test]
fn a_charged_robot_with_nowhere_to_go_is_named_by_the_alarm_of_the_one_that_waits() {
    let mut core = chargers_off_a_junction(1);
    core.site.give_way_to = GiveWayTo::WaitNode;
    let (done, low) = (Uuid::new_v4(), Uuid::new_v4());
    let robots = [
        with_serial(charge_input(done, 0.0, 8.0, true, 0.95, vec![]), "DONE"),
        charge_input(low, -10.0, 0.0, true, 0.2, vec![]),
    ];
    core.begin_tick(&robots);
    core.finish_tick();
    core.clock.advance(CHARGE_WAITING_AFTER_MS).unwrap();
    let d = core.begin_tick(&robots);
    core.finish_tick();
    assert!(d.dispatches.is_empty(), "{d:?}");
    let alarms: Vec<_> = core.active_alarms().collect();
    assert_eq!(alarms.len(), 1, "{alarms:?}");
    assert_eq!(alarms[0].code.as_str(), CHARGE_WAITING_CODE);
    assert_eq!(alarms[0].source, low.to_string());
    assert_eq!(alarms[0].params["variant"], "no_free_charger");
    assert_eq!(alarms[0].params["holders"], "DONE");
    assert!(!alarms[0].params.contains_key("stuck"));
}

/// So does one that takes no work, and what keeps it is said with it.
#[test]
fn a_robot_that_takes_no_work_on_a_charger_is_named_by_the_alarm_of_the_one_that_waits() {
    let mut core = chargers_off_a_junction(1);
    let (off, low) = (Uuid::new_v4(), Uuid::new_v4());
    let mut stands = with_serial(charge_input(off, 0.0, 8.0, false, 0.95, vec![]), "OFF");
    stands.automatic = false;
    let robots = [stands, charge_input(low, -10.0, 0.0, true, 0.2, vec![])];
    core.begin_tick(&robots);
    core.finish_tick();
    core.clock.advance(CHARGE_WAITING_AFTER_MS).unwrap();
    core.begin_tick(&robots);
    let waits = |a: &&probe_alarm::Alarm| a.code.as_str() == CHARGE_WAITING_CODE;
    let alarm = core.active_alarms().find(waits).expect("it waits");
    assert_eq!(alarm.params["holders"], "OFF");
    assert_eq!(alarm.params["stuck"], "OFF (not_automatic)");
}

/// The end of a move of another robot that has yet to go out is no place to wait at, be it a
/// park or a rejoin.
#[test]
fn a_node_another_robots_move_is_to_end_on_is_passed_over() {
    for which in ["none", "park", "rejoin"] {
        let mut core = core_on_line(&dock_off_a_junction(), Vec::new());
        let robot = input(Uuid::new_v4(), 0.0, 10.0, true);
        let other = input(Uuid::new_v4(), -10.0, 0.0, false);
        let find = |core: &mut FleetCore| {
            let inputs = [robot.clone(), other.clone()];
            core.read_spots(&inputs);
            core.free_wait_node(&robot, &inputs)
        };
        let first = find(&mut core).expect("a place to wait at");
        let to_go = ParkMove {
            task: Uuid::new_v4(),
            node: first.clone(),
            accepted: false,
            keeps_off_ends: false,
            aside: false,
        };
        match which {
            "park" => core.park_moves.insert(other.robot_id, to_go),
            "rejoin" => core.rejoin_moves.insert(other.robot_id, to_go),
            _ => None,
        };
        let then = find(&mut core);
        assert_eq!(then.as_ref() == Some(&first), which == "none", "{which}");
    }
}

/// A node on the edge of a zone is no place to rest at: a robot there is read in the zone as
/// often as not.
#[test]
fn a_node_on_the_edge_of_a_zone_is_no_place_to_rest_at() {
    for (from, to, rests) in [
        (-2.0, 4.0, false),
        (0.0, 4.0, false),
        (-4.0, 0.0, false),
        (0.5, 4.0, true),
        (-4.0, -0.5, true),
    ] {
        let core = core_on_line(&dock_off_a_junction(), vec![square_zone("Z", from, to)]);
        let world = core.world.as_ref().expect("a world");
        let nodes = world.yield_nodes();
        let p = nodes.iter().find(|n| n.id == "P").expect("P");
        assert_eq!(world.rests_a_robot(p), rests, "{from} to {to}");
    }
}

/// A robot looks for a wait node neither past the end of a shut link it stands on, nor by a way
/// that leads over one.
#[test]
fn a_wait_node_is_reached_neither_along_a_shut_link_nor_over_it() {
    let wait = |id: &str, x: f64, y: f64| RouteNode {
        service_point: true,
        wait_models: Vec::new(),
        ..node(id, x, y)
    };
    let nodes = vec![
        node("A", 0.0, 0.0),
        node("M", 10.0, 0.0),
        wait("NEAR", 10.0, 10.0),
        wait("FAR", 0.0, -40.0),
    ];
    let links = [
        two_way("AM", "A", "M"),
        two_way("MN", "M", "NEAR"),
        two_way("AF", "A", "FAR"),
    ]
    .concat();
    let core = core_on_line(&RouteGraph::from_nodes_and_links(nodes, &links), Vec::new());
    let shut: KeepOff = std::iter::once(off_link("A", "M")).collect();
    // On the link, facing `M`, and at the node before it.
    for (x, off, to) in [
        (5.0, &KeepOff::new(), Some("NEAR")),
        (5.0, &shut, None),
        (0.0, &KeepOff::new(), Some("NEAR")),
        (0.0, &shut, Some("FAR")),
    ] {
        let robot = [input(Uuid::new_v4(), x, 0.0, true)];
        let found =
            core.free_wait_node_where(&robot[0], &robot, off, OthersEnds::Pass, |_, _| true);
        assert_eq!(found.as_deref(), to, "at {x}, off {off:?}");
    }
}
