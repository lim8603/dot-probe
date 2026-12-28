use super::super::tests::{
    announcing, core_on_line, core_with_a_bowed_link, crossing, crossing_with, dispatched_route,
    door_graph, door_world, event_names, handed_over, held_transport, hold_release, input,
    lane_graph, line_graph, line_route, link, moves_sent, nav_mission_to, node, on_its_way,
    push_core, release_grew, released, releasing, sent_to, square_zone, standing_across, two_way,
    with_drive_said, zone_band,
};
use super::super::{
    CONTRACT_VERSION, DriveTimes, EvidenceGrade, FleetCore, GradeTimes, HOLD_RESEND_EVERY_MS,
    Interrupt, Lanes, Overrides, ParkMove, RELEASE_LATENCY_MS, RobotInput, RouteGraph,
    RouteProgress, RouteRelease, SitePolicy, TaskBinding, TaskSpec, UNLIMITED_LINK_SPEED_MPS, Uuid,
    WaitKind, WorkDone, WorldContext, ZONE_BOX_SLACK_M, ZoneBox, ZoneTaxonomy, door_spans,
    node_constraint,
};
use probe_fleet_interface::ReleaseHeld;
use probe_fleet_interface::capability;
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::{Polygon, RouteLink, RouteNode, Zone};

/// A disabled node leaves the route graph, and **so do the links that touch it**.
/// Left in, A* would plan through the node that was closed.
#[test]
fn a_disabled_node_leaves_the_graph_with_its_links() {
    let mut middle = node("N2", 1.0, 0.0);
    middle.enabled = false;
    let graph = RouteGraph::from_nodes_and_links(
        vec![node("N1", 0.0, 0.0), middle, node("N3", 2.0, 0.0)],
        &[link("L1", "N1", "N2"), link("L2", "N2", "N3")],
    );
    let world = WorldContext::new(graph, vec![]);
    assert!(
        world.graph.get_node("N2").is_none(),
        "the closed node is gone"
    );
    assert!(
        world.graph.shortest_path("N1", "N3").is_err(),
        "and nothing routes through it"
    );
}

/// Only a disabled link leaves — both end nodes stay (the way is closed, not
/// torn down).
#[test]
fn a_disabled_link_closes_the_way_but_keeps_its_nodes() {
    let mut cut = link("L1", "N1", "N2");
    cut.enabled = false;
    let graph =
        RouteGraph::from_nodes_and_links(vec![node("N1", 0.0, 0.0), node("N2", 1.0, 0.0)], &[cut]);
    let world = WorldContext::new(graph, vec![]);
    assert!(world.graph.get_node("N1").is_some());
    assert!(world.graph.get_node("N2").is_some());
    assert!(world.graph.shortest_path("N1", "N2").is_err(), "no traffic");
}

/// The live layer overrides the design **both ways** — it is not switch-off only.
#[test]
fn the_live_layer_overrides_the_design_both_ways() {
    let mut closed_by_design = link("L1", "N1", "N2");
    closed_by_design.enabled = false;
    let graph = RouteGraph::from_nodes_and_links(
        vec![
            node("N1", 0.0, 0.0),
            node("N2", 1.0, 0.0),
            node("N3", 2.0, 0.0),
        ],
        &[closed_by_design, link("L2", "N2", "N3")],
    );
    let mut world = WorldContext::new(graph, vec![]);
    assert!(
        world.graph.shortest_path("N1", "N2").is_err(),
        "design says closed"
    );

    // The site reopens it.
    world.set_overrides(Overrides::from_wire([("link", "L1", true)]));
    assert!(
        world.graph.shortest_path("N1", "N3").is_ok(),
        "the live layer reopened it"
    );

    // Then it switches something else off — a whole-snapshot swap, so the
    // earlier reopening is gone.
    world.set_overrides(Overrides::from_wire([("link", "L2", false)]));
    assert!(
        world.graph.shortest_path("N1", "N2").is_err(),
        "a whole-snapshot swap drops the previous override"
    );
}

/// A robot on a curved link meets the zone its curve runs into, not one its
/// chord would cross.
#[test]
fn the_zone_ahead_is_found_along_a_curved_link() {
    let below = zone_band("BELOW", ZoneTaxonomy::Restricted, -7.0, -4.0);
    let on_chord = zone_band("CHORD", ZoneTaxonomy::Restricted, -1.0, 1.0);
    let core = core_with_a_bowed_link(vec![below, on_chord]);
    let world = core.world.as_ref().expect("a world");
    let route = ["A".to_owned(), "B".to_owned()];
    assert_eq!(
        world.next_hop_zones(
            &route,
            2.0,
            -3.0,
            &[],
            RouteProgress::Unsaid { approaching: false }
        ),
        ["BELOW"]
    );
}

/// A curve that bends back behind the heading it leaves its node with keeps
/// its robot nearer that node and behind it while far along the link: the
/// zone ahead is still the one ahead on the curve, not one already passed.
#[test]
fn the_zone_ahead_holds_where_a_curve_bends_back_behind_its_start() {
    // x = 9u − 48u² + 39u³, y = 9u² + u³: y rises throughout.
    let curve = probe_world::nurbs::Nurbs {
        degree: 3,
        knot_vector: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
        control_points: [[0.0, 0.0], [3.0, 0.0], [-10.0, 3.0], [0.0, 10.0]]
            .iter()
            .map(|&[x, y]| probe_world::nurbs::ControlPoint::new(x, y))
            .collect(),
    };
    assert_eq!(curve.validate(), Ok(()));
    let graph = RouteGraph::from_nodes_and_links(
        vec![node("A", 0.0, 0.0), node("B", 0.0, 10.0)],
        &[RouteLink {
            trajectory: Some(curve.clone()),
            ..link("AB", "A", "B")
        }],
    );
    let rectangle = |id: &str, x0: f64, x1: f64, y0: f64, y1: f64| Zone {
        polygon: Polygon::new(vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]),
        ..square_zone(id, x0, x1)
    };
    let core = FleetCore::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(graph.clone())),
        Box::new(BasicTrafficManager::new()),
    )
    .with_world(
        graph,
        vec![
            rectangle("BEHIND", 0.2, 0.6, 0.02, 0.3),
            rectangle("AHEAD", -4.1, -3.4, 4.3, 4.9),
        ],
    );
    let world = core.world.as_ref().expect("a world");
    let route = ["A".to_owned(), "B".to_owned()];
    // From the middle of the link to just short of the zone ahead, the robot
    // stands nearer A than B and behind the link's first piece.
    for step in 0..=15 {
        let at = curve.point(0.01_f64.mul_add(f64::from(step), 0.5));
        assert_eq!(
            world.next_hop_zones(
                &route,
                at[0],
                at[1],
                &[],
                RouteProgress::Unsaid { approaching: false }
            ),
            ["AHEAD"],
            "at {at:?}"
        );
    }
}

/// A route out of a safety zone does not come back in: once out, the zone
/// is kept out of as for any route.
#[test]
fn a_route_out_of_a_safety_zone_does_not_come_back_in() {
    let nodes = vec![
        node("A", 1.0, 1.0),
        node("B", 1.0, 2.0),
        node("X", 3.0, 1.0),
        node("G", 3.0, 2.0),
    ];
    let links = [
        link("AX", "A", "X"),
        link("XB", "X", "B"),
        link("BG", "B", "G"),
    ];
    let graph = RouteGraph::from_nodes_and_links(nodes, &links);
    let zone = Zone {
        polygon: Polygon::new(vec![[0.0, 0.0], [2.0, 0.0], [2.0, 3.0], [0.0, 3.0]]),
        tags: vec![ZoneTaxonomy::Safety],
        ..square_zone("S", 0.0, 0.0)
    };
    let mut core = FleetCore::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(graph.clone())),
        Box::new(BasicTrafficManager::new()),
    )
    .with_world(graph, vec![zone]);
    let world = core.world.as_ref().unwrap();
    assert!(world.route("A", "X").is_ok(), "the way out");
    assert!(
        world.route("A", "G").is_err(),
        "the only way on comes back in"
    );

    let (mission, _) = nav_mission_to("G");
    core.submit_mission(mission).unwrap();
    core.site.work_done = WorkDone::Stay;
    let decision = core.begin_tick(&[input(Uuid::new_v4(), 1.0, 1.0, true)]);
    assert!(decision.dispatches.is_empty(), "{decision:?}");
}

/// `A` (0, 0) → `M` (10, 0) → `B` (20, 0) straight but limited to 0.2 m/s,
/// a way round it at full speed with two right-angle corners, `A` → `U`
/// (0, 5) → `V` (20, 5) → `B`, and `F` (50, 0) → `B` straight at full speed.
fn core_with_a_slow_straight_way() -> FleetCore {
    let nodes = vec![
        node("A", 0.0, 0.0),
        node("M", 10.0, 0.0),
        node("B", 20.0, 0.0),
        node("U", 0.0, 5.0),
        node("V", 20.0, 5.0),
        node("F", 50.0, 0.0),
    ];
    let slow = |id: &str, from: &str, to: &str| RouteLink {
        speed_limit: Some(0.2),
        ..link(id, from, to)
    };
    let links = [
        slow("AM", "A", "M"),
        slow("MB", "M", "B"),
        link("AU", "A", "U"),
        link("UV", "U", "V"),
        link("VB", "V", "B"),
        link("FB", "F", "B"),
    ];
    let graph = RouteGraph::from_nodes_and_links(nodes, &links);
    let mut core = FleetCore::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(graph.clone())),
        Box::new(BasicTrafficManager::new()),
    )
    .with_world(graph, vec![]);
    core.set_drive_times(GradeTimes {
        by_time: true,
        ..GradeTimes::default()
    });
    core
}

/// A drive costed by time is routed the way that takes the robot the least
/// time: round the slow links, though the way along them is shorter. See
/// ADR-109.
#[test]
fn a_drive_is_routed_the_quickest_way_not_the_shortest() {
    let mut core = core_with_a_slow_straight_way();
    let world = core.world.as_ref().expect("a world");
    assert_eq!(
        world.route("A", "B").unwrap().node_ids,
        ["A", "M", "B"],
        "the shortest way"
    );
    assert_eq!(
        dispatched_route(&mut core, "B"),
        serde_json::json!(["A", "U", "V", "B"])
    );

    // A robot slower than the limit gains nothing by going round.
    let mut crawling = core_with_a_slow_straight_way();
    let slow = DriveTimes {
        cruise_mm_s: 100,
        ..GradeTimes::default().pivots
    };
    crawling.set_drive_times(GradeTimes {
        pivots: slow,
        steers: slow,
        by_time: true,
    });
    // The live layer rebuilds the world; the times set stay.
    crawling.set_overrides(Overrides::from_wire([("node", "F", false)]));
    assert_eq!(
        dispatched_route(&mut crawling, "B"),
        serde_json::json!(["A", "M", "B"]),
        "the times set are the times routed by"
    );

    // Costed by metres, the route is the shortest and work goes to the
    // robot nearest by route.
    let by_metres = || {
        let mut core = core_with_a_slow_straight_way();
        core.set_drive_times(GradeTimes {
            by_time: false,
            ..GradeTimes::default()
        });
        core
    };
    assert_eq!(
        dispatched_route(&mut by_metres(), "B"),
        serde_json::json!(["A", "M", "B"])
    );
    let mut core = by_metres();
    let (mission, _) = nav_mission_to("B");
    core.submit_mission(mission).unwrap();
    let (near, far) = (Uuid::new_v4(), Uuid::new_v4());
    let d = core.begin_tick(&[input(far, 50.0, 0.0, true), input(near, 10.0, 0.0, true)]);
    assert_eq!(d.dispatches[0].robot_id, near, "the robot at M");
}

/// Work goes to the robot that gets there soonest, not the one nearest by
/// route: the robot at `M` is 10 m from `B` along a link limited to
/// 0.2 m/s, the one at `F` 30 m at full speed. See ADR-109.
#[test]
fn work_goes_to_the_robot_that_drives_there_soonest_not_the_nearest() {
    let mut core = core_with_a_slow_straight_way();
    let (mission, _) = nav_mission_to("B");
    core.submit_mission(mission).unwrap();
    let (near, far) = (Uuid::new_v4(), Uuid::new_v4());
    let d = core.begin_tick(&[input(near, 10.0, 0.0, true), input(far, 50.0, 0.0, true)]);
    assert_eq!(d.dispatches.len(), 1);
    assert_eq!(d.dispatches[0].robot_id, far, "the robot at F");
}

/// An idle robot standing in the zone a robot on its way waits for is moved
/// to the nearest free wait node clear of that zone; the robot on its way
/// waits meanwhile. See ADR-097.
#[test]
fn an_idle_robot_in_the_way_is_moved_to_a_wait_node() {
    let (mut core, going) = on_its_way(push_core(), "B");
    let idle = Uuid::new_v4();
    let d = core.begin_tick(&[input(going, 0.0, 0.0, false), input(idle, 10.0, 0.0, true)]);
    assert!(
        d.interrupts
            .iter()
            .any(|i| i.robot_id == going && matches!(i.interrupt, Interrupt::Pause)),
        "{:?}",
        d.interrupts
    );
    assert_eq!(moves_sent(&d, idle), ["W1"]);
    assert_eq!(moves_sent(&d, going), Vec::<String>::new());
}

/// Each tick the drive shadow reads where each robot is: one driving by
/// releases on a link has its body there, the way it was let on to the end
/// of its release, and a shadow as far as it covers before it stands; one
/// standing at a node has no body on a link. See ADR-103.
#[test]
fn each_tick_the_drive_shadow_reads_where_the_robots_are() {
    use crate::drive_shadow::{DriveNow, Place};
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
    let (robot, other) = (Uuid::new_v4(), Uuid::new_v4());
    let wait = Uuid::new_v4();
    core.wait_moves.insert(
        robot,
        ParkMove {
            task: wait,
            node: "N6".to_owned(),
            accepted: true,
            keeps_off_ends: false,
            aside: false,
        },
    );
    let route: Vec<String> = (0..7).map(|i| format!("N{i}")).collect();
    core.take_route(robot, wait, route, (0.0, 0.0));
    core.releases.insert(
        robot,
        RouteRelease {
            task: wait,
            attempt: 0,
            until: 3,
            revision: 1,
            floor: 0,
            doors: Vec::new(),
            short_since: None,
            route_hash: String::new(),
        },
    );
    let footprint = Some(crate::node_pairs::Footprint {
        length_m: 1.2,
        width_m: 0.8,
        field_side_margin_m: 0.2,
        field_front_margin_m: 0.3,
    });
    let driving = RobotInput {
        reported_task: Some(wait),
        reported_executing: Some(wait),
        route_next: Some(2),
        release: Some(ReleaseHeld::dispatched(3)),
        footprint,
        drive: DriveNow {
            speed: 1.0,
            decel: Some(0.5),
            ..DriveNow::default()
        },
        ..handed_over(input(robot, 6.0, 0.0, false), CONTRACT_VERSION, &[])
    };
    let standing = RobotInput {
        footprint,
        ..input(other, 20.0, 0.0, true)
    };
    let inputs = [driving, standing];

    core.begin_tick(&inputs);
    let link = |from: &str, to: &str| (from.to_owned(), to.to_owned());
    let place = |l, from_m, to_m| Place {
        link: l,
        from_m,
        to_m,
    };
    let here = &core.robot_places[&robot];
    assert!(here.outline.is_some(), "its outline is in the table");
    assert_eq!(here.body, [place(link("N1", "N2"), 2.0, 2.0)]);
    assert_eq!(
        here.let_on,
        [
            place(link("N1", "N2"), 2.0, 4.0),
            place(link("N2", "N3"), 0.0, 4.0)
        ],
        "to the end of its release"
    );
    // 1 m/s, slowing at 0.5 m/s² a release's latency late.
    #[allow(clippy::cast_precision_loss, reason = "a few hundred ms")]
    let reach = 1.0 / (2.0 * 0.5) + RELEASE_LATENCY_MS as f64 / 1_000.0;
    assert_eq!(here.shadow.len(), 1, "{:?}", here.shadow);
    assert!((here.shadow[0].to_m - (2.0 + reach)).abs() < 1e-9);
    let there = &core.robot_places[&other];
    assert!(there.body.is_empty(), "at a node: {there:?}");
    assert!(there.let_on.is_empty() && there.shadow.is_empty());
}

/// Of two robots that ask in one tick for links that cross, the one
/// asking later is not let on across what the first was just let on.
#[test]
fn of_two_asking_at_once_across_each_other_one_is_let_on() {
    let (mut core, [a, b], inputs) = crossing(-6.0, false);
    core.releases.get_mut(&b).unwrap().until = 0;
    let mut inputs = inputs;
    inputs[1].release = Some(ReleaseHeld::dispatched(0));
    inputs[1].position = (10.0, -10.0);
    let d = core.begin_tick(&inputs);
    assert_eq!(
        [release_grew(&d, a), release_grew(&d, b)]
            .iter()
            .filter(|g| **g)
            .count(),
        1,
        "{:?}",
        d.interrupts
    );
    let held = if release_grew(&d, a) { b } else { a };
    assert!(matches!(core.node_waits[&held].kind, WaitKind::Shadow(_)));
}

/// A robot paused for a body on its way and holding still is not resumed
/// by the resend of holds that disagree with reports, however long the
/// body stands: the shadow holds it, not a zone.
#[test]
fn a_robot_paused_for_a_body_is_not_resumed_while_the_body_stands() {
    let (mut core, [a, b], mut inputs) = standing_across(-1.5);
    assert!(sent_to(&core.begin_tick(&inputs), b, &Interrupt::Pause));
    core.finish_tick();
    inputs[1].paused = true;
    inputs[1].drive.speed = 0.0;
    for _ in 0..3 {
        let d = core.begin_tick(&inputs);
        core.finish_tick();
        assert!(!sent_to(&d, b, &Interrupt::Resume), "{:?}", d.interrupts);
        assert_eq!(core.shadow_paused[&b], [a]);
        core.clock.advance(HOLD_RESEND_EVERY_MS).unwrap();
    }
}

/// The Resume that lets a robot go once the body is off its way is sent
/// again if it did not land, and traffic letting go a robot it held too
/// does not resume it while the body stands.
#[test]
fn a_robot_let_go_by_its_shadow_is_resumed_again_and_not_by_traffic_while_the_body_stands() {
    let (mut core, [_, b], mut inputs) = standing_across(-1.5);
    core.begin_tick(&inputs);
    core.finish_tick();
    inputs[1].paused = true;
    inputs[1].drive.speed = 0.0;
    core.begin_tick(&inputs);
    core.finish_tick();
    inputs[0].position = (18.0, 0.0);
    assert!(sent_to(&core.begin_tick(&inputs), b, &Interrupt::Resume));
    core.interrupt_undelivered(b, &Interrupt::Resume);
    core.finish_tick();
    let mut again = 0;
    for _ in 0..3 {
        core.clock.advance(HOLD_RESEND_EVERY_MS).unwrap();
        let d = core.begin_tick(&inputs);
        core.finish_tick();
        again += usize::from(sent_to(&d, b, &Interrupt::Resume));
    }
    assert!(again >= 1, "resumed again: {again}");

    let (mut core, [a, b], mut inputs) = standing_across(-1.5);
    core.begin_tick(&inputs);
    core.finish_tick();
    core.paused.insert(b);
    inputs[1].paused = true;
    inputs[1].drive.speed = 0.0;
    let d = core.begin_tick(&inputs);
    assert!(!core.paused.contains(&b), "traffic let it go");
    assert!(!sent_to(&d, b, &Interrupt::Resume), "{:?}", d.interrupts);
    assert_eq!(core.shadow_paused[&b], [a]);
}

/// A robot that comes to stand at a node beside a way already let on to
/// another robot, after it was let on, pauses that robot as a body on the
/// way off every node would: node holds keep robots off such a way only
/// before it is let on.
#[test]
fn a_body_at_a_node_on_a_way_already_let_on_pauses_the_robot_let_on() {
    let (mut core, [a, b], inputs) = crossing_with(
        -1.5,
        false,
        vec![node("C", 10.0, 0.0), node("C1", 14.0, 4.0)],
        vec![link("C-out", "C", "C1")],
    );
    core.clear_route(a);
    core.wait_moves.remove(&a);
    let mut inputs = inputs;
    inputs[0] = RobotInput {
        footprint: inputs[0].footprint,
        ..input(a, 10.0, 0.0, true)
    };
    let d = core.begin_tick(&inputs);
    assert!(sent_to(&d, b, &Interrupt::Pause), "{:?}", d.interrupts);
    assert_eq!(core.shadow_paused[&b], [a]);

    // Off the way's nodes and far from it, the robot at a node pauses no one.
    let (mut core, [a, b], mut inputs) = crossing_with(
        -1.5,
        false,
        vec![node("C", 30.0, 0.0), node("C1", 34.0, 4.0)],
        vec![link("C-out", "C", "C1")],
    );
    core.clear_route(a);
    core.wait_moves.remove(&a);
    inputs[0] = RobotInput {
        footprint: inputs[0].footprint,
        ..input(a, 30.0, 0.0, true)
    };
    let d = core.begin_tick(&inputs);
    assert!(!sent_to(&d, b, &Interrupt::Pause), "{:?}", d.interrupts);
}

/// A body that goes silent where it stands, on a link or at a node, still
/// stands there for the drive shadow: losing word of it is no word that it
/// moved off the way. The robot paused for it stays paused until a fresh
/// report puts the body off the way.
#[test]
fn a_body_that_goes_silent_does_not_let_a_shadow_paused_robot_go() {
    let silence = |inputs: &mut Vec<RobotInput>| {
        inputs[1].paused = true;
        inputs[1].drive.speed = 0.0;
        inputs[0].silent = true;
        inputs[0].available = false;
    };

    let (mut core, [a, b], mut inputs) = standing_across(-1.5);
    assert!(sent_to(&core.begin_tick(&inputs), b, &Interrupt::Pause));
    core.finish_tick();
    silence(&mut inputs);
    let held = core.begin_tick(&inputs);
    assert!(!sent_to(&held, b, &Interrupt::Resume), "{held:?}");
    assert_eq!(core.shadow_paused[&b], [a]);
    core.finish_tick();
    inputs[0].silent = false;
    inputs[0].available = true;
    inputs[0].position = (18.0, 0.0);
    let clear = core.begin_tick(&inputs);
    assert!(sent_to(&clear, b, &Interrupt::Resume), "{clear:?}");

    let (mut core, [a, b], mut inputs) = crossing_with(
        -1.5,
        false,
        vec![node("C", 10.0, 0.0), node("C1", 14.0, 4.0)],
        vec![link("C-out", "C", "C1")],
    );
    core.clear_route(a);
    core.wait_moves.remove(&a);
    inputs[0] = RobotInput {
        footprint: inputs[0].footprint,
        ..input(a, 10.0, 0.0, true)
    };
    assert!(sent_to(&core.begin_tick(&inputs), b, &Interrupt::Pause));
    core.finish_tick();
    silence(&mut inputs);
    let held = core.begin_tick(&inputs);
    assert!(
        !sent_to(&held, b, &Interrupt::Resume),
        "at a node: {held:?}"
    );
    assert_eq!(core.shadow_paused[&b], [a]);
}

/// A robot the drive shadow paused that goes silent itself is neither
/// resumed nor judged again while it is not heard: its pause stands as it
/// was. Heard again with the body still on its way, it stays paused.
#[test]
fn a_shadow_paused_robot_that_goes_silent_is_not_resumed() {
    let (mut core, [a, b], mut inputs) = standing_across(-1.5);
    assert!(sent_to(&core.begin_tick(&inputs), b, &Interrupt::Pause));
    core.finish_tick();
    inputs[1].paused = true;
    inputs[1].drive.speed = 0.0;
    inputs[1].silent = true;
    inputs[1].available = false;
    let d = core.begin_tick(&inputs);
    core.finish_tick();
    assert!(!sent_to(&d, b, &Interrupt::Resume), "{:?}", d.interrupts);
    assert_eq!(core.shadow_paused[&b], [a]);

    inputs[1].silent = false;
    inputs[1].available = true;
    let d = core.begin_tick(&inputs);
    assert!(!sent_to(&d, b, &Interrupt::Resume), "{:?}", d.interrupts);
    assert_eq!(core.shadow_paused[&b], [a]);
}

/// A robot that halts as it comes within a node's arrival radius stands
/// short of the node, on the link it came by. Read there by the drive
/// shadow, its body pauses a robot whose way passes close by that spot,
/// though at the node's centre, where node holds read it, it would not.
#[test]
fn a_robot_standing_short_of_a_node_has_its_body_where_it_stands() {
    let scene = |a_x: f64| {
        let (mut core, [a, b], mut inputs) = crossing_with(
            -1.5,
            false,
            vec![
                node("W", 9.0, 0.0),
                node("C", 11.3, 0.0),
                node("E", 14.0, 0.0),
            ],
            vec![link("W-C", "W", "C"), link("C-E", "C", "E")],
        );
        core.clear_route(a);
        core.wait_moves.remove(&a);
        inputs[0] = RobotInput {
            footprint: inputs[0].footprint,
            ..input(a, a_x, 0.0, true)
        };
        (core, [a, b], inputs)
    };

    let (mut core, [a, b], inputs) = scene(11.3);
    let d = core.begin_tick(&inputs);
    assert!(core.robot_places[&a].body.is_empty(), "at the centre");
    assert!(!sent_to(&d, b, &Interrupt::Pause), "{:?}", d.interrupts);

    let (mut core, [a, b], inputs) = scene(11.06);
    let d = core.begin_tick(&inputs);
    let body = &core.robot_places[&a].body;
    assert_eq!(body.len(), 1, "{body:?}");
    assert_eq!(body[0].link, ("W".to_owned(), "C".to_owned()));
    assert!((body[0].from_m - 2.06).abs() < 1e-9, "{body:?}");
    assert!(sent_to(&d, b, &Interrupt::Pause), "{:?}", d.interrupts);
    assert_eq!(core.shadow_paused[&b], [a]);
}

#[test]
fn no_world_means_no_gating_or_routing() {
    // Same plugins but no world configured: pure allocator/dispatcher.
    let mut core = FleetCore::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(RouteGraph::default())),
        Box::new(BasicTrafficManager::new()),
    );
    let (mission, _) = nav_mission_to("B");
    core.submit_mission(mission).unwrap();
    let robot = Uuid::new_v4();

    let decision = core.begin_tick(&[input(robot, 0.0, 0.0, true)]);
    assert_eq!(decision.dispatches.len(), 1);
    assert!(!decision.dispatches[0].spec.parameters.contains_key("route"));
    assert!(decision.interrupts.is_empty());
    assert!(!event_names(&core).contains(&"ZoneEntryGranted"));
}

/// A cleared cause marks the hold resumable; with the default minimum grade
/// (L2) the inference is not enough and a person confirms. At L3 it resumes
/// by itself and the robot's breaker is cleared.
#[test]
fn a_cleared_cause_resumes_by_itself_only_when_inference_is_accepted() {
    let (mut core, _host, carrier, _order) = held_transport();
    let decision = core.begin_tick(&[input(carrier, 20.0, 0.0, true)]);
    assert!(decision.resumed.is_empty());
    assert!(core.held().values().all(|h| h.resumable));

    core.set_site_policy(SitePolicy {
        min_grade: EvidenceGrade::L3,
        ..SitePolicy::default()
    });
    let decision = core.begin_tick(&[input(carrier, 20.0, 0.0, true)]);
    assert_eq!(decision.resumed, vec![carrier]);
    assert!(core.held().is_empty());
}

/// A robot drives to its route's first node first, from wherever it stands:
/// the zone around that node is asked for on the way there, whether the
/// robot says it heads for that node or does not say and has not been seen
/// past it. Past the node, by its word or by its position, the zone is
/// behind it.
#[test]
fn the_zone_around_the_first_node_is_asked_for_on_the_way_to_it() {
    let mut a = node("A", 0.0, 0.0);
    a.arrival_radius = Some(0.05);
    let graph =
        RouteGraph::from_nodes_and_links(vec![a, node("B", 10.0, 0.0)], &[link("AB", "A", "B")]);
    let around_a = Zone {
        polygon: Polygon::new(vec![[-0.2, -0.2], [0.2, -0.2], [0.2, 0.2], [-0.2, 0.2]]),
        ..square_zone("Z", -0.2, 0.2)
    };
    let core_on = || {
        FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(graph.clone(), vec![around_a.clone()])
    };
    let route = vec!["A".to_owned(), "B".to_owned()];
    let (robot, holder, task) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    let at = |x: f64, y: f64, next: Option<usize>, executing: Uuid| RobotInput {
        route_next: next,
        reported_executing: Some(executing),
        ..input(robot, x, y, false)
    };
    let paused = |core: &mut FleetCore, robot_at: RobotInput| {
        core.gate_traffic(&[robot_at, input(holder, 0.0, 0.0, false)])
            .iter()
            .any(|v| v.robot_id == robot && matches!(v.interrupt, Interrupt::Pause))
    };

    {
        let core = core_on();
        let world = core.world.as_ref().expect("a world");
        for y in [0.6, 0.21] {
            for progress in [
                RouteProgress::Next(0),
                RouteProgress::Unsaid { approaching: true },
            ] {
                assert_eq!(
                    world.next_hop_zones(&route, 0.0, y, &[], progress),
                    ["Z"],
                    "{y} {progress:?}"
                );
            }
        }
    }

    // It says it heads for A.
    let mut core = core_on();
    core.take_route(robot, task, route.clone(), (0.0, 0.6));
    assert!(
        paused(&mut core, at(0.0, 0.6, Some(0), task)),
        "says it heads for A"
    );
    // It says it is past A, on its way to B.
    let mut core = core_on();
    core.take_route(robot, task, route.clone(), (0.0, 0.6));
    assert!(
        !paused(&mut core, at(1.0, 0.0, Some(1), task)),
        "says it is past A"
    );
    // Its word on another task does not count; not seen past A, it may be
    // heading there.
    let mut core = core_on();
    core.take_route(robot, task, route.clone(), (0.0, 0.6));
    assert!(
        paused(&mut core, at(0.0, 0.21, Some(1), Uuid::new_v4())),
        "a late frame"
    );
    // It does not say: on the straight way to A, it is taken to head there.
    let mut core = core_on();
    core.take_route(robot, task, route.clone(), (0.0, 0.6));
    assert!(
        paused(&mut core, at(0.0, 0.21, None, task)),
        "unsaid, on the way to A"
    );
    // Off that way by more than the slack, it has left A behind for good.
    let mut core = core_on();
    core.take_route(robot, task, route.clone(), (0.0, 0.6));
    assert!(
        !paused(&mut core, at(1.0, 0.0, None, task)),
        "unsaid, past A"
    );
    assert!(
        !paused(&mut core, at(0.5, 0.0, None, task)),
        "seen past A stays past A"
    );
}

/// Of two links between the same nodes the first as authored gives the
/// pair its top speed, limited or not, and nodes no link joins are taken
/// at the unlimited speed.
#[test]
fn a_link_pair_drives_at_its_first_links_speed() {
    let nodes = (0..4)
        .map(|i| node(&format!("N{i}"), f64::from(i), 0.0))
        .collect();
    let at = |id: &str, from: &str, to: &str, speed| RouteLink {
        speed_limit: speed,
        ..link(id, from, to)
    };
    let links = [
        at("slow-first", "N0", "N1", Some(0.5)),
        at("fast-second", "N0", "N1", Some(1.5)),
        at("free-first", "N1", "N2", None),
        at("slow-second", "N1", "N2", Some(0.5)),
        at("back", "N1", "N0", Some(0.7)),
    ];
    let graph = RouteGraph::from_nodes_and_links(nodes, &links);
    let core = core_on_line(&graph, Vec::new());
    let world = core.world.as_ref().expect("a world");
    let speeds = [
        ("N0", "N1", 0.5),
        ("N1", "N2", UNLIMITED_LINK_SPEED_MPS),
        ("N1", "N0", 0.7),
        ("N2", "N3", UNLIMITED_LINK_SPEED_MPS),
        ("N2", "N1", UNLIMITED_LINK_SPEED_MPS),
        ("N9", "N0", UNLIMITED_LINK_SPEED_MPS),
    ];
    for (from, to, speed) in speeds {
        assert!(
            (world.link_speed(from, to) - speed).abs() < f64::EPSILON,
            "{from} to {to}: {}",
            world.link_speed(from, to)
        );
    }
}

/// A release never ends on a node robots only pass, which the
/// interference table counts no robot standing on: it is pulled back to
/// the last node before it a robot may stand on. The route's end and its
/// floor stay where they are. See ADR-105.
#[test]
fn a_release_never_ends_on_a_node_robots_only_pass() {
    let passed = ["N3", "N4", "N9"];
    let nodes = (0..10)
        .map(|i| {
            let mut n = node(&format!("N{i}"), f64::from(i), 0.0);
            if passed.contains(&n.id.as_str()) {
                n.constraints = vec![node_constraint::NO_STOP.into()];
            }
            n
        })
        .collect();
    let links: Vec<RouteLink> = (1..10)
        .map(|i| RouteLink {
            speed_limit: Some(0.5),
            ..link(&format!("L{i}"), &format!("N{}", i - 1), &format!("N{i}"))
        })
        .collect();
    let graph = RouteGraph::from_nodes_and_links(nodes, &links);
    let mut core = core_on_line(&graph, Vec::new());
    let route = line_route(10);
    let world = core.world.as_ref().expect("a world");
    assert_eq!(
        world.release_end(&route, 4, 0, &[]),
        2,
        "back past N4 and N3"
    );
    assert_eq!(world.release_end(&route, 5, 0, &[]), 5);
    assert_eq!(world.release_end(&route, 9, 0, &[]), 9, "the route's end");
    assert_eq!(
        world.release_end(&route, 4, 3, &[]),
        3,
        "not below the floor"
    );
    assert_eq!(
        world.release_end(&route, 4, 0, &[(1, 3)]),
        1,
        "nor in a door pass"
    );

    let (robot, task) = (Uuid::new_v4(), Uuid::new_v4());
    hold_release(&mut core, robot, task, route, 1);
    let verdicts = core.gate_traffic(&[releasing(robot, 0.5, 2, task)]);
    assert_eq!(
        released(&verdicts, robot),
        [(1, 2)],
        "three nodes from N2 end on N4"
    );
}

/// A robot standing on the link beside a door, facing away from it, is
/// routed back over the door node before it goes through the door; its
/// first release reads the door pass where the route runs through the
/// door, so it is not refused for ending inside one. See ADR-102.
#[test]
fn a_drive_back_over_a_door_node_is_released_by_the_pass_itself() {
    let graph = door_graph();
    let mut core = FleetCore::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(graph.clone())),
        Box::new(BasicTrafficManager::new()),
    );
    core.install_world(door_world("RF"));
    let (mission, task) = nav_mission_to("B");
    core.submit_mission(mission).unwrap();
    let mut robot = with_drive_said(input(Uuid::new_v4(), 5.0, 0.0, true), true, true);
    robot.theta = std::f64::consts::PI;
    robot.capabilities.add(capability::PIO_RF);
    robot
        .handover
        .announce
        .as_mut()
        .expect("announced")
        .contract_version = CONTRACT_VERSION;
    robot.handover.announce.as_mut().unwrap().capabilities = vec![capability::PIO_RF.into()];
    let tick = core.begin_tick(&[robot]);
    let spec = &tick
        .dispatches
        .iter()
        .find(|d| d.task_uuid == task)
        .expect("the drive goes out")
        .spec;
    assert_eq!(spec.route, ["D1", "A", "D1", "D2", "B"]);
    assert!(spec.starts_on_link);
    assert_eq!(door_spans(&spec.route, &spec.doors), [(2, 3)]);
    assert_eq!(
        spec.released_until,
        Some(1),
        "at A, short of the door's zone the route comes back into"
    );
}

/// A drive goes out released short of the nodes that interfere with one an
/// idle robot stands at, on its first tick as on any later one.
#[test]
fn a_drive_goes_out_released_short_of_the_partners_of_a_held_node() {
    let carrier = crate::node_pairs::Footprint {
        length_m: 2.1,
        width_m: 1.3,
        field_side_margin_m: 0.3,
        field_front_margin_m: 0.3,
    };
    let first_release = |footprint| {
        let graph = line_graph(10, None);
        let mut core = core_on_line(&graph, Vec::new());
        let (mission, task) = nav_mission_to("N9");
        core.submit_mission(mission).unwrap();
        let mut robot = announcing(input(Uuid::new_v4(), 0.0, 0.0, true), "b1");
        robot.handover.announce.as_mut().unwrap().contract_version = CONTRACT_VERSION;
        let mut idle = input(Uuid::new_v4(), 6.0, 0.0, false);
        robot.footprint = footprint;
        idle.footprint = footprint;
        core.begin_tick(&[robot, idle])
            .dispatches
            .into_iter()
            .find(|d| d.task_uuid == task)
            .expect("the drive goes out")
            .spec
            .released_until
    };
    assert_eq!(first_release(None), Some(5), "short of N6");
    assert_eq!(first_release(Some(carrier)), Some(3), "short of N4");
}

/// Two zones meeting with no node outside both between them are asked for
/// together from the node short of the first, so a robot never waits
/// inside one for the other; with a node between, each is asked for on its
/// own.
#[test]
fn zones_meeting_with_no_node_between_are_held_together() {
    let graph = line_graph(10, None);
    let abutting = vec![square_zone("Z1", 3.5, 5.5), square_zone("Z2", 5.5, 7.5)];
    let mut core = core_on_line(&graph, abutting);
    let world = core.world.as_ref().expect("a world");
    assert_eq!(
        world.route_entries(&line_route(10), 0.5, 0.0, &[], 1, usize::MAX),
        [(3, vec!["Z1".to_owned(), "Z2".to_owned()])]
    );

    let (robot, holder, task) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    hold_release(&mut core, robot, task, line_route(10), 1);
    let verdicts = core.gate_traffic(&[
        releasing(robot, 0.5, 1, task),
        input(holder, 6.0, 0.0, false),
    ]);
    assert_eq!(
        released(&verdicts, robot),
        [(1, 3)],
        "short of Z1 while Z2 is held"
    );

    let apart = vec![square_zone("Z1", 3.5, 4.5), square_zone("Z2", 5.5, 6.5)];
    let core = core_on_line(&graph, apart);
    let world = core.world.as_ref().expect("a world");
    assert_eq!(
        world.route_entries(&line_route(10), 0.5, 0.0, &[], 1, usize::MAX),
        [(3, vec!["Z1".to_owned()]), (5, vec!["Z2".to_owned()])]
    );
}

/// A path meets a zone's box where it touches the zone's edge, within the
/// box's slack too, and not past it; a lone point inside meets it.
#[test]
fn a_path_meets_a_zone_s_box_only_where_it_could_touch_the_zone() {
    let around = ZoneBox::around(&square_zone("Z", 0.0, 10.0).polygon);
    let half = ZONE_BOX_SLACK_M / 2.0;
    let past = ZONE_BOX_SLACK_M * 2.0;
    assert!(around.meets(&[[-5.0, 0.0], [0.0, 0.0]]), "touches the edge");
    assert!(
        around.meets(&[[-5.0, 0.0], [-half, 0.0]]),
        "within the slack"
    );
    assert!(
        !around.meets(&[[-5.0, 0.0], [-past, 0.0]]),
        "past the slack"
    );
    assert!(!around.meets(&[[-5.0, 20.0], [-1.0, 20.0]]), "beside it");
    assert!(around.meets(&[[5.0, 0.0]]), "a lone point inside");
}

/// The zones a route enters are read no further than the first listed at
/// or past the node asked for: every listing short of it is the whole
/// route's, zones met together included.
#[test]
fn a_route_s_zones_are_read_no_further_than_asked() {
    let graph = line_graph(10, None);
    let route = line_route(10);
    let apart = vec![square_zone("Z1", 3.5, 4.5), square_zone("Z2", 5.5, 6.5)];
    let core = core_on_line(&graph, apart);
    let world = core.world.as_ref().expect("a world");
    let z1 = (3, vec!["Z1".to_owned()]);
    let z2 = (5, vec!["Z2".to_owned()]);
    assert_eq!(
        world.route_entries(&route, 0.5, 0.0, &[], 1, 3),
        std::slice::from_ref(&z1)
    );
    assert_eq!(
        world.route_entries(&route, 0.5, 0.0, &[], 1, 4),
        [z1.clone(), z2.clone()]
    );
    assert_eq!(world.route_entries(&route, 0.5, 0.0, &[], 1, 6), [z1, z2]);

    let abutting = vec![square_zone("Z1", 3.5, 5.5), square_zone("Z2", 5.5, 7.5)];
    let core = core_on_line(&graph, abutting);
    let world = core.world.as_ref().expect("a world");
    assert_eq!(
        world.route_entries(&route, 0.5, 0.0, &[], 1, 4),
        [(3, vec!["Z1".to_owned(), "Z2".to_owned()])],
        "Z2 met short of the node asked for joins Z1"
    );
}

/// A run of links driven both ways is one lane up to the nodes where
/// another way joins or the run ends; a one-way link is on no lane.
#[test]
fn a_lane_runs_between_the_nodes_where_other_ways_join() {
    let lanes = Lanes::of(&lane_graph());
    assert_eq!(lanes.link("N0", "N1"), Some((0, true)));
    assert_eq!(lanes.link("N12", "N11"), Some((0, false)));
    assert_eq!(lanes.link("S", "N12"), None);
    assert_eq!(lanes.inner.len(), 11, "N1 to N11");
    assert!(!lanes.inner.contains_key("N12"), "S joins it there");
}

/// A robot is not let onto the node a lane starts at, the lane next, while
/// another robot stands at the lane's far end: should that one come back
/// through the lane, each would wait at its end for the other's node. It
/// waits short of the lane with that robot named instead.
#[test]
fn a_lane_is_entered_only_while_its_far_end_is_clear() {
    let mut nodes: Vec<RouteNode> = (0..13)
        .map(|i| node(&format!("N{i}"), f64::from(i), 0.0))
        .collect();
    nodes.push(node("P0", -2.0, 0.0));
    nodes.push(node("P1", -1.0, 0.0));
    let mut links: Vec<RouteLink> = (1..13)
        .flat_map(|i| two_way(&format!("L{i}"), &format!("N{}", i - 1), &format!("N{i}")))
        .collect();
    links.push(link("LP0", "P0", "P1"));
    links.push(link("LP1", "P1", "N0"));
    let graph = RouteGraph::from_nodes_and_links(nodes, &links);
    let route: Vec<String> = ["P0", "P1"]
        .into_iter()
        .map(str::to_owned)
        .chain((0..13).map(|i| format!("N{i}")))
        .collect();
    let (robot, idle, task) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());

    let mut core = core_on_line(&graph, Vec::new());
    hold_release(&mut core, robot, task, route.clone(), 0);
    let mut at = releasing(robot, 0.0, 1, task);
    at.position = (-2.0, 0.0);
    let verdicts = core.gate_traffic(&[at.clone(), input(idle, 12.0, 0.0, true)]);
    assert_eq!(released(&verdicts, robot), [(1, 1)], "short of N0");
    let wait = core.node_waits.get(&robot).expect("kept with the lane");
    assert!(wait.kind.lane());
    assert_eq!(wait.node, "N0");
    assert_eq!(wait.holders, [idle]);

    let mut core = core_on_line(&graph, Vec::new());
    hold_release(&mut core, robot, task, route, 0);
    let verdicts = core.gate_traffic(std::slice::from_ref(&at));
    assert_eq!(released(&verdicts, robot), [(1, 7)], "into the lane");
}

/// Two docks' entry nodes `E1` and `E2` at either end of a one-link lane,
/// each with its own one-way way out: `E2` on to `G`, `E1` round by `O1`
/// and `P` to `G` when `round` is set.
fn entry_pair_graph(round: bool) -> RouteGraph {
    let mut nodes = vec![
        node("E1", 0.0, 0.0),
        node("E2", 4.0, 0.0),
        node("G", 8.0, 0.0),
    ];
    let mut links: Vec<RouteLink> = two_way("L", "E1", "E2").into();
    links.push(link("E2G", "E2", "G"));
    if round {
        nodes.push(node("O1", 0.0, -4.0));
        nodes.push(node("P", 8.0, -4.0));
        links.push(link("E1O1", "E1", "O1"));
        links.push(link("O1P", "O1", "P"));
        links.push(link("PG", "P", "G"));
    }
    RouteGraph::from_nodes_and_links(nodes, &links)
}

/// The route planned for `robot` at `E1` to `G`, with `other` in `inputs`.
fn route_from_e1(core: &mut FleetCore, robot: Uuid, other: RobotInput) -> Vec<String> {
    let spec = TaskSpec::new(Uuid::new_v4(), "navigate").with_target(TaskBinding::node("G"));
    let inputs = [input(robot, 0.0, 0.0, true), other];
    core.plan_and_attach_route(robot, spec, &inputs)
        .expect("sent")
        .route
}

/// A dispatch keeps round a lane whose far end another robot stands at,
/// where there is a way round: routed through it, the robot would wait at
/// the lane's start, and the two finishing work at either end with the
/// other's node next would each wait for the other. With no way round it is
/// routed through the lane to wait there. A robot driving through the far
/// end does not stand there. One that is not believed there may, and one at a
/// switched-off node beside it is as much in the way.
#[test]
fn a_dispatch_keeps_round_a_lane_whose_far_end_a_robot_stands_at() {
    let (robot, other, task) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());

    let mut core = core_on_line(&entry_pair_graph(true), Vec::new());
    assert_eq!(
        route_from_e1(&mut core, robot, input(other, 9.0, 9.0, true)),
        ["E1", "E2", "G"],
        "the lane, nobody at its far end"
    );

    let mut core = core_on_line(&entry_pair_graph(true), Vec::new());
    assert_eq!(
        route_from_e1(&mut core, robot, input(other, 4.0, 0.0, true)),
        ["E1", "O1", "P", "G"],
        "round the lane"
    );

    let mut core = core_on_line(&entry_pair_graph(false), Vec::new());
    assert_eq!(
        route_from_e1(&mut core, robot, input(other, 4.0, 0.0, true)),
        ["E1", "E2", "G"],
        "no way round"
    );

    let mut core = core_on_line(&entry_pair_graph(true), Vec::new());
    hold_release(&mut core, other, task, vec!["E2".into(), "G".into()], 1);
    assert_eq!(
        route_from_e1(&mut core, robot, releasing(other, 4.0, 1, task)),
        ["E1", "E2", "G"],
        "driving through"
    );

    let mut core = core_on_line(&entry_pair_graph(true), Vec::new());
    let mut unsure = input(other, 9.0, 9.0, false);
    unsure.localized = false;
    unsure.last_place = Some((9.0, 9.0));
    unsure.placing.unsure = Some((4.0, 0.0));
    assert_eq!(
        route_from_e1(&mut core, robot, unsure),
        ["E1", "O1", "P", "G"],
        "round where one says it is"
    );

    let round = entry_pair_graph(true);
    let mut nodes: Vec<RouteNode> = round.nodes().cloned().collect();
    nodes.extend([node("S", 4.0, 0.9), node("T", 4.0, 9.0)]);
    let mut links = round.links().to_vec();
    links.push(link("ST", "S", "T"));
    let beside = RouteGraph::from_nodes_and_links(nodes, &links);
    for off in [false, true] {
        let mut core = core_on_line(&beside, Vec::new());
        if off {
            core.set_overrides(Overrides::from_wire([("node", "S", false)]));
        }
        let mut at_s = input(other, 4.0, 0.9, false);
        at_s.footprint = Some(crate::node_pairs::Footprint {
            length_m: 1.2,
            width_m: 0.8,
            field_side_margin_m: 0.2,
            field_front_margin_m: 0.3,
        });
        assert_eq!(
            route_from_e1(&mut core, robot, at_s),
            ["E1", "O1", "P", "G"],
            "round one beside its far end, switched off: {off}"
        );
    }
}
