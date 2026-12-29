use super::super::tests::noted;
use super::super::tests::{
    alarm_on, announcing, announcing_drive, any_robot, beside_the_link, charge_input,
    comms_lost_alarm, core_at_dock, core_at_dock_with, core_at_port, core_on_line,
    core_with_a_bowed_link, core_with_detour, core_with_detour_and_zones, core_with_ports,
    core_with_service_points, core_with_world, dispatched_route, dispatched_route_from,
    dispatched_route_of, dispatched_to, dock_status, door_graph, door_world, equipment,
    equipment_port, facing_back, fitted_input, handed_over, hold_release, input, labelled_port,
    line_route, line_world, link, loader, loads_sent, move_to, moves_sent, named_robot,
    nav_mission_to, node, off_graph_alarm, on_its_way, order_naming_a_robot, parts_of,
    payload_facts, pinned, pinned_steps_order, push_core, reach, refusal, rejoin_core, released,
    releasing, rf_loader, roll_robot, route_nodes, run_dispatches, run_sensed_order, sensing,
    sent_to, silent, square_zone, standing, steps_order, task_spec, through_the_ledger, tick,
    wait_core, with_drive_said, with_serial, with_upstream, world_without_a, zone_around_m,
    zone_band,
};
use super::super::tests::{
    cleared, door_core_sent_to_b, door_port, door_protocol, full_fidelity, line_graph, two_way,
};
use super::super::{
    AlarmGrade, Bound, CAPABILITY_MISSING_CODE, CHARGE_HELD_UNFIT_CODE, CONTRACT_VERSION,
    ContactOffset, DEFAULT_TICK_DT_MS, FleetCore, FleetPersistSnapshot, GradeTimes, HostOrderState,
    Interrupt, LoadAboard, Overrides, PAYLOAD_MISMATCH_CODE, PORT_PROTOCOL_MISSING_CODE,
    PinnedProtocol, ProtocolExecutor, REJOIN_AFTER_AUTO_MS, ROUTE_UNAVAILABLE_CODE, Reach,
    RobotInput, RouteGraph, STRANDED_ON_LINK_CODE, SitePolicy, TargetNaming, TaskBinding,
    TransferDirection, Uuid, WorldContext, ZoneTaxonomy, node_constraint,
};
use super::super::{DOOR_LEFT_OPEN_CODE, DoorNotLeftOpen, HandshakeCause, MissionState, ParkMove};
use super::super::{ROUTE_CHANGED_CODE, alarm_params};
use probe_charger::{ChargerStatus, StubCharger};
use probe_fleet_interface::ReleaseHeld;
use probe_fleet_interface::RobotTaskEvent;
use probe_fleet_interface::capability;
use probe_host_interface::{HostRejectionReason, HostSystem};
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::{Polygon, RouteLink, RouteNode, Zone};

/// A disabled zone **keeps its area and loses its rules**, so it drops out of
/// zone lookup.
#[test]
fn a_disabled_zone_keeps_its_area_and_loses_its_rules() {
    let mut off = square_zone("Z-off", 0.0, 10.0);
    off.enabled = false;
    let world = WorldContext::new(RouteGraph::default(), vec![off]);
    assert!(world.zones_of(1.0, 1.0).is_empty(), "no rule applies there");
}

/// A placement out of service **takes all of its ports with it**, even when
/// the port itself is on.
#[test]
fn a_placement_out_of_service_takes_its_ports_with_it() {
    let graph = RouteGraph::from_nodes_and_links(vec![node("N1", 0.0, 0.0)], &[]);
    let port = probe_world::Port {
        enabled: true,
        id: "P1".to_string(),
        label: None,
        node_id: "N1".to_string(),
        level: None,
        direction: probe_world::PortDirection::default(),
        equip_id: Some("EQ1".to_string()),
        direct_comm: None,
        comm_id: None,
        workspace: None,
        contact_offset: None,
        senses_payload: false,
    };
    let mut placement = equipment("EQ1");
    placement.enabled = false;
    let world = WorldContext::with_ports_and_equipment(graph, vec![], &[port], &[placement]);
    // An order naming the port no longer knows it: `node_of` returns the name unchanged.
    assert_eq!(world.node_of("P1"), "P1", "the port resolves to nothing");
}

/// A port whose contact node is off cannot be used: there is nowhere to stand.
#[test]
fn a_port_whose_contact_node_is_closed_is_unusable() {
    let mut stand = node("N1", 0.0, 0.0);
    stand.enabled = false;
    let graph = RouteGraph::from_nodes_and_links(vec![stand], &[]);
    let port = probe_world::Port {
        enabled: true,
        id: "P1".to_string(),
        label: None,
        node_id: "N1".to_string(),
        level: None,
        direction: probe_world::PortDirection::default(),
        equip_id: None,
        direct_comm: None,
        comm_id: None,
        workspace: None,
        contact_offset: None,
        senses_payload: false,
    };
    let world = WorldContext::with_ports(graph, vec![], &[port]);
    assert_eq!(world.node_of("P1"), "P1", "nowhere to stand, so no port");
}

/// A robot silent after its last report said it took a system reset keeps
/// its comms alarm, read as the restart: the restart may fail. One past the
/// danger threshold while it holds work reads as holding work first.
#[test]
fn a_robot_silent_after_a_system_reset_reads_as_restarting_and_still_alarms() {
    let mut core = core_with_world();
    core.set_comms_danger_after_ms(1_000);
    let (mission, task) = nav_mission_to("B");
    core.submit_mission(mission).unwrap();
    let holder = Uuid::new_v4();
    let idle = Uuid::new_v4();
    let decision = core.begin_tick(&[input(holder, 0.0, 0.0, true), input(idle, 5.0, 0.0, false)]);
    assert_eq!(decision.dispatches.len(), 1, "{decision:?}");
    core.confirm_dispatch(task, holder);
    core.finish_tick();

    let restarting = |robot| {
        let mut quiet = silent(robot);
        quiet.ending_for_system_reset = true;
        quiet
    };
    let read = |core: &FleetCore, robot| {
        comms_lost_alarm(core, robot).map(|a| (a.grade, a.params.get("variant").cloned()))
    };
    let restart = Some((AlarmGrade::Warning, Some("system_reset".to_owned())));
    core.begin_tick(&[restarting(holder), restarting(idle)]);
    core.finish_tick();
    assert_eq!(read(&core, idle), restart);
    assert_eq!(read(&core, holder), restart, "early");

    let ticks = usize::try_from(1_000 / DEFAULT_TICK_DT_MS).expect("a small count");
    for _ in 0..ticks {
        core.begin_tick(&[restarting(holder), restarting(idle)]);
        core.finish_tick();
    }
    assert_eq!(
        read(&core, holder),
        Some((AlarmGrade::Danger, Some("holding".to_owned())))
    );
    assert_eq!(read(&core, idle), restart, "holds nothing");
}

/// The tolerance is 1.5 times the model's longer side; a model with no size
/// gets the default.
#[test]
fn the_off_graph_tolerance_follows_the_robot_size() {
    let mut core = core_with_world();
    let sized = Uuid::new_v4();
    let unsized_robot = Uuid::new_v4();
    let mut big = input(sized, 5.0, 2.5, false);
    big.longer_side_m = Some(2.0);

    core.begin_tick(&[big, input(unsized_robot, 5.0, 2.5, false)]);
    assert!(
        off_graph_alarm(&core, sized).is_none(),
        "2.5 m is within 3 m"
    );
    assert!(
        off_graph_alarm(&core, unsized_robot).is_some(),
        "2.5 m is past 1 m"
    );
}

/// A changed tolerance is judged by from the next tick, whichever way it went.
#[test]
fn a_changed_off_graph_tolerance_is_judged_by_at_once() {
    let mut core = core_with_world();
    let (sized, unsized_robot) = (Uuid::new_v4(), Uuid::new_v4());
    let mut tick = |default_m, factor| {
        core.set_off_graph_tolerance(default_m, factor);
        let mut big = input(sized, 5.0, 2.5, false);
        big.longer_side_m = Some(2.0);
        core.begin_tick(&[big, input(unsized_robot, 5.0, 2.5, false)]);
        [sized, unsized_robot].map(|robot| off_graph_alarm(&core, robot).is_some())
    };
    assert_eq!(tick(1.0, 1.5), [false, true]);
    assert_eq!(tick(3.0, 1.0), [true, false]);
    assert_eq!(tick(1.0, 1.5), [false, true]);
}

/// A robot that has not localized is nowhere yet, not off the graph.
#[test]
fn a_robot_that_has_not_localized_is_not_judged_off_the_graph() {
    let mut core = core_with_world();
    let robot = Uuid::new_v4();
    let mut lost = input(robot, 5.0, 30.0, false);
    lost.localized = false;
    core.begin_tick(&[lost]);
    assert!(off_graph_alarm(&core, robot).is_none());
}

/// A zone a curved link bows into is kept out of though the chord misses it,
/// and one the chord crosses but the curve passes by is not; the stub is
/// handed the route along the curve. See ADR-096 D6.
#[test]
fn a_curved_link_is_judged_and_driven_along_its_curve() {
    let curving = || announcing_drive(input(Uuid::new_v4(), 0.0, 0.0, true), true);
    let below = zone_band("Z", ZoneTaxonomy::Restricted, -7.0, -4.0);
    assert_eq!(
        dispatched_route_of(&mut core_with_a_bowed_link(vec![below]), curving(), "B"),
        serde_json::json!(["A", "D", "B"]),
        "the curve runs through the zone"
    );
    let on_chord = zone_band("Z", ZoneTaxonomy::Restricted, -1.0, 1.0);
    let mut core = core_with_a_bowed_link(vec![on_chord]);
    let (mission, _) = nav_mission_to("B");
    core.submit_mission(mission).unwrap();
    let decision = core.begin_tick(&[curving()]);
    let spec = &decision.dispatches[0].spec;
    assert_eq!(
        spec.parameters["route"],
        serde_json::json!(["A", "B"]),
        "only the chord crosses it"
    );
    let points: Vec<[f64; 2]> =
        serde_json::from_value(spec.parameters["route_points"].clone()).unwrap();
    assert!(points.len() > 2, "{points:?}");
    assert_eq!(points.first(), Some(&[0.0, 0.0]));
    assert_eq!(points.last(), Some(&[20.0, 0.0]));
    assert!(
        points.iter().any(|p| p[1] < -5.0),
        "the points follow the bow"
    );
}

/// A robot that does not say it follows curves, or says it does not, is
/// planned the way round a curved link; one that says it does takes the
/// curve. Choosing where to send it goes by the way it can take. See ADR-096.
#[test]
fn a_robot_that_follows_no_curve_is_planned_around_one() {
    let robot = || input(Uuid::new_v4(), 0.0, 0.0, true);
    let around = serde_json::json!(["A", "D", "B"]);
    assert_eq!(
        dispatched_route_of(&mut core_with_a_bowed_link(vec![]), robot(), "B"),
        around,
        "it says nothing"
    );
    assert_eq!(
        dispatched_route_of(
            &mut core_with_a_bowed_link(vec![]),
            announcing_drive(robot(), false),
            "B"
        ),
        around,
        "it says it does not"
    );
    assert_eq!(
        dispatched_route_of(
            &mut core_with_a_bowed_link(vec![]),
            announcing_drive(robot(), true),
            "B"
        ),
        serde_json::json!(["A", "B"]),
        "it follows curves"
    );
    let core = core_with_a_bowed_link(vec![]);
    let world = core.world.as_ref().expect("a world");
    let cost = |follows_curves| {
        let reach = Reach {
            follows_curves,
            ..Reach::any()
        };
        world.route_for("A", "B", &reach).unwrap().total_cost
    };
    assert!(cost(false) > cost(true), "{} {}", cost(false), cost(true));
}

#[test]
fn a_route_keeps_out_of_a_safety_zone_and_no_move_ends_in_it() {
    let core = || core_with_detour_and_zones(|_| {}, vec![zone_around_m(ZoneTaxonomy::Safety)]);
    assert_eq!(
        dispatched_route(&mut core(), "B"),
        serde_json::json!(["A", "D", "B"])
    );
    let world = core().world.take().unwrap();
    assert_eq!(world.place_node("M"), None, "no move ends inside");
    assert!(world.route("A", "M").is_err());
    assert_eq!(
        dispatched_route_from(&mut core(), (10.0, 0.0), "B"),
        serde_json::json!(["M", "B"]),
        "a robot found inside may leave"
    );
}

#[test]
fn a_software_update_sits_out_of_a_zone_routes_keep_out_of() {
    for tag in [ZoneTaxonomy::Restricted, ZoneTaxonomy::Safety] {
        let core = core_with_detour_and_zones(
            |nodes| {
                nodes
                    .iter_mut()
                    .filter(|n| n.id == "M" || n.id == "D")
                    .for_each(|n| n.service_point = true);
            },
            vec![zone_around_m(tag)],
        );
        let world = core.world.as_ref().unwrap();
        assert_eq!(
            world.nearest_service_point("A", &Reach::any()),
            Some("D"),
            "{tag:?}"
        );
    }
    let open = core_with_detour(|nodes| {
        nodes
            .iter_mut()
            .filter(|n| n.id == "M" || n.id == "D")
            .for_each(|n| n.service_point = true);
    });
    assert_eq!(
        open.world
            .as_ref()
            .unwrap()
            .nearest_service_point("A", &Reach::any()),
        Some("M")
    );
}

#[test]
fn no_robot_waits_inside_a_zone_routes_keep_out_of() {
    for tag in [ZoneTaxonomy::Restricted, ZoneTaxonomy::Safety] {
        let core = core_with_detour_and_zones(
            |nodes| nodes.iter_mut().for_each(|n| n.service_point = true),
            vec![zone_around_m(tag)],
        );
        let world = core.world.as_ref().unwrap();
        let waits: Vec<&str> = world.wait_nodes().iter().map(|n| n.id.as_str()).collect();
        assert_eq!(waits, ["A", "B", "D"], "{tag:?}");
    }
}

#[test]
fn a_dispatch_goes_around_a_charging_only_node() {
    let mut core = core_with_detour(|nodes| {
        nodes[1].constraints = vec![node_constraint::CHARGING_ONLY.into()];
    });
    assert_eq!(
        dispatched_route(&mut core, "B"),
        serde_json::json!(["A", "D", "B"])
    );
}

#[test]
fn no_move_ends_and_no_robot_waits_on_a_no_stop_or_charging_only_node() {
    let mut nodes = vec![
        node("S1", 0.0, 0.0),
        node("S2", 10.0, 0.0),
        node("S3", 20.0, 0.0),
    ];
    nodes[0].constraints = vec![node_constraint::NO_STOP.into()];
    nodes[1].constraints = vec![node_constraint::CHARGING_ONLY.into()];
    for n in &mut nodes {
        n.service_point = true;
    }
    let world = WorldContext::new(RouteGraph::from_nodes_and_links(nodes, &[]), vec![]);
    assert_eq!(world.place_node("S1"), None);
    assert_eq!(world.place_node("S2"), None);
    assert_eq!(world.place_node("S3"), Some("S3"));
    let waits: Vec<&str> = world.wait_nodes().iter().map(|n| n.id.as_str()).collect();
    assert_eq!(waits, ["S3"]);
}

/// Work goes to the robot that reaches it soonest, not the first listed:
/// with a robot at each end of the line world, a drive to `B` goes to the
/// robot standing at `B`, listed second. A robot standing where no route
/// reaches the work is passed over for one a route reaches, though listed
/// first, and no alarm stands for a route not found. See ADR-109.
#[test]
fn work_goes_to_the_robot_that_reaches_it_soonest() {
    let mut core = core_with_world();
    let (mission, _) = nav_mission_to("B");
    core.submit_mission(mission).unwrap();
    let (at_a, at_b) = (Uuid::new_v4(), Uuid::new_v4());
    let d = core.begin_tick(&[input(at_a, 0.0, 0.0, true), input(at_b, 20.0, 0.0, true)]);
    assert_eq!(d.dispatches.len(), 1);
    assert_eq!(d.dispatches[0].robot_id, at_b, "the robot at B");

    let mut core = core_with_world();
    let (graph, zones) = line_world();
    let mut nodes: Vec<_> = graph.nodes().cloned().collect();
    nodes.push(node("I", 100.0, 0.0));
    let links = graph.links().to_vec();
    core.set_world(RouteGraph::from_nodes_and_links(nodes, &links), zones);
    let (mission, _) = nav_mission_to("B");
    core.submit_mission(mission).unwrap();
    let (islanded, at_a) = (Uuid::new_v4(), Uuid::new_v4());
    let d = core.begin_tick(&[
        input(islanded, 100.0, 0.0, true),
        input(at_a, 0.0, 0.0, true),
    ]);
    assert_eq!(d.dispatches.len(), 1);
    assert_eq!(d.dispatches[0].robot_id, at_a, "the robot a route reaches");
    assert!(
        !core
            .active_alarms()
            .any(|a| a.code.as_str() == ROUTE_UNAVAILABLE_CODE),
        "no route was looked for in vain"
    );
}

/// A robot on `A` (0, 0) → `B` (10, 0), limited to 0.2 m/s, inside a zone
/// routes keep out of round both, is estimated for the work at `G`
/// (10, 10) as it is planned: the rest of the slow link, the turn at `B`
/// and the way on. So estimated, a robot at `F` (40, 10) outside the zone
/// is the quicker and takes the work. A restricted and a safety zone
/// alike. See ADR-109.
#[test]
fn a_link_start_inside_a_zone_kept_out_of_is_estimated_as_it_is_planned() {
    for tag in [ZoneTaxonomy::Restricted, ZoneTaxonomy::Safety] {
        let nodes = vec![
            node("A", 0.0, 0.0),
            node("B", 10.0, 0.0),
            node("G", 10.0, 10.0),
            node("F", 40.0, 10.0),
        ];
        let links = [
            RouteLink {
                speed_limit: Some(0.2),
                ..link("AB", "A", "B")
            },
            link("BG", "B", "G"),
            link("FG", "F", "G"),
        ];
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);
        let zone = Zone {
            polygon: Polygon::new(vec![[-1.0, -1.0], [11.0, -1.0], [11.0, 1.0], [-1.0, 1.0]]),
            tags: vec![tag],
            ..square_zone("K", 0.0, 0.0)
        };
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph, vec![zone]);
        core.set_drive_times(GradeTimes {
            by_time: true,
            ..GradeTimes::default()
        });
        let r = input(Uuid::new_v4(), 5.0, 0.0, true);
        let s = input(Uuid::new_v4(), 40.0, 10.0, true);
        {
            let world = core.world.as_ref().expect("a world");
            let reach = Reach::of(&r);
            let back = world.costs_back("G", world.closed_toward("G", &reach), &reach);
            let exits = world.exits(&r, Bound::To("G"));
            let estimated = world.cost_from(&exits, "G", &reach, &back).expect("a way");
            let travel = world.travel(&reach);
            let planned = world
                .graph
                .time_to_far_end(("A", "B"), 5.0, &travel, &world.costing.busy.seconds)
                .expect("a link")
                + world
                    .quickest_route_arriving(("A", "B"), "G", &reach)
                    .expect("a route")
                    .total_cost;
            assert!(
                (estimated - planned).abs() < 1e-6,
                "{tag:?}: estimated {estimated}, planned {planned}"
            );
        }
        let (mission, _) = nav_mission_to("G");
        core.submit_mission(mission).unwrap();
        let d = core.begin_tick(&[r, s.clone()]);
        assert_eq!(d.dispatches.len(), 1, "{tag:?}: {d:?}");
        assert_eq!(d.dispatches[0].robot_id, s.robot_id, "{tag:?}");
    }
}

/// An idle robot in the way of the one moved aside is moved in turn, to a
/// wait node off that one's way, and the one already moving is not moved
/// again: a row of idle robots clears one after another.
#[test]
fn idle_robots_in_a_row_are_moved_one_after_another() {
    let (mut core, going) = on_its_way(push_core(), "B");
    let (first, second) = (Uuid::new_v4(), Uuid::new_v4());
    let d = core.begin_tick(&[
        input(going, 0.0, 0.0, false),
        input(first, 10.0, 0.0, true),
        input(second, 10.0, 10.0, true),
    ]);
    assert_eq!(moves_sent(&d, first), ["W2"], "W1 is taken by the second");
    let move_aside = d.dispatches.iter().find(|d| d.robot_id == first).unwrap();
    core.confirm_dispatch(move_aside.task_uuid, first);

    let d = core.begin_tick(&[
        input(going, 0.0, 0.0, false),
        input(first, 10.0, 0.0, false),
        input(second, 10.0, 10.0, true),
    ]);
    assert_eq!(moves_sent(&d, second), ["W3"], "off the first's way to W2");
    assert_eq!(moves_sent(&d, first), Vec::<String>::new());
}

/// A robot on its way to a wait node that is turning on the spot at a node,
/// facing along none of its links, is not called back for work until it
/// faces one: stopped mid-turn, its pose may have drifted off the node,
/// facing no link, where it can set off for nothing.
#[test]
fn a_robot_turning_on_a_node_is_called_back_once_it_faces_a_link() {
    let mut core = wait_core();
    let robot = Uuid::new_v4();
    let d = core.begin_tick(&[charge_input(robot, 20.0, 0.0, true, 0.95, vec![])]);
    let wait = d.dispatches[0].task_uuid;
    core.confirm_dispatch(wait, robot);
    let (mission, _) = nav_mission_to("A");
    core.submit_mission(mission).unwrap();
    let mut turning = charge_input(robot, 10.0, 0.0, false, 0.95, vec![]);
    turning.theta = 2.0;
    let world = core.world.as_ref().expect("a world");
    assert!(world.turning_on_a_node(&turning));
    assert!(!world.starts(&turning).is_empty(), "it could set off now");
    let d = core.begin_tick(std::slice::from_ref(&turning));
    assert!(
        !sent_to(&d, robot, &Interrupt::CancelTask { task_id: wait }),
        "{:?}",
        d.interrupts
    );
    let mut facing = turning;
    facing.theta = std::f64::consts::PI;
    let d = core.begin_tick(std::slice::from_ref(&facing));
    assert!(
        sent_to(&d, robot, &Interrupt::CancelTask { task_id: wait }),
        "{:?}",
        d.interrupts
    );
}

/// A robot stopped on the edge of a node's arrival radius, a hair outside
/// it and turned across the link it came along for its next one, sets off
/// from that node, as one standing at it: read as on the link, it would face
/// across it and could set off for none. Halfway along the link, turned the
/// same, it still can set off for none.
#[test]
fn a_robot_turned_on_the_edge_of_a_node_sets_off_from_it() {
    let core = wait_core();
    let world = core.world.as_ref().expect("a world");
    let mut robot = charge_input(Uuid::new_v4(), 10.0 - 0.21, 0.0, false, 0.95, vec![]);
    robot.theta = std::f64::consts::FRAC_PI_2;
    assert_eq!(world.starts(&robot), vec![("M".to_owned(), 0.0)]);
    robot.position = (15.0, 0.0);
    assert!(world.starts(&robot).is_empty());
}

/// A pick at an equipment port carries the work there, resolved from the
/// world: the contact node, the protocol with the port's timeouts written in
/// under the pinned digest, the radio address. The
/// drive to the port carries the same block, so the robot knows to stop at
/// the entry node for the handshake (ADR-094).
#[test]
fn a_pick_at_an_equipment_port_carries_the_work_there() {
    use probe_host_interface::HostStepKind::Pick;
    let mut core = core_at_port(equipment_port(ProtocolExecutor::Robot), vec![pinned("p-1")]);
    steps_order(&mut core, "MES-EQ", vec![(Pick, "P-RACK")]);
    core.begin_tick(&[rf_loader(Uuid::new_v4(), 0.0)]);

    let step = task_spec(&core, 1)
        .equipment
        .expect("the pick works the port");
    assert_eq!(
        task_spec(&core, 0).equipment.as_ref(),
        Some(&step),
        "the drive carries the work ahead"
    );
    assert_eq!(step.equipment_id, "EQ-1");
    assert_eq!(step.port, "P-RACK");
    assert_eq!(step.contact_node, "B");
    assert_eq!(step.level, Some(2));
    assert_eq!(step.direction, Some(TransferDirection::Receive));
    assert_eq!(step.comm_id.as_deref(), Some("RF-7"));
    assert_eq!(step.retries, 2, "the port's own retry count");
    assert_eq!(
        step.protocol.as_ref().and_then(|p| p.body.pause_limit_s),
        Some(90),
        "the port's own pause limit, written into the body it runs"
    );
    let protocol = step.protocol.expect("the robot runs the port's protocol");
    assert_eq!(protocol.body.stages[0].timeout_s, 30);
    assert_eq!(protocol.body.stages[1].timeout_s, 240);
    assert_eq!(protocol.digest, pinned("p-1").digest);
}

/// Other work at the same stand before the pick does not part the drive from
/// it: the drive still carries the pick's work, so the robot stops at the entry
/// node for the handshake instead of driving into the dock.
#[test]
fn work_before_the_pick_at_the_same_port_keeps_the_drive_carrying_it() {
    use probe_host_interface::HostStepKind::{Pick, WorkInstruction};
    let mut core = core_at_port(equipment_port(ProtocolExecutor::Robot), vec![pinned("p-1")]);
    steps_order(
        &mut core,
        "MES-WI",
        vec![(WorkInstruction, "P-RACK"), (Pick, "P-RACK")],
    );
    let mut robot = rf_loader(Uuid::new_v4(), 0.0);
    robot
        .capabilities
        .add(capability::WORK_INSTRUCTION_EXECUTION);
    core.begin_tick(&[robot]);

    let step = task_spec(&core, 2)
        .equipment
        .expect("the pick works the port");
    assert_eq!(
        task_spec(&core, 0).equipment.as_ref(),
        Some(&step),
        "the drive carries the work ahead"
    );
}

/// A drop hands the payload over.
#[test]
fn a_drop_hands_the_payload_over() {
    use probe_host_interface::HostStepKind::Drop;
    let mut core = core_at_port(equipment_port(ProtocolExecutor::Robot), vec![pinned("p-1")]);
    // A drop first names the robot holding the payload (ADR-035 A2-4).
    pinned_steps_order(&mut core, "MES-DR", "R-1", vec![(Drop, "P-RACK")]);
    core.begin_tick(&[with_serial(rf_loader(Uuid::new_v4(), 0.0), "R-1")]);

    let step = task_spec(&core, 1).equipment.unwrap();
    assert_eq!(step.direction, Some(TransferDirection::Deliver));
}

/// Where the Fleet runs the handshake, the robot is given the port but no
/// protocol to run.
#[test]
fn a_port_the_fleet_runs_gives_the_robot_no_protocol() {
    use probe_host_interface::HostStepKind::Pick;
    let mut core = core_at_port(equipment_port(ProtocolExecutor::Fleet), vec![pinned("p-1")]);
    steps_order(&mut core, "MES-FL", vec![(Pick, "P-RACK")]);
    core.begin_tick(&[loader(Uuid::new_v4(), 0.0)]);

    let step = task_spec(&core, 1).equipment.unwrap();
    assert_eq!(step.port, "P-RACK");
    assert_eq!(step.protocol, None);
}

/// A port's offset from its contact node reaches the robot as it was
/// measured: it is taken against the dock, so no placement angle turns it.
/// See ADR-094.
#[test]
fn a_ports_contact_offset_reaches_the_robot_unturned() {
    use probe_host_interface::HostStepKind::Pick;
    let mut port = equipment_port(ProtocolExecutor::Robot);
    port.contact_offset = Some(probe_world::ContactOffset {
        x: 0,
        y: -40,
        z: 1250,
    });
    let placement: probe_world::Equipment = serde_json::from_value(serde_json::json!({
        "id": "EQ-1",
        "equipment_type": "stocker",
        "pose": { "x": 20.0, "y": 0.0, "theta": std::f64::consts::FRAC_PI_2 },
    }))
    .unwrap();
    let mut core = core_with_world();
    let (graph, zones) = line_world();
    core.install_world(
        WorldContext::with_ports_and_equipment(graph, zones, &[port], &[placement])
            .with_protocols(vec![pinned("p-1")]),
    );
    steps_order(&mut core, "MES-CO", vec![(Pick, "P-RACK")]);
    core.begin_tick(&[rf_loader(Uuid::new_v4(), 0.0)]);

    let step = task_spec(&core, 1)
        .equipment
        .expect("the pick works the port");
    assert_eq!(
        step.contact_offset,
        Some(ContactOffset {
            x_mm: 0,
            y_mm: -40,
            z_mm: 1250
        })
    );
}

/// A pick at an equipment port goes out once the drive to it is done, with
/// the port's protocol and nothing waiting: the dock is the layout's entry
/// link, which the promotion gate checks. See ADR-094.
#[test]
fn a_pick_at_a_port_goes_out_once_the_drive_is_done() {
    use probe_host_interface::HostStepKind::Pick;
    let mut core = core_at_port(equipment_port(ProtocolExecutor::Robot), vec![pinned("p-1")]);
    steps_order(&mut core, "MES-NP", vec![(Pick, "P-RACK")]);
    let robot = Uuid::new_v4();

    let d1 = core.begin_tick(&[rf_loader(robot, 0.0)]);
    let drive = d1.dispatches[0].task_uuid;
    core.confirm_dispatch(drive, robot);
    core.finish_tick();
    let mut arrived = rf_loader(robot, 20.0);
    arrived.task_events.push(RobotTaskEvent::TaskStarted {
        robot_id: robot,
        task_id: drive,
    });
    arrived.task_events.push(RobotTaskEvent::TaskCompleted {
        robot_id: robot,
        task_id: drive,
    });
    let d2 = core.begin_tick(&[arrived]);
    let pick = d2
        .dispatches
        .iter()
        .find(|d| d.spec.task_type == "pick")
        .expect("the pick goes out");
    let step = pick.spec.equipment.as_ref().expect("with the port's work");
    assert!(step.protocol.is_some());
    assert_eq!(core.active_alarms().count(), 0, "nothing waits");
}

/// A pick whose port runs a protocol the world has no body for is not sent,
/// nor is the drive to it: a drive carrying no step would read as work
/// without a handshake and go into the dock. Both wait with an alarm and go
/// once a world carrying the body is in.
#[test]
fn a_pick_whose_protocol_body_is_missing_waits_with_an_alarm() {
    use probe_host_interface::HostStepKind::Pick;
    let mut core = core_at_port(equipment_port(ProtocolExecutor::Robot), Vec::new());
    steps_order(&mut core, "MES-MS", vec![(Pick, "P-RACK")]);
    let robot = Uuid::new_v4();
    let alarm_up = |core: &FleetCore| {
        core.active_alarms()
            .any(|a| a.code.as_str() == PORT_PROTOCOL_MISSING_CODE)
    };

    let d1 = core.begin_tick(&[rf_loader(robot, 0.0)]);
    assert!(d1.dispatches.is_empty(), "the drive to the port is held");
    assert!(alarm_up(&core));
    core.finish_tick();

    let d3 = core.begin_tick(&[rf_loader(robot, 0.0)]);
    assert!(
        d3.dispatches.is_empty(),
        "still held while the body is missing"
    );
    assert!(alarm_up(&core));
    core.finish_tick();

    // The world promoted again carries the body. It is reserved, as a world
    // that arrives while work runs is, and the waiting mission does not hold
    // it off.
    let (graph, zones) = line_world();
    let mut parts = parts_of(graph, zones);
    parts.ports = vec![equipment_port(ProtocolExecutor::Robot)];
    parts.protocols = vec![pinned("p-1")];
    core.reserve_world(parts);
    let d4 = core.begin_tick(&[rf_loader(robot, 0.0)]);
    assert!(
        !core.world_reserved(),
        "the world with the body is in place"
    );
    assert_eq!(d4.dispatches.len(), 1);
    assert_eq!(d4.dispatches[0].spec.task_type, "navigate");
    assert!(
        d4.dispatches[0]
            .spec
            .equipment
            .as_ref()
            .is_some_and(|s| s.protocol.is_some())
    );
    assert!(!alarm_up(&core));
}

/// An order is refused when no robot carries the PIO module its port's
/// protocol medium asks for, and taken when one does.
#[test]
fn a_pick_at_an_rf_port_needs_a_robot_with_an_rf_module() {
    use probe_host_interface::HostStepKind::Pick;
    let mut core = core_at_port(equipment_port(ProtocolExecutor::Robot), vec![pinned("p-1")]);
    let host = steps_order(&mut core, "MES-NOPIO", vec![(Pick, "P-RACK")]);
    core.begin_tick(&[loader(Uuid::new_v4(), 0.0)]);
    assert_eq!(
        refusal(&host, "MES-NOPIO"),
        HostRejectionReason::NoCapableRobot
    );

    let mut core = core_at_port(equipment_port(ProtocolExecutor::Robot), vec![pinned("p-1")]);
    let host = steps_order(&mut core, "MES-PIO", vec![(Pick, "P-RACK")]);
    core.begin_tick(&[rf_loader(Uuid::new_v4(), 0.0)]);
    assert!(
        host.status_of("MES-PIO")
            .is_some_and(|r| r.state != HostOrderState::Rejected)
    );
}

/// Equipment that trades no signals asks no PIO module of the robot: a loader
/// without one is sent an order that picks there, and one that drops there
/// too, the protocol saying no way and the port no address. See ADR-085.
#[test]
fn a_port_over_no_medium_needs_no_robot_pio_module() {
    use probe_host_interface::HostStepKind::{Drop, Pick};
    let mut signal_less = pinned("p-1");
    signal_less.medium = "NONE".to_owned();
    let mut port = equipment_port(ProtocolExecutor::Robot);
    port.comm_id = None;
    let orders = [
        ("MES-NONE-PICK", vec![(Pick, "P-RACK")]),
        ("MES-NONE-DROP", vec![(Pick, "P-RACK"), (Drop, "P-RACK")]),
    ];
    for (order, steps) in orders {
        let mut core = core_at_port(port.clone(), vec![signal_less.clone()]);
        assert_eq!(
            core.world.as_ref().unwrap().pio_capability_of("P-RACK"),
            None
        );
        let host = steps_order(&mut core, order, steps);
        let next = core.begin_tick(&[loader(Uuid::new_v4(), 0.0)]);
        assert!(
            host.status_of(order)
                .is_some_and(|r| r.state != HostOrderState::Rejected),
            "{order}: {:?}",
            host.status_of(order)
        );
        assert_eq!(next.dispatches.len(), 1, "{order}");
    }
}

/// A door's port hands nothing over, whichever side runs its protocol: no payload is picked
/// up or put down there.
#[test]
fn a_doors_port_takes_and_gives_no_payload() {
    let mut by_fleet = door_port("P-F", "D1");
    if let Some(runs) = by_fleet.direct_comm.as_mut() {
        runs.executor = ProtocolExecutor::Fleet;
    }
    let ports = [door_port("P-R", "D1"), by_fleet];
    let world = WorldContext::with_ports(door_graph(), vec![], &ports)
        .with_protocols(vec![door_protocol("door", "RF")]);
    for port in ["P-R", "P-F"] {
        for to_robot in [true, false] {
            assert!(!world.port_takes(port, to_robot), "{port} {to_robot}");
        }
    }
    assert!(world.port_takes("A", false), "no port");
}

/// A protocol that hands payloads out of the equipment: its material signal
/// is expected on before the transfer.
fn handing_out(id: &str) -> PinnedProtocol {
    let mut protocol = pinned(id);
    protocol.body.signals.equipment_to_robot = vec![probe_world::protocol::Signal {
        bit: 0,
        name: "MAT".to_owned(),
        behavior: "STATE_MIRROR".to_owned(),
        role: Some(probe_world::protocol::SignalRole::Material),
    }];
    protocol.body.stages[0].expect = vec!["MAT".to_owned()];
    protocol
}

/// A drop at a port whose protocol only hands payloads out is refused at
/// the door, rather than sent to wait out the handshake; a pick there is
/// taken.
#[test]
fn a_drop_at_a_port_that_only_hands_payloads_out_is_refused() {
    use probe_host_interface::HostStepKind::{Drop, Pick};
    let mut core = core_at_port(
        equipment_port(ProtocolExecutor::Robot),
        vec![handing_out("p-1")],
    );
    let host = steps_order(&mut core, "MES-WAY", vec![(Drop, "P-RACK")]);
    core.begin_tick(&[rf_loader(Uuid::new_v4(), 0.0)]);
    assert_eq!(
        refusal(&host, "MES-WAY"),
        HostRejectionReason::PortDirectionMismatch
    );

    let mut core = core_at_port(
        equipment_port(ProtocolExecutor::Robot),
        vec![handing_out("p-1")],
    );
    let host = steps_order(&mut core, "MES-PICK", vec![(Pick, "P-RACK")]);
    core.begin_tick(&[rf_loader(Uuid::new_v4(), 0.0)]);
    assert!(
        host.status_of("MES-PICK")
            .is_some_and(|r| r.state != HostOrderState::Rejected)
    );
}

/// A work instruction at a port runs no handshake, so it asks nothing of the
/// robot's PIO modules; only the port's picks and drops do.
#[test]
fn an_instruction_at_an_rf_port_does_not_need_a_robot_pio_module() {
    use probe_host_interface::HostStepKind::WorkInstruction;
    let mut core = core_at_port(equipment_port(ProtocolExecutor::Robot), vec![pinned("p-1")]);
    let host = steps_order(&mut core, "MES-WI-P", vec![(WorkInstruction, "P-RACK")]);
    let mut able = input(Uuid::new_v4(), 0.0, 0.0, true);
    able.capabilities
        .add(capability::WORK_INSTRUCTION_EXECUTION);

    core.begin_tick(&[able]);

    assert_eq!(
        host.status_of("MES-WI-P").expect("a verdict").state,
        HostOrderState::Processing
    );
    assert_eq!(core.missions().len(), 1);
    assert!(task_spec(&core, 1).equipment.is_none());
}

/// The robot that takes a mission's first drive is held to its pick, so the
/// drive already goes to a robot with the module, not to a nearer one
/// without it.
#[test]
fn the_first_drive_of_a_mission_goes_to_a_robot_that_can_talk_to_its_port() {
    use probe_host_interface::HostStepKind::Pick;
    let mut core = core_at_port(equipment_port(ProtocolExecutor::Robot), vec![pinned("p-1")]);
    steps_order(&mut core, "MES-FIRST", vec![(Pick, "P-RACK")]);
    let near = Uuid::new_v4();
    let able = Uuid::new_v4();

    let d1 = core.begin_tick(&[loader(near, 18.0), rf_loader(able, 0.0)]);

    assert_eq!(d1.dispatches.len(), 1);
    assert_eq!(d1.dispatches[0].robot_id, able);
}

/// A port whose handshake the Fleet runs asks nothing of the robot's modules.
#[test]
fn a_port_the_fleet_runs_needs_no_robot_module() {
    use probe_host_interface::HostStepKind::Pick;
    let mut core = core_at_port(equipment_port(ProtocolExecutor::Fleet), vec![pinned("p-1")]);
    let host = steps_order(&mut core, "MES-FLPIO", vec![(Pick, "P-RACK")]);
    let d1 = core.begin_tick(&[loader(Uuid::new_v4(), 0.0)]);
    assert!(
        host.status_of("MES-FLPIO")
            .is_some_and(|r| r.state != HostOrderState::Rejected)
    );
    assert_eq!(d1.dispatches.len(), 1);
}

/// What kind of place an id names is a fact of the design: a port switched
/// off is still a port, a floor spot is a port with no equipment, and
/// anything else is taken as a node.
#[test]
fn a_place_is_bound_by_what_the_design_says_it_is() {
    let graph = RouteGraph::from_nodes_and_links(vec![node("B", 20.0, 0.0)], &[]);
    let mut off = labelled_port("P-OFF", "Off");
    off.enabled = false;
    off.equip_id = Some("EQ-1".to_owned());
    let floor = labelled_port("P-FLOOR", "Floor");
    let world = WorldContext::with_ports(graph, vec![], &[off, floor]);

    assert_eq!(world.node_of("P-OFF"), "P-OFF", "not usable now");
    assert_eq!(
        world.binding_of("P-OFF"),
        TaskBinding::Port {
            equipment_id: Some("EQ-1".to_owned()),
            port: "P-OFF".to_owned(),
        }
    );
    assert_eq!(
        world.binding_of("P-FLOOR"),
        TaskBinding::Port {
            equipment_id: None,
            port: "P-FLOOR".to_owned(),
        }
    );
    assert_eq!(world.binding_of("B"), TaskBinding::node("B"));
}

/// A site that contracts on ids does not read labels.
#[test]
fn a_port_label_is_refused_under_id_naming() {
    use probe_host_interface::HostStepKind::Pick;
    let mut core = core_with_ports(&[labelled_port("P-RACK", "Rack A")]);
    core.set_site_policy(SitePolicy {
        order_targets: TargetNaming::Id,
        ..SitePolicy::default()
    });
    let host = steps_order(&mut core, "MES-PI", vec![(Pick, "Rack A")]);

    core.begin_tick(&[loader(Uuid::new_v4(), 0.0)]);

    assert_eq!(
        refusal(&host, "MES-PI"),
        HostRejectionReason::DestinationUnavailable
    );
}

/// A label two ports carry says nothing about which one.
#[test]
fn a_label_two_ports_carry_is_refused() {
    use probe_host_interface::HostStepKind::Pick;
    let mut core = core_with_ports(&[
        labelled_port("P-RACK-1", "Rack A"),
        labelled_port("P-RACK-2", "Rack A"),
    ]);
    let host = steps_order(&mut core, "MES-PA", vec![(Pick, "Rack A")]);

    core.begin_tick(&[loader(Uuid::new_v4(), 0.0)]);

    assert_eq!(
        refusal(&host, "MES-PA"),
        HostRejectionReason::DestinationUnavailable
    );
}

/// A drive no route reaches from where its robot stands is not sent; it
/// waits with an alarm and goes once a route exists.
#[test]
fn a_drive_with_no_route_waits_and_goes_once_one_exists() {
    use probe_host_interface::{HostOrder, OrderIntent};
    let mut core = core_with_world();
    let (graph, zones) = line_world();
    // An island a robot can stand on, linked to nothing.
    let mut nodes: Vec<_> = graph.nodes().cloned().collect();
    nodes.push(node("I", 100.0, 0.0));
    let links = graph.links().to_vec();
    core.set_world(RouteGraph::from_nodes_and_links(nodes, &links), zones);
    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host.clone()));
    host.submit(HostOrder::from_intent(
        "MES-RU",
        OrderIntent::Move {
            destination: "B".to_owned(),
            robot: None,
        },
    ));
    let robot = Uuid::new_v4();
    let alarm_up = |core: &FleetCore| {
        core.active_alarms()
            .any(|a| a.code.as_str() == ROUTE_UNAVAILABLE_CODE)
    };

    let held = core.begin_tick(&[input(robot, 100.0, 0.0, true)]);
    assert!(held.dispatches.is_empty(), "sent with no route");
    assert!(alarm_up(&core));
    assert_eq!(core.missions().len(), 1, "the order was taken");

    // A tick that does not plan the drive (its robot is out of the pool) has
    // found no route either: the alarm stands.
    let skipped = core.begin_tick(&[input(robot, 100.0, 0.0, false)]);
    assert!(skipped.dispatches.is_empty());
    assert!(alarm_up(&core), "the waiting drive still has no route");

    let sent = core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
    assert_eq!(sent.dispatches.len(), 1);
    assert!(sent.dispatches[0].spec.parameters.contains_key("route"));
    assert!(!alarm_up(&core));
}

/// A sensor that reads the payload gone in the middle of an order is the
/// order's to answer at its drop, not a mismatch between orders.
#[test]
fn a_sensor_reading_mid_order_is_left_to_the_order() {
    let (kinds, _) = run_sensed_order(false);
    assert!(kinds.contains(&"drop".to_owned()), "{kinds:?}");
}

/// A robot that reports a step under way, even one the fleet holds no
/// mission for, may be mid-transfer: its sensor is not read against the
/// fleet's memory until it reports none.
#[test]
fn a_robot_reporting_a_step_under_way_is_not_judged() {
    let mut core = core_with_world();
    let robot = Uuid::new_v4();
    let mut busy = sensing(robot, 0.0, Some(true));
    busy.reported_task = Some(Uuid::new_v4());
    core.begin_tick(&[busy]);
    core.finish_tick();
    assert!(standing(&core, PAYLOAD_MISMATCH_CODE, robot).is_none());

    core.begin_tick(&[sensing(robot, 0.0, Some(true))]);
    assert!(standing(&core, PAYLOAD_MISMATCH_CODE, robot).is_some());
}

/// A robot starts each task told what it carries: not known before the pick,
/// the order's payload once it is picked, and empty after a drop the
/// equipment's handshake took, into the next order too.
#[test]
fn a_task_starts_with_the_load_the_robot_was_left_with() {
    use probe_host_interface::HostStepKind::{Drop, Move, Pick};
    let mut core = core_at_port(equipment_port(ProtocolExecutor::Robot), vec![pinned("p-1")]);
    let robot = Uuid::new_v4();
    steps_order(&mut core, "MES-PD", vec![(Pick, "M"), (Drop, "P-RACK")]);
    let loads = loads_sent(&run_dispatches(&mut core, &[rf_loader(robot, 0.0)]));
    let picked = loads
        .iter()
        .position(|(kind, _)| kind == "pick")
        .expect("a pick");
    assert!(
        loads[..=picked]
            .iter()
            .all(|(_, load)| *load == LoadAboard::Unknown),
        "{loads:?}"
    );
    let laden = LoadAboard::Laden(vec![probe_fleet_interface::AboardPayload::named("pallet")]);
    assert!(
        loads[picked + 1..].iter().all(|(_, load)| *load == laden),
        "{loads:?}"
    );
    assert!(loads.iter().any(|(kind, _)| kind == "drop"), "{loads:?}");

    steps_order(&mut core, "MES-MV", vec![(Move, "A")]);
    let next = loads_sent(&run_dispatches(&mut core, &[rf_loader(robot, 20.0)]));
    assert_eq!(next[0].1, LoadAboard::Empty, "{next:?}");
}

/// What a robot is told it carries into the move after its drop at a port that runs
/// `protocol`.
fn load_after_a_drop(protocol: PinnedProtocol) -> LoadAboard {
    use probe_host_interface::HostStepKind::{Drop, Move, Pick};
    let mut core = core_at_port(equipment_port(ProtocolExecutor::Robot), vec![protocol]);
    let robot = Uuid::new_v4();
    steps_order(
        &mut core,
        "MES-PD",
        vec![(Pick, "M"), (Drop, "P-RACK"), (Move, "A")],
    );
    let loads = loads_sent(&run_dispatches(&mut core, &[rf_loader(robot, 0.0)]));
    loads.last().expect("the last move").1.clone()
}

/// A drop is known to have emptied the robot where the equipment traded signals over it.
/// Equipment that trades none has a protocol for its stages all the same, and confirms
/// nothing.
#[test]
fn only_equipment_that_trades_signals_confirms_a_drop() {
    assert_eq!(load_after_a_drop(pinned("p-1")), LoadAboard::Empty);
    let silent = PinnedProtocol {
        medium: "NONE".to_owned(),
        ..pinned("p-1")
    };
    assert_eq!(load_after_a_drop(silent), LoadAboard::Unknown);
}

/// A restart brings back the robots the ledger last left carrying a payload:
/// they take only work pinned to them, as before it.
#[test]
fn a_restart_brings_back_the_robots_left_laden() {
    use probe_host_interface::HostStepKind::Pick;
    let mut core = core_with_world();
    let robot = Uuid::new_v4();
    core.restore(FleetPersistSnapshot {
        laden: vec![robot],
        ..FleetPersistSnapshot::default()
    });
    assert!(core.carrying_robots().contains(&robot));
    steps_order(&mut core, "MES-PICK", vec![(Pick, "M")]);
    let decision = core.begin_tick(&[with_serial(loader(robot, 10.0), "R-1")]);
    assert!(decision.dispatches.is_empty(), "{:?}", decision.dispatches);
}

/// The robot that takes a mission's first leg is held to all of it, so a
/// robot that can drive but not lift is not given the drive to a pick, even
/// standing nearer; a robot that can do the whole mission is.
#[test]
fn a_mission_goes_to_a_robot_that_can_do_all_of_it() {
    use probe_host_interface::HostStepKind::Pick;
    let mut core = core_with_world();
    let driver = Uuid::new_v4();
    let lifter = Uuid::new_v4();
    steps_order(&mut core, "MES-P", vec![(Pick, "B")]);
    let decision = core.begin_tick(&[input(driver, 10.0, 0.0, true), loader(lifter, 0.0)]);
    let robots: Vec<Uuid> = decision.dispatches.iter().map(|d| d.robot_id).collect();
    assert_eq!(robots, [lifter], "{:?}", decision.dispatches);
}

/// A software update goes to its robot even while the fleet gives that robot
/// no new work for its software, as the update is how it is put right; a
/// move pinned to another robot held back the same way waits.
#[test]
fn a_software_update_reaches_a_robot_held_back_for_its_contract() {
    use probe_host_interface::{HostOrder, OrderIntent};
    let mut core = core_with_service_points();
    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host.clone()));
    host.submit(HostOrder::from_intent(
        "SW-1",
        OrderIntent::SoftwareUpdate {
            release_id: "rel-42".to_owned(),
            robots: vec!["AMR-1".to_owned()],
        },
    ));
    host.submit(HostOrder::moving("MV-1", "B").pinned_to(Some("AMR-2".to_owned())));
    let r1 = Uuid::new_v4();
    let r2 = Uuid::new_v4();
    let behind = |robot, x, serial| {
        with_serial(
            handed_over(
                input(robot, x, 0.0, true),
                probe_fleet_interface::CONTRACT_VERSION + 1,
                &[],
            ),
            serial,
        )
    };
    let decision = core.begin_tick(&[behind(r1, 0.0, "AMR-1"), behind(r2, 20.0, "AMR-2")]);

    assert_eq!(core.missions().len(), 2);
    let robots: Vec<Uuid> = decision.dispatches.iter().map(|d| d.robot_id).collect();
    assert_eq!(robots, [r1], "{:?}", decision.dispatches);
}

/// A dispatch names the route as node ids and the layout it was planned on,
/// a task that does not drive the layout alone. See ADR-087.
#[test]
fn a_dispatch_names_its_route_and_layout() {
    use probe_host_interface::HostStepKind::Pick;
    let mut bare = core_at_port(equipment_port(ProtocolExecutor::Robot), vec![pinned("p-1")]);
    steps_order(&mut bare, "MES-RN", vec![(Pick, "P-RACK")]);
    let decision = bare.begin_tick(&[rf_loader(Uuid::new_v4(), 0.0)]);
    assert_eq!(
        decision.dispatches[0].spec.layout, None,
        "a world with no map names none"
    );

    let mut core = core_with_world();
    let (graph, zones) = line_world();
    core.install_world(
        WorldContext::with_ports(graph, zones, &[equipment_port(ProtocolExecutor::Robot)])
            .with_protocols(vec![pinned("p-1")])
            .on_map("F1"),
    );
    steps_order(&mut core, "MES-RL", vec![(Pick, "P-RACK")]);
    let robot = Uuid::new_v4();
    let decision = core.begin_tick(&[rf_loader(robot, 0.0)]);
    let drive = &decision.dispatches[0].spec;
    assert_eq!(drive.route.first().map(String::as_str), Some("A"));
    assert_eq!(drive.route.last().map(String::as_str), Some("B"));
    assert_eq!(drive.attempt, 1);
    let layout = core.layout().expect("the world has a layout");
    assert_eq!(
        drive.layout,
        Some(probe_fleet_interface::LayoutRef {
            map: layout.map.clone(),
            hash: layout.hash.clone(),
        })
    );
    let pick = task_spec(&core, 1);
    assert!(pick.route.is_empty(), "not planned yet");
    assert_eq!(pick.layout, drive.layout);
}

/// The fleet's own drives, to a charger and to a park node, name the layout
/// their route was planned on as a mission's do: a robot refuses a route with
/// none. See ADR-087.
#[test]
fn the_fleets_own_drives_name_the_layout_of_their_route() {
    let mut core = core_with_world();
    let (graph, zones) = line_world();
    core.install_world(
        WorldContext::with_ports(graph, zones, &[equipment_port(ProtocolExecutor::Robot)])
            .with_protocols(vec![pinned("p-1")])
            .on_map("F1"),
    );
    let mut core = core
        .with_charger(Box::new(StubCharger::new("EQ-1", (21.0, 0.0), 7_000.0)))
        .with_energy_policy(0.3, 0.9);
    let layout = core.layout_ref();
    assert!(layout.is_some(), "the world has a layout");

    let robot = Uuid::new_v4();
    let d = core.begin_tick(&[fitted_input(robot, 0.0, 0.0, true, 0.2, vec![])]);
    let to_charger = &d.dispatches[0].spec;
    assert_eq!(to_charger.task_type, "navigate");
    assert!(!to_charger.route.is_empty(), "planned");
    assert_eq!(to_charger.layout, layout, "to the charger");
    let nav = d.dispatches[0].task_uuid;
    core.confirm_dispatch(nav, robot);
    let arrived = RobotTaskEvent::TaskCompleted {
        robot_id: robot,
        task_id: nav,
    };
    let d = core.begin_tick(&[fitted_input(robot, 20.0, 0.0, true, 0.2, vec![arrived])]);
    let charge = &d.dispatches[0].spec;
    assert_eq!(charge.task_type, "charge");
    assert_eq!(charge.layout, layout, "the charge, for its contact node");

    let mut core = core_with_world();
    let (graph, zones) = line_world();
    core.install_world(WorldContext::new(graph, zones).on_map("F1"));
    let layout = core.layout_ref();
    let (graph, zones) = world_without_a("M");
    core.reserve_world(parts_of(graph, zones));
    let d = core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
    let park = &d.dispatches[0].spec;
    assert!(!park.route.is_empty(), "planned");
    assert_eq!(park.layout, layout, "to a park node");
}

/// A robot that has switched on another layout than the fleet's, or none,
/// is given no work, as it would refuse a dispatch planned on the fleet's;
/// once it switches the fleet's on, the work goes out.
#[test]
fn a_robot_on_another_layout_is_given_no_work_until_it_switches() {
    use probe_fleet_interface::{CONTRACT_VERSION, LAYOUT_MISMATCH, LayoutRef, LayoutSlot};
    let mut core = core_with_world();
    let (graph, zones) = line_world();
    core.install_world(WorldContext::new(graph, zones).on_map("F1"));
    let layout = core.layout().expect("the world has a layout").clone();
    let (mission, task) = nav_mission_to("M");
    core.submit_mission(mission).unwrap();
    let robot = Uuid::new_v4();
    let on = |hash: Option<&str>| {
        let mut r = handed_over(input(robot, 0.0, 0.0, true), CONTRACT_VERSION, &[]);
        r.handover.report.layout_active = Some(LayoutSlot {
            layout: hash.map(|hash| LayoutRef {
                map: layout.map.clone(),
                hash: hash.into(),
            }),
        });
        r
    };
    for active in [Some("an-older-hash"), None] {
        let decision = core.begin_tick(&[on(active)]);
        core.finish_tick();
        assert!(decision.dispatches.is_empty(), "{active:?}");
        if let Some(init) = decision.inits.first() {
            assert_eq!(init.not_ready, [LAYOUT_MISMATCH]);
        }
    }
    let decision = core.begin_tick(&[on(Some(&layout.hash))]);
    assert_eq!(decision.dispatches.len(), 1);
    assert_eq!(decision.dispatches[0].task_uuid, task);
}

/// A PIO module on the roster that the robot does not announce keeps the
/// work that needs it away from the robot, under an alarm; fitted, the work
/// goes out and the alarm clears.
#[test]
fn a_fitted_capability_the_robot_lacks_keeps_the_work_that_needs_it_away() {
    use probe_fleet_interface::CONTRACT_VERSION;
    use probe_host_interface::HostStepKind::Pick;
    let mut core = core_at_port(equipment_port(ProtocolExecutor::Robot), vec![pinned("p-1")]);
    steps_order(&mut core, "MES-FIT", vec![(Pick, "P-RACK")]);
    let robot = Uuid::new_v4();
    let unfitted = handed_over(
        rf_loader(robot, 0.0),
        CONTRACT_VERSION,
        &[capability::LOAD_HANDLING],
    );
    let decision = core.begin_tick(&[unfitted]);
    core.finish_tick();
    assert!(decision.dispatches.is_empty());
    let alarm = standing(&core, CAPABILITY_MISSING_CODE, robot).expect("raised");
    assert_eq!(alarm.params["capabilities"], capability::PIO_RF);

    let fitted = handed_over(
        rf_loader(robot, 0.0),
        CONTRACT_VERSION,
        &[capability::LOAD_HANDLING, capability::PIO_RF],
    );
    let decision = core.begin_tick(&[fitted]);
    assert_eq!(decision.dispatches.len(), 1);
    assert!(standing(&core, CAPABILITY_MISSING_CODE, robot).is_none());
}

/// A robot fitted for a charger it works itself is still not sent to one whose
/// dock its model cannot drive, and the alarm says it is the dock, not the
/// fitting. Where its charge contacts sit is the robot's own business: a robot
/// whose transfer face points away from the dock is sent like any other.
#[test]
fn a_charger_in_a_dock_the_robot_cannot_drive_is_passed_over() {
    use probe_fleet_interface::{AnnouncedDrive, CONTRACT_VERSION, Kinematics};
    let charging = |robot: Uuid, kinematics: Kinematics, sides: &[i32]| {
        let mut input = handed_over(
            fitted_input(robot, 0.0, 0.0, true, 0.2, vec![]),
            CONTRACT_VERSION,
            &[capability::PIO_RF, capability::CHARGE_CONTACTOR],
        );
        input.handover.announce.as_mut().expect("announced").drive = Some(AnnouncedDrive {
            follows_curves: false,
            joins_links: false,
            stops_on_links: false,
            takes_speed_caps: true,
            kinematics,
            transfer_sides_mrad: sides.to_vec(),
            depart_mrad: 87,
        });
        input
    };
    let core_at_docked_charger = |posture: f64| {
        core_at_dock_with(
            equipment_port(ProtocolExecutor::Robot),
            vec![pinned("p-1")],
            posture,
        )
        .with_charger(Box::new(StubCharger::new("EQ-1", (21.5, 0.0), 7_000.0)))
        .with_energy_policy(0.3, 0.9)
    };
    let sideways = std::f64::consts::FRAC_PI_2;

    let mut core = core_at_docked_charger(sideways);
    let robot = Uuid::new_v4();
    let d = core.begin_tick(&[charging(robot, Kinematics::Differential, &[])]);
    assert!(d.dispatches.is_empty(), "{:?}", d.dispatches);
    assert_eq!(dock_status(&core), ChargerStatus::Available);
    let alarm = standing(&core, CHARGE_HELD_UNFIT_CODE, robot).expect("raised");
    assert_eq!(alarm.params["variant"], "dock");

    for (posture, kinematics, sides) in [
        (sideways, Kinematics::Mecanum, &[][..]),
        (0.0, Kinematics::Differential, &[3142][..]),
    ] {
        let mut core = core_at_docked_charger(posture);
        let robot = Uuid::new_v4();
        let d = core.begin_tick(&[charging(robot, kinematics, sides)]);
        assert_eq!(d.dispatches.len(), 1, "{kinematics:?} {sides:?}");
        assert_eq!(dock_status(&core), ChargerStatus::Reserved);
        assert!(standing(&core, CHARGE_HELD_UNFIT_CODE, robot).is_none());
    }
}

/// A differential loader that announced its transfer faces at `sides`
/// (mrad).
fn docking_loader(robot: Uuid, x: f64, sides: &[i32]) -> RobotInput {
    use probe_fleet_interface::{AnnouncedDrive, CONTRACT_VERSION, Kinematics};
    let mut robot = handed_over(
        loader(robot, x),
        CONTRACT_VERSION,
        &[capability::LOAD_HANDLING],
    );
    robot.handover.announce.as_mut().expect("announced").drive = Some(AnnouncedDrive {
        follows_curves: false,
        joins_links: false,
        stops_on_links: false,
        takes_speed_caps: true,
        kinematics: Kinematics::Differential,
        transfer_sides_mrad: sides.to_vec(),
        depart_mrad: 87,
    });
    robot
}

/// An order into a dock no robot's model can drive is refused as having no
/// capable robot; a robot that does not say how it drives is not judged.
#[test]
fn an_order_into_a_dock_no_robot_can_drive_is_refused() {
    use probe_host_interface::HostStepKind::Pick;
    let mut core = core_at_dock();
    let host = steps_order(&mut core, "MES-REAR", vec![(Pick, "P-DOCK")]);
    core.begin_tick(&[docking_loader(Uuid::new_v4(), 0.0, &[3142])]);
    assert_eq!(
        refusal(&host, "MES-REAR"),
        HostRejectionReason::NoCapableRobot
    );

    let mut core = core_at_dock();
    let host = steps_order(&mut core, "MES-FRONT", vec![(Pick, "P-DOCK")]);
    core.begin_tick(&[docking_loader(Uuid::new_v4(), 0.0, &[])]);
    assert!(
        host.status_of("MES-FRONT")
            .is_some_and(|r| r.state != HostOrderState::Rejected)
    );

    let mut core = core_at_dock();
    let host = steps_order(&mut core, "MES-SILENT", vec![(Pick, "P-DOCK")]);
    core.begin_tick(&[loader(Uuid::new_v4(), 0.0)]);
    assert!(
        host.status_of("MES-SILENT")
            .is_some_and(|r| r.state != HostOrderState::Rejected)
    );
}

/// Work into a dock goes to a robot whose model can drive it, passing over a
/// nearer one that cannot.
#[test]
fn work_into_a_dock_passes_over_a_robot_that_cannot_drive_it() {
    use probe_host_interface::HostStepKind::Pick;
    let mut core = core_at_dock();
    steps_order(&mut core, "MES-DOCK", vec![(Pick, "P-DOCK")]);
    let (rear, front) = (Uuid::new_v4(), Uuid::new_v4());
    let robots = [
        docking_loader(rear, 19.0, &[3142]),
        docking_loader(front, 0.0, &[]),
    ];
    let mut decision = core.begin_tick(&robots);
    for _ in 0..3 {
        if !decision.dispatches.is_empty() {
            break;
        }
        core.finish_tick();
        decision = core.begin_tick(&robots);
    }
    assert!(!decision.dispatches.is_empty(), "the work went out");
    assert!(decision.dispatches.iter().all(|d| d.robot_id == front));
}

/// The fleet assigns a dock by the faces the robot announced last: a robot whose faces
/// were set anew gets the work it could not do before, and no more of the work it could.
#[test]
fn work_into_a_dock_follows_the_faces_a_robot_announces_anew() {
    use probe_host_interface::HostStepKind::Pick;
    let (near, far) = (Uuid::new_v4(), Uuid::new_v4());
    let goes_to = |faces: [&[i32]; 2]| {
        let mut core = core_at_dock();
        steps_order(&mut core, "MES-DOCK", vec![(Pick, "P-DOCK")]);
        // Neither faces the dock until `near` and `far` announce `faces`.
        let before = [
            docking_loader(near, 19.0, &[3142]),
            docking_loader(far, 0.0, &[1571]),
            // Fits the dock, so the order is taken, but is out of service.
            RobotInput {
                silent: true,
                ..docking_loader(Uuid::new_v4(), 5.0, &[])
            },
        ];
        for _ in 0..3 {
            let decision = core.begin_tick(&before);
            assert!(decision.dispatches.is_empty(), "no robot fits the dock");
            core.finish_tick();
        }
        let mut after = before;
        after[0] = docking_loader(near, 19.0, faces[0]);
        after[1] = docking_loader(far, 0.0, faces[1]);
        for robot in &mut after[..2] {
            robot.handover.announcement += 1;
        }
        for _ in 0..4 {
            let decision = core.begin_tick(&after);
            if let Some(sent) = decision.dispatches.first() {
                return Some(sent.robot_id);
            }
            core.finish_tick();
        }
        None
    };
    assert_eq!(goes_to([&[0], &[1571]]), Some(near));
    assert_eq!(goes_to([&[3142], &[0, 1571]]), Some(far));
}

/// A transport naming a type the solution does not declare is refused; with
/// no declaration sent, payload types are not judged and it is taken.
#[test]
fn a_transport_of_an_undeclared_payload_type_is_refused() {
    let mut core = core_with_world();
    core.set_payload_facts(payload_facts());
    let host = with_upstream(&mut core, "MES-DRUM");
    host.submit(probe_host_interface::HostOrder::new(
        "MES-DRUM2",
        "M",
        "B",
        "drum",
    ));
    core.begin_tick(&[any_robot(0.0)]);
    assert_eq!(
        refusal(&host, "MES-DRUM2"),
        HostRejectionReason::UnknownPayloadType
    );

    let mut core = core_with_world();
    let host = with_upstream(&mut core, "MES-UNJUDGED");
    core.begin_tick(&[roll_robot(0.0)]);
    assert!(
        host.status_of("MES-UNJUDGED")
            .is_some_and(|r| r.state != HostOrderState::Rejected)
    );
}

/// A robot whose model cannot work a dock still takes a work instruction at
/// its port, done at the entry node: only a pick or a drop goes into a dock,
/// so only those ask the robot to drive it, at intake and at allocation.
#[test]
fn a_work_instruction_at_a_dock_asks_nothing_of_how_the_robot_docks() {
    use probe_host_interface::HostStepKind::{Pick, WorkInstruction};
    let rear = |robot: Uuid| {
        let mut input = docking_loader(robot, 0.0, &[3142]);
        input
            .capabilities
            .add(capability::WORK_INSTRUCTION_EXECUTION);
        input
    };

    let mut core = core_at_dock();
    let host = steps_order(&mut core, "MES-WI-REAR", vec![(WorkInstruction, "P-DOCK")]);
    let robot = Uuid::new_v4();
    let decision = core.begin_tick(&[rear(robot)]);
    assert!(
        host.status_of("MES-WI-REAR")
            .is_some_and(|r| r.state != HostOrderState::Rejected),
        "taken"
    );
    let drive = decision
        .dispatches
        .iter()
        .find(|d| d.robot_id == robot)
        .expect("given to the robot");
    assert_eq!(
        drive.spec.target.as_ref().map(TaskBinding::place),
        Some("B")
    );

    // A pick at the same port still drives into the dock and is refused.
    let mut core = core_at_dock();
    let host = steps_order(&mut core, "MES-PICK-REAR", vec![(Pick, "P-DOCK")]);
    core.begin_tick(&[rear(Uuid::new_v4())]);
    assert_eq!(
        refusal(&host, "MES-PICK-REAR"),
        HostRejectionReason::NoCapableRobot
    );
}

/// The drive to a dock's entry node for work done outside it keeps its route
/// on the task, so a restart takes back the route the robot was sent rather
/// than one into the dock.
#[test]
fn a_drive_sent_to_the_entry_node_keeps_its_route() {
    use probe_host_interface::HostStepKind::WorkInstruction;
    let mut core = core_at_dock();
    steps_order(&mut core, "MES-WI-ROUTE", vec![(WorkInstruction, "P-DOCK")]);
    let mut robot = loader(Uuid::new_v4(), 0.0);
    robot
        .capabilities
        .add(capability::WORK_INSTRUCTION_EXECUTION);
    let decision = core.begin_tick(std::slice::from_ref(&robot));
    let drive = decision
        .dispatches
        .iter()
        .find(|d| d.robot_id == robot.robot_id)
        .expect("dispatched");
    core.confirm_dispatch(drive.task_uuid, robot.robot_id);

    let task = core
        .find_task_mut(drive.task_uuid)
        .expect("the drive's task");
    assert_eq!(task.route().last().map(String::as_str), Some("B"));
}

/// An order that names a robot is judged by that robot alone: naming a
/// rear-faced robot for a dock driven into forwards is refused, though a
/// front-faced one stands by, and nothing goes out; naming the front-faced
/// one goes out to it.
#[test]
fn an_order_naming_a_robot_is_judged_by_that_robot_alone() {
    use probe_host_interface::HostStepKind::Pick;
    let named = |core: &mut FleetCore, external_id: &str, serial: &str| {
        let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        let mut order = probe_host_interface::HostOrder::new(external_id, "M", "B", "pallet");
        order.steps = vec![probe_host_interface::HostOrderStep::new(Pick, "P-DOCK")];
        order.robot = Some(serial.to_owned());
        host.submit(order);
        host
    };
    let (rear, front) = (Uuid::new_v4(), Uuid::new_v4());
    let robots = [
        with_serial(docking_loader(rear, 19.0, &[3142]), "AMR-REAR"),
        with_serial(docking_loader(front, 0.0, &[]), "AMR-FRONT"),
    ];

    let mut core = core_at_dock();
    let host = named(&mut core, "MES-PIN-REAR", "AMR-REAR");
    let decision = core.begin_tick(&robots);
    assert_eq!(
        refusal(&host, "MES-PIN-REAR"),
        HostRejectionReason::NoCapableRobot
    );
    assert!(decision.dispatches.is_empty());

    let mut core = core_at_dock();
    let host = named(&mut core, "MES-PIN-FRONT", "AMR-FRONT");
    let decision = core.begin_tick(&robots);
    assert!(
        host.status_of("MES-PIN-FRONT")
            .is_some_and(|r| r.state != HostOrderState::Rejected)
    );
    assert!(decision.dispatches.iter().all(|d| d.robot_id == front));
}

/// A copy of the failure that ended a robot's earlier task, landing while the
/// robot drives another, leaves the work under way, its route and its traffic
/// state as they are.
#[test]
fn a_late_copy_of_an_ended_tasks_failure_leaves_the_next_task_alone() {
    let mut core = core_with_world();
    let robot = Uuid::new_v4();
    let idle = input(robot, 0.0, 0.0, true);
    let failed = |task| RobotTaskEvent::TaskFailed {
        door: None,
        robot_id: robot,
        task_id: task,
        error: "navigation_failed".into(),
        handshake: None,
        attempt: 0,
    };
    let (first, t1) = nav_mission_to("B");
    core.submit_mission(first).unwrap();
    let decision = core.begin_tick(std::slice::from_ref(&idle));
    assert!(decision.dispatches.iter().any(|d| d.task_uuid == t1));
    core.confirm_dispatch(t1, robot);
    core.finish_tick();
    let mut end = input(robot, 0.0, 0.0, true);
    end.task_events = vec![failed(t1)];
    core.begin_tick(&[end]);
    core.finish_tick();

    let (second, t2) = nav_mission_to("M");
    core.submit_mission(second).unwrap();
    let decision = core.begin_tick(std::slice::from_ref(&idle));
    assert!(decision.dispatches.iter().any(|d| d.task_uuid == t2));
    core.confirm_dispatch(t2, robot);
    core.finish_tick();
    let before = core
        .route_of(robot)
        .expect("the second task drives")
        .to_vec();

    let mut replay = input(robot, 0.0, 0.0, false);
    replay.task_events = vec![failed(t1)];
    let decision = core.begin_tick(&[replay]);
    assert_eq!(core.robot_of_task(t2), Some(robot));
    assert_eq!(core.route_of(robot), Some(before.as_slice()));
    assert!(
        !decision
            .interrupts
            .iter()
            .any(|i| i.robot_id == robot && matches!(i.interrupt, Interrupt::Resume)),
        "no release of a hold the route still needs"
    );
}

/// A start toward a port is chosen by the way to the node the port stands at,
/// from a node the robot stands at or from along the link it stands on; a
/// route taken back for work at a port, such as a pick the robot drives into
/// its dock itself, ends at that node.
#[test]
fn a_start_toward_a_port_is_chosen_by_the_way_to_its_node() {
    let mut core = core_with_ports(&[labelled_port("P-B", "dock B")]);
    let robot = Uuid::new_v4();
    assert_eq!(
        core.plan_from(&input(robot, 0.0, 0.0, true), Uuid::new_v4(), "P-B"),
        Ok(vec!["A".to_owned(), "M".to_owned(), "B".to_owned()]),
        "a route taken back to a port"
    );
    let world = core.world.as_ref().expect("a world");
    assert_eq!(
        world.start_toward(&input(robot, 0.0, 0.0, true), "P-B"),
        Some(("A".to_owned(), None)),
        "at a node"
    );
    assert_eq!(
        world.start_toward(&input(robot, 4.0, 0.0, true), "P-B"),
        Some(("M".to_owned(), Some("A".to_owned()))),
        "on the link A-M, facing M"
    );
}

/// A link counts as stood on within the network's node arrival radius, as the
/// robot judges it: half a metre beside the link, facing along it, a robot
/// would have to cross open ground to join it, so it waits under the alarm.
#[test]
fn a_robot_beside_a_link_beyond_the_arrival_radius_is_not_on_it() {
    let mut core = beside_the_link();
    let (mission, _) = nav_mission_to("G");
    core.submit_mission(mission).unwrap();
    let robot = Uuid::new_v4();
    let decision = core.begin_tick(&[input(robot, 5.0, -0.5, true)]);
    core.finish_tick();
    assert!(decision.dispatches.is_empty(), "{decision:?}");
    assert!(alarm_on(&core, STRANDED_ON_LINK_CODE, robot));
}

/// A robot that joins links sets off along the link it stands on and is told
/// so: its route starts at that link's start node, behind it. Here the way
/// back to A along a link driven backwards is the cheaper, so it backs there
/// without turning. A robot that does not join links drives straight for its
/// first node, facing it, so it is never sent back along a link driven
/// backwards from mid-way: it goes on to B.
#[test]
fn a_robot_that_joins_links_is_routed_from_the_link_it_stands_on() {
    use probe_world::LinkDrive;
    let mut backing = link("BA", "B", "A");
    backing.drive = Some(LinkDrive {
        orientation: std::f64::consts::PI,
        ..LinkDrive::default()
    });
    let graph = RouteGraph::from_nodes_and_links(
        vec![node("A", 0.0, 0.0), node("B", 10.0, 0.0)],
        &[link("AB", "A", "B"), backing],
    );
    for (joins, route, starts_on_link) in
        [(true, vec!["B", "A"], true), (false, vec!["B", "A"], false)]
    {
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph.clone(), Vec::new());
        let (mission, task) = nav_mission_to("A");
        core.submit_mission(mission).unwrap();
        let robot = Uuid::new_v4();
        let mut on_link = announcing_drive(input(robot, 3.0, 0.0, true), false);
        if let Some(drive) = on_link
            .handover
            .announce
            .as_mut()
            .and_then(|a| a.drive.as_mut())
        {
            drive.joins_links = joins;
        }
        let decision = core.begin_tick(&[on_link]);
        let [dispatch] = decision.dispatches.as_slice() else {
            panic!("joins {joins}: {decision:?}");
        };
        assert_eq!(dispatch.spec.route, route, "joins {joins}");
        assert_eq!(
            dispatch.spec.starts_on_link, starts_on_link,
            "joins {joins}"
        );
        core.confirm_dispatch(task, robot);
        core.finish_tick();
    }
}

/// Whether a robot at `at`, facing along A → B, is sent to B past `zone`.
fn sent_to_b_past(zone: &Zone, at: (f64, f64), joins: bool) -> bool {
    let graph = RouteGraph::from_nodes_and_links(
        vec![node("A", 0.0, 0.0), node("B", 10.0, 0.0)],
        &[link("AB", "A", "B")],
    );
    let mut core = FleetCore::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(graph.clone())),
        Box::new(BasicTrafficManager::new()),
    )
    .with_world(graph, vec![zone.clone()]);
    let (mission, _) = nav_mission_to("B");
    core.submit_mission(mission).unwrap();
    let robot = with_drive_said(input(Uuid::new_v4(), at.0, at.1, true), joins, false);
    !core.begin_tick(&[robot]).dispatches.is_empty()
}

/// The rest of the link a robot sets off along is part of its route: a
/// safety zone ahead on it keeps the robot back as it keeps a route off the
/// link, whether the robot joins links or drives straight for the node. A
/// zone already behind it, or one it stands in and drives out of, does not.
#[test]
fn the_rest_of_the_link_a_robot_sets_off_along_keeps_out_of_a_safety_zone() {
    let safety = |x0: f64, x1: f64| Zone {
        polygon: Polygon::new(vec![[x0, -1.0], [x1, -1.0], [x1, 1.0], [x0, 1.0]]),
        tags: vec![ZoneTaxonomy::Safety],
        ..square_zone("S", 0.0, 0.0)
    };
    for joins in [false, true] {
        assert!(
            !sent_to_b_past(&safety(6.0, 7.0), (4.0, 0.0), joins),
            "ahead, joins {joins}"
        );
        assert!(
            sent_to_b_past(&safety(1.0, 2.0), (4.0, 0.0), joins),
            "behind, joins {joins}"
        );
        assert!(
            sent_to_b_past(&safety(3.0, 5.0), (4.0, 0.0), joins),
            "standing in it, joins {joins}"
        );
    }
}

/// A restricted zone ahead on the link keeps a robot back unless the move's
/// work lies inside it, as for a route.
#[test]
fn the_rest_of_the_link_enters_a_restricted_zone_only_for_work_inside() {
    let restricted = |x1: f64| Zone {
        polygon: Polygon::new(vec![[6.0, -1.0], [x1, -1.0], [x1, 1.0], [6.0, 1.0]]),
        tags: vec![ZoneTaxonomy::Restricted],
        ..square_zone("R", 0.0, 0.0)
    };
    for joins in [false, true] {
        assert!(
            !sent_to_b_past(&restricted(7.0), (4.0, 0.0), joins),
            "passing through, joins {joins}"
        );
        assert!(
            sent_to_b_past(&restricted(11.0), (4.0, 0.0), joins),
            "B inside, joins {joins}"
        );
    }
}

/// A robot that does not follow curves is not sent on along the curve it
/// stands on, as a route is planned around a curved link for it; one that
/// follows curves is.
#[test]
fn a_robot_that_follows_no_curves_is_not_sent_on_along_a_curve() {
    for follows_curves in [false, true] {
        let mut core = core_with_a_bowed_link(Vec::new());
        let (mission, _) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        let robot = with_drive_said(
            input(Uuid::new_v4(), 10.0, -6.0, true),
            true,
            follows_curves,
        );
        let decision = core.begin_tick(&[robot]);
        let along_the_curve = decision
            .dispatches
            .iter()
            .any(|d| d.spec.route == ["A", "B"] && d.spec.starts_on_link);
        assert_eq!(along_the_curve, follows_curves, "{decision:?}");
    }
}

/// A link counts as stood on within the arrival radius of its far node, the
/// one the robot's first waypoint ends at and judges the join by; the
/// network's radius stands in for a node without its own.
#[test]
fn a_link_is_stood_on_within_its_far_nodes_arrival_radius() {
    for (radius, aside, on) in [(0.05, 0.1, false), (0.4, 0.3, true), (0.4, 0.1, true)] {
        let mut b = node("B", 10.0, 0.0);
        b.arrival_radius = Some(radius);
        let graph =
            RouteGraph::from_nodes_and_links(vec![node("A", 0.0, 0.0), b], &[link("AB", "A", "B")])
                .with_node_arrival_radius(Some(0.2));
        let world = WorldContext::new(graph, Vec::new());
        let robot = with_drive_said(input(Uuid::new_v4(), 5.0, aside, true), true, false);
        assert_eq!(
            !world.starts(&robot).is_empty(),
            on,
            "radius {radius}, {aside} m aside"
        );
    }
}

/// A route through a door carries it as the robot runs it: entered from
/// the side it comes from, with that side's port, protocol, stage timeouts,
/// radio address and retries. See ADR-102.
#[test]
fn a_route_through_a_door_carries_the_door_from_the_side_it_enters() {
    let world = door_world("RF");
    let ids = |ids: &[&str]| ids.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    let passes = world.door_passes(&ids(&["A", "D1", "D2", "B"]));
    assert_eq!(passes.len(), 1, "{passes:?}");
    let pass = &passes[0];
    assert_eq!(pass.equipment_id, "DOOR-1");
    assert_eq!(pass.port, "P-D1");
    assert_eq!((pass.before.as_str(), pass.after.as_str()), ("D1", "D2"));
    assert_eq!(pass.comm_id.as_deref(), Some("RF-P-D1"));
    assert_eq!(pass.retries, 1);
    assert_eq!(
        pass.protocol.body.stages[1].timeout_s, 90,
        "the port's timeout"
    );

    let back = world.door_passes(&ids(&["B", "D2", "D1", "A"]));
    assert_eq!(back[0].port, "P-D2");
    assert_eq!(
        (back[0].before.as_str(), back[0].after.as_str()),
        ("D2", "D1")
    );

    assert!(world.door_passes(&ids(&["A", "C", "B"])).is_empty());
    assert!(
        world.door_passes(&ids(&["A", "D1", "A"])).is_empty(),
        "turning back at a door is no pass"
    );
}

/// A robot passes a door only over the PIO module its protocol speaks:
/// any other is routed round it, as is every robot when the door cannot be
/// worked.
#[test]
fn a_door_is_closed_to_a_robot_that_cannot_pass_it() {
    let through = vec!["A", "D1", "D2", "B"];
    let round = vec!["A", "C", "B"];
    let world = door_world("RF");
    assert_eq!(route_nodes(&world, &reach(&[capability::PIO_RF])), through);
    assert_eq!(route_nodes(&world, &reach(&[])), round, "reads no doors");
    assert_eq!(
        route_nodes(&world, &reach(&[capability::PIO_IR])),
        round,
        "an IR module"
    );
    assert_eq!(
        route_nodes(&door_world("IR"), &reach(&[capability::PIO_IR])),
        through
    );

    let mut off = door_world("RF");
    off.set_overrides(Overrides::from_wire([("port", "P-D2", false)]));
    assert_eq!(
        route_nodes(&off, &Reach::any()),
        round,
        "a door that cannot be worked"
    );
}

/// The dispatch of a drive through a door carries the door beside its route.
#[test]
fn a_drive_through_a_door_goes_out_with_the_door() {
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
    robot.handover.announce.as_mut().unwrap().contract_version = CONTRACT_VERSION;
    robot.handover.announce.as_mut().unwrap().capabilities = vec![capability::PIO_RF.into()];

    let tick = core.begin_tick(&[robot]);
    let dispatch = tick
        .dispatches
        .iter()
        .find(|d| d.task_uuid == task)
        .expect("the drive goes out");
    assert_eq!(dispatch.spec.route, vec!["A", "D1", "D2", "B"]);
    assert_eq!(dispatch.spec.doors.len(), 1, "{:?}", dispatch.spec.doors);
    assert_eq!(dispatch.spec.doors[0].before, "D1");
}

/// A door is one traffic zone from one side to the other: a robot standing
/// at a side, or short of it by its arrival radius, holds it, and a robot
/// coming from the other side is held out until it is free. See ADR-102.
#[test]
fn a_door_is_worked_by_one_robot_at_a_time() {
    let world = door_world("RF");
    let door = "door:DOOR-1";
    for (x, y) in [(10.0, 0.0), (9.8, 0.0), (11.0, 0.0), (12.2, 0.0)] {
        assert!(world.zones_of(x, y).contains(&door), "({x}, {y})");
    }
    for (x, y) in [(8.0, 0.0), (11.0, 1.0), (14.0, 0.0)] {
        assert!(!world.zones_of(x, y).contains(&door), "({x}, {y})");
    }

    let mut core = FleetCore::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(door_graph())),
        Box::new(BasicTrafficManager::new()),
    );
    core.install_world(door_world("RF"));
    let (holder, robot) = (Uuid::new_v4(), Uuid::new_v4());
    core.routes.insert(
        robot,
        vec!["B".into(), "D2".into(), "D1".into(), "A".into()],
    );
    let verdicts = core.gate_traffic(&[
        input(holder, 9.8, 0.0, false),
        input(robot, 14.0, 0.0, false),
    ]);
    assert!(
        verdicts
            .iter()
            .any(|v| v.robot_id == robot && matches!(v.interrupt, Interrupt::Pause)),
        "the robot on the far side waits for the door: {verdicts:?}"
    );
}

/// Two robots whose routes meet at a node are not both let drive to it in
/// one tick: the one judged first takes it and the other stops short.
#[test]
fn two_routes_meeting_at_a_node_are_not_both_released_to_it() {
    let mut nodes: Vec<RouteNode> = (0..10)
        .map(|i| node(&format!("N{i}"), f64::from(i), 0.0))
        .collect();
    nodes.push(node("S0", 4.0, -1.0));
    let mut links: Vec<RouteLink> = (1..10)
        .map(|i| link(&format!("L{i}"), &format!("N{}", i - 1), &format!("N{i}")))
        .collect();
    links.push(link("LS", "S0", "N4"));
    let graph = RouteGraph::from_nodes_and_links(nodes, &links);
    let side: Vec<String> = std::iter::once("S0".to_owned())
        .chain((4..10).map(|i| format!("N{i}")))
        .collect();
    let (a, b, a_task, b_task) = (
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
    );
    let on_side = |b_task| {
        let mut b_at = handed_over(input(b, 4.0, -1.0, false), CONTRACT_VERSION, &[]);
        b_at.route_next = Some(1);
        b_at.reported_executing = Some(b_task);
        b_at
    };

    let mut core = core_on_line(&graph, Vec::new());
    hold_release(&mut core, a, a_task, line_route(10), 1);
    hold_release(&mut core, b, b_task, side.clone(), 0);
    let verdicts = core.gate_traffic(&[releasing(a, 0.5, 1, a_task), on_side(b_task)]);
    assert_eq!(released(&verdicts, a), [(1, 7)]);
    assert!(
        released(&verdicts, b).is_empty(),
        "N4 is taken: {verdicts:?}"
    );

    let mut core = core_on_line(&graph, Vec::new());
    hold_release(&mut core, a, a_task, line_route(10), 1);
    hold_release(&mut core, b, b_task, side, 0);
    let verdicts = core.gate_traffic(&[on_side(b_task), releasing(a, 0.5, 1, a_task)]);
    assert_eq!(released(&verdicts, b), [(1, 6)]);
    assert_eq!(released(&verdicts, a), [(1, 3)], "short of N4");
}

/// A robot that drives no curve is asked a rejoin only onto a node within its
/// departure tolerance, which it drives straight; farther off it would refuse,
/// so it waits under the alarm. One that follows curves is asked up to the
/// limit.
#[test]
fn a_robot_that_drives_no_curve_is_asked_only_a_straight_rejoin() {
    use probe_fleet_interface::{AnnouncedDrive, Kinematics};
    // Facing away from the node at B (10, 0), 0.6 m short of it.
    let off = |deg: f64| (9.4, 0.6 * deg.to_radians().tan());
    let cases = [
        ("no curve, 2 degrees off", false, off(2.0), true),
        ("no curve, 10 degrees off", false, off(10.0), false),
        ("curves, 10 degrees off", true, off(10.0), true),
    ];
    for (case, follows_curves, at, brought_back) in cases {
        let mut core = rejoin_core(None);
        let robot = Uuid::new_v4();
        let mut input = facing_back(robot, at, CONTRACT_VERSION);
        input.handover.announce.as_mut().expect("announced").drive = Some(AnnouncedDrive {
            kinematics: Kinematics::Differential,
            transfer_sides_mrad: Vec::new(),
            depart_mrad: 87,
            follows_curves,
            joins_links: false,
            stops_on_links: false,
            takes_speed_caps: true,
        });
        tick(&mut core, std::slice::from_ref(&input));
        core.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();
        let decision = tick(&mut core, std::slice::from_ref(&input));
        let rejoined = decision
            .dispatches
            .iter()
            .any(|d| d.robot_id == robot && d.spec.rejoin);
        assert_eq!(rejoined, brought_back, "{case}: {decision:?}");
        assert_eq!(
            alarm_on(&core, STRANDED_ON_LINK_CODE, robot),
            !brought_back,
            "{case}"
        );
    }
}

/// A mecanum robot is brought back onto a node square beside it, which it
/// slides onto keeping its heading; a differential robot at the same place
/// would need a turn, so it waits under the alarm.
#[test]
fn a_mecanum_robot_is_asked_a_rejoin_onto_a_node_beside_it() {
    use probe_fleet_interface::{AnnouncedDrive, Kinematics};
    for (kinematics, brought_back) in [
        (Kinematics::Mecanum, true),
        (Kinematics::Differential, false),
    ] {
        let mut core = rejoin_core(None);
        let robot = Uuid::new_v4();
        // 0.6 m beside the node at B (10, 0), facing along the link.
        let mut input = facing_back(robot, (10.0, -0.6), CONTRACT_VERSION);
        input.handover.announce.as_mut().expect("announced").drive = Some(AnnouncedDrive {
            kinematics,
            transfer_sides_mrad: Vec::new(),
            depart_mrad: 87,
            follows_curves: true,
            joins_links: false,
            stops_on_links: false,
            takes_speed_caps: true,
        });
        tick(&mut core, std::slice::from_ref(&input));
        core.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();
        let decision = tick(&mut core, std::slice::from_ref(&input));
        let rejoin = decision
            .dispatches
            .iter()
            .find(|d| d.robot_id == robot && d.spec.rejoin);
        assert_eq!(
            rejoin.is_some(),
            brought_back,
            "{kinematics:?}: {decision:?}"
        );
        if let Some(rejoin) = rejoin {
            assert_eq!(rejoin.spec.route, vec!["B".to_owned()]);
        }
        assert_eq!(
            alarm_on(&core, STRANDED_ON_LINK_CODE, robot),
            !brought_back,
            "{kinematics:?}"
        );
    }
}

/// A rejoin is not sent onto a node another robot stands on: the robot
/// waits under the alarm, and is brought back once the node is free.
#[test]
fn a_rejoin_is_not_let_onto_a_node_another_robot_stands_on() {
    let mut core = rejoin_core(None);
    let (robot, other) = (Uuid::new_v4(), Uuid::new_v4());
    let mut robots = [
        facing_back(robot, (9.4, 0.0), CONTRACT_VERSION),
        handed_over(input(other, 10.0, 0.0, true), CONTRACT_VERSION, &[]),
    ];
    tick(&mut core, &robots);
    core.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();
    let held = tick(&mut core, &robots);
    assert!(
        !held.dispatches.iter().any(|d| d.robot_id == robot),
        "{held:?}"
    );
    assert!(alarm_on(&core, STRANDED_ON_LINK_CODE, robot));

    robots[1].position = (0.0, 0.0);
    let free = tick(&mut core, &robots);
    assert!(
        free.dispatches
            .iter()
            .any(|d| d.robot_id == robot && d.spec.rejoin),
        "{free:?}"
    );
    assert!(!alarm_on(&core, STRANDED_ON_LINK_CODE, robot));
}

/// A restart reads back the move of the fleet's own a robot had taken and
/// the order naming that robot, which waited for the move to end. The robot
/// comes back from a reboot holding neither, and reads idle: the order still
/// waits while the fleet holds the move, so the two are never both out. The
/// move is sent again once the claim window has passed, alone, and the
/// order's work goes out once it ends.
#[test]
fn a_robot_back_from_a_restart_takes_no_pinned_work_over_a_move_the_fleet_holds() {
    let robot = Uuid::new_v4();
    let wait = move_to("M", true);
    let held = wait.task;
    let driving = [named_robot(robot, 0.0, Some(held))];
    let mut before = core_with_world();
    before.wait_moves.insert(robot, wait);
    order_naming_a_robot(&mut before);
    tick(&mut before, &driving);
    tick(&mut before, &driving);

    let mut core = core_with_world();
    core.set_claim_window_ms(1_000);
    core.restore(through_the_ledger(&before, &driving));
    let work = core.missions()[0].dag().tasks()[0].id().as_uuid();
    let back = [named_robot(robot, 0.0, None)];
    let first = tick(&mut core, &back);
    assert_eq!(dispatched_to(&first, robot), Vec::<Uuid>::new());

    core.clock.advance(2_000).unwrap();
    let sent = tick(&mut core, &back);
    let again = core.wait_moves[&robot].task;
    assert_ne!(again, held, "sent again under a new id");
    assert_eq!(dispatched_to(&sent, robot), vec![again]);

    core.confirm_dispatch(again, robot);
    core.apply_robot_event(&RobotTaskEvent::TaskCompleted {
        robot_id: robot,
        task_id: again,
    });
    let after = tick(&mut core, &[named_robot(robot, 10.0, None)]);
    assert_eq!(dispatched_to(&after, robot), vec![work]);
}

/// A person who saw the door closed clears its alarm; with nothing standing
/// there is nothing to confirm, and the next robot that leaves it open
/// raises it again.
#[test]
fn a_person_who_saw_a_door_closed_clears_its_alarm() {
    let mut core = FleetCore::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(door_graph())),
        Box::new(BasicTrafficManager::new()),
    );
    core.install_world(door_world("RF"));
    let robot_id = Uuid::new_v4();
    let standing = |core: &FleetCore| {
        core.active_alarms()
            .filter(|a| a.code.as_str() == DOOR_LEFT_OPEN_CODE && a.source == "DOOR-1")
            .count()
    };
    let leave_open = |core: &mut FleetCore| {
        let mut robot = input(robot_id, 14.0, 0.0, true);
        robot.doors_left_open = vec![probe_fleet_interface::DoorLeftOpen {
            task_id: Uuid::new_v4(),
            equipment_id: "DOOR-1".to_owned(),
            stage: 5,
        }];
        core.begin_tick(&[robot]);
        core.finish_tick();
    };

    assert_eq!(core.confirm_door_closed("DOOR-1"), Err(DoorNotLeftOpen));
    leave_open(&mut core);
    assert_eq!(standing(&core), 1);
    assert_eq!(core.confirm_door_closed("DOOR-1"), Ok(()));
    assert_eq!(standing(&core), 0);
    assert!(cleared(&core, DOOR_LEFT_OPEN_CODE));
    assert_eq!(core.confirm_door_closed("DOOR-1"), Err(DoorNotLeftOpen));
    leave_open(&mut core);
    assert_eq!(standing(&core), 1, "left open again, it stands again");
}

/// The robot, standing at `x`, reports its task failed at the door, `place`.
fn failed_at_the_door(
    robot: &RobotInput,
    task: Uuid,
    x: f64,
    place: probe_fleet_interface::DoorPlace,
) -> RobotInput {
    let mut robot = robot.clone();
    robot.position = (x, 0.0);
    robot.task_events.push(RobotTaskEvent::TaskFailed {
        robot_id: robot.robot_id,
        task_id: task,
        error: "door".to_owned(),
        handshake: None,
        door: Some(Box::new(probe_fleet_interface::DoorFailure {
            equipment_id: "DOOR-1".to_owned(),
            stage: 2,
            place,
            cause: Some(HandshakeCause::NoSignal),
            retries_used: 0,
        })),
        attempt: 0,
    });
    robot
}

/// A robot that could not open a door in front of it is sent on round the
/// door when there is a way: the task goes out again, not failed, on a route
/// that keeps off the door. See ADR-102.
#[test]
fn a_task_failed_in_front_of_a_door_goes_out_again_round_it() {
    use probe_fleet_interface::DoorPlace::Before;
    let (mut core, robot, task) = door_core_sent_to_b(door_graph());
    core.begin_tick(&[failed_at_the_door(&robot, task, 10.0, Before)]);
    core.finish_tick();
    assert_eq!(core.missions()[0].state(), MissionState::Running);
    let because = [("variant", "door"), ("door", "DOOR-1")];
    assert_eq!(
        noted(&core, ROUTE_CHANGED_CODE, robot.robot_id),
        [alarm_params(because.map(|(k, v)| (k, v.to_owned())))]
    );

    let mut standing = robot.clone();
    standing.position = (10.0, 0.0);
    let tick = core.begin_tick(&[standing]);
    let again = tick
        .dispatches
        .iter()
        .find(|d| d.task_uuid == task)
        .expect("the task goes out again");
    assert_eq!(again.spec.route, vec!["D1", "A", "C", "B"]);
    assert!(again.spec.doors.is_empty(), "{:?}", again.spec.doors);
}

/// With no way round the door, or after a failure in the door, the task
/// fails as any failure does.
#[test]
fn a_task_failed_at_a_door_with_no_way_round_fails() {
    use probe_fleet_interface::DoorPlace::{Before, Inside};
    let straight = door_only_graph();
    for (graph, place, x) in [(straight, Before, 10.0), (door_graph(), Inside, 11.0)] {
        let (mut core, robot, task) = door_core_sent_to_b(graph);
        core.begin_tick(&[failed_at_the_door(&robot, task, x, place)]);
        core.finish_tick();
        assert_eq!(
            core.missions()[0].state(),
            MissionState::Failed,
            "{place:?}"
        );
    }
}

/// `A` – `D1` – door – `D2` – `B` in a line: the door is the only way to `B`.
fn door_only_graph() -> RouteGraph {
    RouteGraph::from_nodes_and_links(
        vec![
            node("A", 0.0, 0.0),
            node("D1", 10.0, 0.0),
            node("D2", 12.0, 0.0),
            node("B", 22.0, 0.0),
        ],
        &[
            two_way("AD", "A", "D1"),
            two_way("DOOR", "D1", "D2"),
            two_way("DB", "D2", "B"),
        ]
        .concat(),
    )
}

/// A robot that reads doors but did not announce fitted the PIO module the
/// door's protocol speaks over is not sent through the door on its roster's
/// word: where the door is the only way, its drive is held with the alarm a
/// drive with no route raises, not sent to stand in front of a door it cannot
/// open. Once it announces the module, the drive goes out through the door.
#[test]
fn a_robot_without_the_doors_pio_fitted_is_held_where_the_door_is_the_only_way() {
    let graph = door_only_graph();
    let mut core = FleetCore::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(graph.clone())),
        Box::new(BasicTrafficManager::new()),
    );
    core.install_world(
        WorldContext::with_ports(
            graph,
            vec![],
            &[door_port("P-D1", "D1"), door_port("P-D2", "D2")],
        )
        .with_protocols(vec![door_protocol("door", "RF")]),
    );
    let (mission, task) = nav_mission_to("B");
    core.submit_mission(mission).unwrap();
    let mut robot = input(Uuid::new_v4(), 0.0, 0.0, true);
    robot.capabilities.add(capability::PIO_RF);
    let mut robot = announcing(robot, "b1");
    robot.handover.announce.as_mut().unwrap().contract_version = CONTRACT_VERSION;

    let held = core.begin_tick(std::slice::from_ref(&robot));
    core.finish_tick();
    assert!(
        !held.dispatches.iter().any(|d| d.task_uuid == task),
        "{:?}",
        held.dispatches
    );
    assert!(
        core.active_alarms()
            .any(|a| a.code.as_str() == ROUTE_UNAVAILABLE_CODE),
        "the drive waits with an alarm"
    );

    robot.handover.announce.as_mut().unwrap().capabilities = vec![capability::PIO_RF.into()];
    let sent = core.begin_tick(std::slice::from_ref(&robot));
    assert!(sent.dispatches.iter().any(|d| d.task_uuid == task));
}

/// With nothing in the way a robot is let go three nodes on at the least,
/// and further where the links are fast enough to need more way to stop.
#[test]
fn a_release_window_is_three_nodes_at_the_least() {
    let slow = line_graph(10, Some(0.5));
    let mut core = core_on_line(&slow, Vec::new());
    let (robot, task) = (Uuid::new_v4(), Uuid::new_v4());
    hold_release(&mut core, robot, task, line_route(10), 1);
    let verdicts = core.gate_traffic(&[releasing(robot, 0.5, 1, task)]);
    assert_eq!(released(&verdicts, robot), [(1, 3)], "three nodes from N1");

    let fast = line_graph(10, None);
    let core = core_on_line(&fast, Vec::new());
    let world = core.world.as_ref().expect("a world");
    assert_eq!(
        world.release_window(&line_route(10), 1, 3),
        7,
        "the way to stop from 2 m/s, a release arriving late"
    );
}

/// A site names how many nodes ahead a robot is let go: that many where the links are
/// slow, and never less than its way to stop.
#[test]
fn a_release_window_is_as_many_nodes_as_the_site_names() {
    let ahead = |speed: Option<f64>, nodes: u32| {
        let mut core = core_on_line(&line_graph(10, speed), Vec::new());
        let policy = format!(r#"{{"traffic": {{"release_nodes": {nodes}}}}}"#);
        core.site = crate::site_policy::SitePolicy::parse(&policy).expect("a policy");
        let (robot, task) = (Uuid::new_v4(), Uuid::new_v4());
        hold_release(&mut core, robot, task, line_route(10), 1);
        let verdicts = core.gate_traffic(&[releasing(robot, 0.5, 1, task)]);
        released(&verdicts, robot)
    };
    assert_eq!(ahead(Some(0.5), 5), [(1, 5)]);
    assert_eq!(ahead(Some(0.5), 10), [(1, 9)], "the route's end");
    assert_eq!(ahead(Some(0.5), 1), ahead(Some(0.5), 2), "its way to stop");
    assert_eq!(ahead(None, 1), ahead(None, 5), "its way to stop from 2 m/s");
}

/// A robot let onto a curve holds the node off it that its bulge reaches
/// from the tick it is let on: a robot judged after it in that tick is not
/// let drive to the node, whichever of the two is judged first. The robot
/// stands at the curve's start, let drive that far and no further, so its
/// release grows by the curve alone. Held only from the next tick, the
/// node would look free to the second robot, which would come to stand in
/// the way of the first on the curve while waiting for the node the curve
/// ends at. The graph is that of
/// `a_curve_and_a_node_its_bulge_reaches_are_held_as_one`. See ADR-105.
#[test]
fn a_curve_let_on_holds_the_node_beside_it_within_the_tick() {
    use probe_fleet_interface::{AnnouncedDrive, Kinematics};
    let half_circle =
        probe_world::nurbs::Nurbs::arc([95.0, 5.0], 0.0, [95.0, 9.0]).expect("a half circle");
    let nodes = vec![
        node("S0", 95.0, 1.0),
        node("S", 95.0, 5.0),
        node("E", 95.0, 9.0),
        node("W", 91.0, 9.0),
        node("C", 98.0, 9.0),
        node("C2", 101.0, 9.0),
    ];
    let links = vec![
        link("S0S", "S0", "S"),
        RouteLink {
            trajectory: Some(half_circle),
            ..link("SE", "S", "E")
        },
        link("EW", "E", "W"),
        link("C2C", "C2", "C"),
        link("CE", "C", "E"),
    ];
    let graph = RouteGraph::from_nodes_and_links(nodes, &links);
    let route = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>();
    let carrier = crate::node_pairs::Footprint {
        length_m: 2.1,
        width_m: 1.3,
        field_side_margin_m: 0.3,
        field_front_margin_m: 0.3,
    };
    let driving = |robot, (x, y): (f64, f64), next, task| {
        let mut robot = handed_over(input(robot, x, y, false), CONTRACT_VERSION, &[]);
        robot.handover.announce.as_mut().expect("announced").drive = Some(AnnouncedDrive {
            kinematics: Kinematics::Differential,
            transfer_sides_mrad: Vec::new(),
            depart_mrad: 87,
            follows_curves: true,
            joins_links: false,
            stops_on_links: false,
            takes_speed_caps: true,
        });
        robot.route_next = Some(next);
        robot.reported_executing = Some(task);
        robot.footprint = Some(carrier);
        robot
    };
    for curve_first in [true, false] {
        let mut core = core_on_line(&graph, Vec::new());
        let (a, b, a_task, b_task) = (
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
        );
        hold_release(&mut core, a, a_task, route(&["S0", "S", "E"]), 1);
        hold_release(&mut core, b, b_task, route(&["C2", "C", "E", "W"]), 0);
        let on_curve = driving(a, (95.0, 5.0), 2, a_task);
        let on_lane = driving(b, (101.0, 9.0), 1, b_task);
        let inputs = if curve_first {
            [on_curve, on_lane]
        } else {
            [on_lane, on_curve]
        };
        let verdicts = core.gate_traffic(&inputs);
        let (a_let, b_let) = (released(&verdicts, a), released(&verdicts, b));
        let onto_curve = a_let.iter().any(|(_, until)| *until >= 2);
        let to_the_node = b_let.iter().any(|(_, until)| *until >= 1);
        assert!(
            !(onto_curve && to_the_node),
            "curve first = {curve_first}: both let on, the curve {a_let:?} and the node {b_let:?}"
        );
        assert!(
            onto_curve || to_the_node,
            "curve first = {curve_first}: neither let on, {a_let:?} and {b_let:?}"
        );
    }
}

/// A robot driving a curve holds the node off it that its bulge reaches,
/// and a robot on that node keeps others off the curve: the half circle
/// `S`–`E` bulges east, and `C`, 3 m east of `E`, lies clear of `E` but in
/// the way of the curve's crown. Neither robot is let on while the other
/// holds its part; robots whose footprint is not entered are. See ADR-105.
#[test]
fn a_curve_and_a_node_its_bulge_reaches_are_held_as_one() {
    use probe_fleet_interface::{AnnouncedDrive, Kinematics};
    let half_circle =
        probe_world::nurbs::Nurbs::arc([95.0, 5.0], 0.0, [95.0, 9.0]).expect("a half circle");
    let nodes = vec![
        node("S", 95.0, 5.0),
        node("E", 95.0, 9.0),
        node("W", 91.0, 9.0),
        node("C", 98.0, 9.0),
        node("C2", 101.0, 9.0),
    ];
    let links = vec![
        RouteLink {
            trajectory: Some(half_circle),
            ..link("SE", "S", "E")
        },
        link("EW", "E", "W"),
        link("C2C", "C2", "C"),
        link("CE", "C", "E"),
    ];
    let graph = RouteGraph::from_nodes_and_links(nodes, &links);
    let route = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>();
    let carrier = crate::node_pairs::Footprint {
        length_m: 2.1,
        width_m: 1.3,
        field_side_margin_m: 0.3,
        field_front_margin_m: 0.3,
    };
    let sized = |mut robot: RobotInput, footprint| {
        robot.footprint = footprint;
        robot
    };
    let driving = |robot, (x, y): (f64, f64), next, task, footprint| {
        let mut robot = handed_over(input(robot, x, y, false), CONTRACT_VERSION, &[]);
        robot.handover.announce.as_mut().expect("announced").drive = Some(AnnouncedDrive {
            kinematics: Kinematics::Differential,
            transfer_sides_mrad: Vec::new(),
            depart_mrad: 87,
            follows_curves: true,
            joins_links: false,
            stops_on_links: false,
            takes_speed_caps: true,
        });
        robot.route_next = Some(next);
        robot.reported_executing = Some(task);
        sized(robot, footprint)
    };

    // `a` rounds the curve to `E`; `b` comes along the lane to `C`.
    let lane_behind_curve = |footprint| {
        let mut core = core_on_line(&graph, Vec::new());
        let (a, b, a_task, b_task) = (
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
        );
        hold_release(&mut core, a, a_task, route(&["S", "E", "W"]), 1);
        hold_release(&mut core, b, b_task, route(&["C2", "C", "E", "W"]), 0);
        let inputs = [
            driving(a, (95.0, 5.0), 1, a_task, footprint),
            driving(b, (101.0, 9.0), 1, b_task, footprint),
        ];
        let verdicts = core.gate_traffic(&inputs);
        (
            released(&verdicts, b),
            core.node_waits.get(&b).map(|w| w.holders.clone()),
            a,
        )
    };
    let (b_released, _, _) = lane_behind_curve(None);
    assert_eq!(b_released, [(1, 1)], "without footprints, on to C");
    let (b_released, waits, a) = lane_behind_curve(Some(carrier));
    assert!(b_released.is_empty(), "held at C2: {b_released:?}");
    assert_eq!(waits, Some(vec![a]), "waiting for the robot on the curve");

    // `b` stands at `C`; `a` is to round the curve.
    let curve_beside_robot = |footprint| {
        let mut core = core_on_line(&graph, Vec::new());
        let (a, b, a_task) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        hold_release(&mut core, a, a_task, route(&["S", "E", "W"]), 0);
        let inputs = [
            driving(a, (95.0, 5.0), 1, a_task, footprint),
            sized(input(b, 98.0, 9.0, true), footprint),
        ];
        released(&core.gate_traffic(&inputs), a)
    };
    assert_eq!(
        curve_beside_robot(None),
        [(1, 2)],
        "without footprints, round it"
    );
    assert!(curve_beside_robot(Some(carrier)).is_empty(), "held at S");
}

/// A robot paused on a curve for a robot standing on a node its bulge
/// reaches is let go once it is past the stretch where the two meet, though
/// the other still stands there: the shadow judges the way it has still to
/// go, not the whole curve. Short of that stretch, it stays paused. Held to
/// the curve's end, it would stand for good beside one waiting for the node
/// the curve ends at. The graph is that of
/// `a_curve_and_a_node_its_bulge_reaches_are_held_as_one`. See ADR-105.
#[test]
fn a_robot_paused_on_a_curve_is_let_go_past_the_stretch_beside_a_robot() {
    use probe_fleet_interface::{AnnouncedDrive, Kinematics};
    let half_circle =
        probe_world::nurbs::Nurbs::arc([95.0, 5.0], 0.0, [95.0, 9.0]).expect("a half circle");
    let nodes = vec![
        node("S0", 95.0, 1.0),
        node("S", 95.0, 5.0),
        node("E", 95.0, 9.0),
        node("W", 91.0, 9.0),
        node("C", 98.0, 9.0),
        node("C2", 101.0, 9.0),
    ];
    let links = vec![
        link("S0S", "S0", "S"),
        RouteLink {
            trajectory: Some(half_circle),
            ..link("SE", "S", "E")
        },
        link("EW", "E", "W"),
        link("C2C", "C2", "C"),
        link("CE", "C", "E"),
    ];
    let graph = RouteGraph::from_nodes_and_links(nodes, &links);
    let carrier = crate::node_pairs::Footprint {
        length_m: 2.1,
        width_m: 1.3,
        field_side_margin_m: 0.3,
        field_front_margin_m: 0.3,
    };
    // `a` stands paused `degrees` round the half circle about (95, 7) from
    // `S`, let on to `E`, the end of its route; `b` stands at `C`.
    let still_paused = |degrees: f64| {
        let mut core = core_on_line(&graph, Vec::new());
        let (a, b, task) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        core.wait_moves.insert(
            a,
            ParkMove {
                task,
                node: "E".to_owned(),
                accepted: true,
                keeps_off_ends: false,
                aside: false,
            },
        );
        let route = ["S0", "S", "E"].map(str::to_owned).to_vec();
        hold_release(&mut core, a, task, route, 2);
        core.shadow_paused.insert(a, vec![b]);
        let (sin, cos) = (degrees - 90.0_f64).to_radians().sin_cos();
        let mut on_curve = handed_over(
            input(
                a,
                2.0f64.mul_add(cos, 95.0),
                2.0f64.mul_add(sin, 7.0),
                false,
            ),
            CONTRACT_VERSION,
            &[],
        );
        on_curve
            .handover
            .announce
            .as_mut()
            .expect("announced")
            .drive = Some(AnnouncedDrive {
            kinematics: Kinematics::Differential,
            transfer_sides_mrad: Vec::new(),
            depart_mrad: 87,
            follows_curves: true,
            joins_links: false,
            stops_on_links: false,
            takes_speed_caps: true,
        });
        on_curve.route_next = Some(2);
        on_curve.reported_task = Some(task);
        on_curve.reported_executing = Some(task);
        on_curve.release = Some(ReleaseHeld::dispatched(2));
        on_curve.footprint = Some(carrier);
        on_curve.paused = true;
        let standing = RobotInput {
            footprint: Some(carrier),
            ..input(b, 98.0, 9.0, true)
        };
        let d = core.begin_tick(&[on_curve, standing]);
        let paused = core.shadow_paused.contains_key(&a);
        assert_eq!(
            paused,
            !sent_to(&d, a, &Interrupt::Resume),
            "{degrees}°: {:?}",
            d.interrupts
        );
        paused
    };
    assert!(still_paused(30.0), "short of the crown");
    assert!(!still_paused(175.0), "past it");
}

/// Left to a person under the stranded alarm, with no rejoin: a robot that
/// does not speak the contract, one beyond reach, one past half the
/// way from the node to its nearest other node, one with the node too far
/// off its axis, and one not on automatic.
#[test]
fn a_robot_the_fleet_does_not_bring_back_waits_under_the_alarm() {
    let cases = [
        (
            "another contract",
            None,
            (9.4, 0.0),
            CONTRACT_VERSION - 1,
            true,
        ),
        ("beyond reach", None, (8.8, 0.0), CONTRACT_VERSION, true),
        (
            "past half the way",
            Some((10.0, 1.0)),
            (9.4, 0.0),
            CONTRACT_VERSION,
            true,
        ),
        ("off its axis", None, (9.5, 0.4), CONTRACT_VERSION, true),
        (
            "not on automatic",
            None,
            (9.4, 0.0),
            CONTRACT_VERSION,
            false,
        ),
    ];
    for (case, c, at, contract, automatic) in cases {
        let mut core = rejoin_core(c);
        let robot = Uuid::new_v4();
        let mut input = facing_back(robot, at, contract);
        input.automatic = automatic;
        tick(&mut core, std::slice::from_ref(&input));
        core.clock.advance(REJOIN_AFTER_AUTO_MS).unwrap();
        let decision = tick(&mut core, std::slice::from_ref(&input));
        assert!(decision.dispatches.is_empty(), "{case}: {decision:?}");
        assert!(alarm_on(&core, STRANDED_ON_LINK_CODE, robot), "{case}");
    }
}

/// A move of the fleet's own held for a robot that is running the fleet's
/// work, as a ledger reached late reads one back into a running fleet, is
/// let go: sent again it would take over the route of the work the robot
/// drives, and the robot, busy, would refuse it for good.
#[test]
fn a_move_held_for_a_robot_running_work_is_let_go_and_the_work_keeps_its_route() {
    for accepted in [false, true] {
        let mut core = core_with_world();
        core.set_claim_window_ms(1_000);
        let (mission, work) = nav_mission_to("B");
        core.submit_mission(mission).unwrap();
        let robot = Uuid::new_v4();
        tick(&mut core, &[full_fidelity(robot, 0.0)]);
        core.confirm_dispatch(work, robot);
        let route = core.routes[&robot].clone();
        core.wait_moves.insert(robot, move_to("M", accepted));

        let at_work = [named_robot(robot, 0.0, Some(work))];
        for _ in 0..3 {
            let decision = tick(&mut core, &at_work);
            assert_eq!(
                dispatched_to(&decision, robot),
                Vec::<Uuid>::new(),
                "accepted {accepted}"
            );
            core.clock.advance(600).unwrap();
        }
        assert!(!core.wait_moves.contains_key(&robot), "accepted {accepted}");
        assert_eq!(core.routes.get(&robot), Some(&route));
        assert_eq!(core.route_heads[&robot].task, work);
    }
}
