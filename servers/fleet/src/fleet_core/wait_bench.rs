//! What a tick costs on a seed site: idle robots standing where a seed bundle puts
//! them on the seed's route network, and robots on their routes as a run's frame
//! has them.
//!
//! Five tests hold a whole tick under a ceiling on a 300-robot scene kept in
//! `tests/data`, five times what that scene's tick took when set, so a step that
//! comes to sweep every link for each robot, every robot against every other, or
//! every mission for each waiting task fails them: with the drive shadow reading
//! every link for each robot it could not place along its route, the busy scene's
//! tick took 189 ms against 35, and with each task looked up mission by mission, a
//! backlog of 5,000 waiting missions took it to 353 ms against 55. A sweep that
//! costs less than four ticks of its scene stays under the ceiling.
//!
//! They time the wall clock, which other tests on the same CPUs stretch as much as
//! eightfold, so they are ignored by default and run alone:
//! `cargo test -p probe-fleet-server --lib -- --ignored --test-threads 1 stays_under_its_ceiling`.
//!
//! The rest are ignored too: they read a seed directory named by
//! `PROBE_SEED_DIR` (`overlay.json` and `bundle.json` as the seed tool writes
//! them), and a frame the fleet published named by `PROBE_FRAME`, and print
//! timings rather than judging them.

use std::time::Instant;

use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::{RouteLink, Zone};

use super::tests::input;
use super::*;

/// The seed's route network, its chargers and its robots: each charger's
/// placement and place, each robot's position, heading, model id and body.
pub(super) struct Seed {
    pub(super) nodes: Vec<RouteNode>,
    pub(super) links: Vec<RouteLink>,
    pub(super) zones: Vec<Zone>,
    chargers: Vec<(String, (f64, f64))>,
    pub(super) robots: Vec<((f64, f64, f64), String, crate::node_pairs::Footprint)>,
    /// Each robot's model id and body by its serial number, as a run's frame names it.
    by_serial: HashMap<String, (String, crate::node_pairs::Footprint)>,
}

fn read_seed() -> Option<Seed> {
    let dir = std::path::PathBuf::from(std::env::var_os("PROBE_SEED_DIR")?);
    let read = |name: &str| -> serde_json::Value {
        serde_json::from_slice(&std::fs::read(dir.join(name)).expect("seed file")).expect("json")
    };
    Some(seed_of(&read("overlay.json"), &read("bundle.json")))
}

/// The seed an overlay and a bundle describe, as the seed tool writes them or as
/// [`SCENE`] keeps them.
pub(super) fn seed_of(overlay: &serde_json::Value, bundle: &serde_json::Value) -> Seed {
    let nodes = serde_json::from_value(overlay["nodes"].clone()).expect("nodes");
    let links = serde_json::from_value(overlay["links"].clone()).expect("links");
    let zones = overlay["zones"]
        .as_array()
        .expect("zones")
        .iter()
        .map(|zone| Zone {
            enabled: true,
            id: zone["id"].as_str().expect("id").to_owned(),
            label: None,
            polygon: probe_world::Polygon::new(
                serde_json::from_value(zone["polygon"].clone()).expect("polygon"),
            ),
            tags: vec![match zone["taxonomy"].as_str() {
                Some("restricted") => probe_world::ZoneTaxonomy::Restricted,
                Some("safety") => probe_world::ZoneTaxonomy::Safety,
                Some("wait") => probe_world::ZoneTaxonomy::Wait,
                Some("charge") => probe_world::ZoneTaxonomy::Charge,
                Some("work") => probe_world::ZoneTaxonomy::Work,
                _ => probe_world::ZoneTaxonomy::Route,
            }],
            rules_ref: None,
            work_instruction_ref: None,
            wait_models: Vec::new(),
        })
        .collect();
    let chargers = bundle["equipment"]
        .as_array()
        .expect("equipment")
        .iter()
        .filter(|e| {
            e["equipment_type"]
                .as_str()
                .is_some_and(|t| t.contains("charger"))
        })
        .filter_map(|e| {
            let placement = e["placement"].as_str()?;
            let pose = overlay["equipments"]
                .as_array()?
                .iter()
                .find(|p| p["id"] == placement)?["pose"]
                .clone();
            Some((
                placement.to_owned(),
                (pose["x"].as_f64()?, pose["y"].as_f64()?),
            ))
        })
        .collect();
    let models = bundle["robot_models"].as_array().expect("models");
    let robots: Vec<_> = bundle["robots"]
        .as_array()
        .expect("robots")
        .iter()
        .map(|robot| {
            let model = models
                .iter()
                .find(|m| m["name"] == robot["model"])
                .expect("model");
            let pose = robot["pose"].as_array().expect("pose");
            let at = |i: usize| pose[i].as_f64().expect("number");
            let body = &model["body"];
            let mm = |key: &str| body[key].as_f64().unwrap_or(0.0) / 1000.0;
            (
                (at(0), at(1), at(2)),
                model["stand_in"].as_str().expect("id").to_owned(),
                crate::node_pairs::Footprint {
                    length_m: mm("depth_mm"),
                    width_m: mm("width_mm"),
                    field_side_margin_m: mm("field_side_margin_mm"),
                    field_front_margin_m: mm("field_front_margin_mm"),
                },
            )
        })
        .collect();
    let by_serial = bundle["robots"]
        .as_array()
        .expect("robots")
        .iter()
        .zip(&robots)
        .filter_map(|(robot, (_, model, body))| {
            Some((robot["serial"].as_str()?.to_owned(), (model.clone(), *body)))
        })
        .collect();
    Seed {
        nodes,
        links,
        zones,
        chargers,
        robots,
        by_serial,
    }
}

pub(super) fn core_of(seed: &Seed) -> FleetCore {
    let graph = RouteGraph::from_nodes_and_links(seed.nodes.clone(), &seed.links);
    let mut core = FleetCore::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(graph.clone())),
        Box::new(BasicTrafficManager::new()),
    )
    .with_world(graph, seed.zones.clone());
    for (id, at) in &seed.chargers {
        core.register_charger(Box::new(probe_charger::StubCharger::new(
            id.as_str(),
            *at,
            7_000.0,
        )));
    }
    // Reading every order's ledger row each tick would be timed with the tick.
    core.ledger_witness = None;
    core
}

fn inputs_of(seed: &Seed, count: usize) -> Vec<RobotInput> {
    seed.robots
        .iter()
        .take(count)
        .enumerate()
        .map(|(i, ((x, y, theta), model, body))| RobotInput {
            theta: *theta,
            model_id: Some(model.clone()),
            footprint: Some(*body),
            ..input(Uuid::from_u128(i as u128 + 1), *x, *y, true)
        })
        .collect()
}

fn ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1e3
}

/// Writes what the fleet decides for robots set down off their wait nodes, at
/// every `step`-th node that is no wait node and half a link off some, to the
/// file `PROBE_DECISIONS_OUT` names: each wait move (robot and node) and each
/// off-graph verdict with its params; then, with a charged robot on each
/// charger, where each charged robot and each idle one is sent. Two builds
/// given one seed are compared by comparing their files.
#[test]
#[ignore = "reads a seed named by PROBE_SEED_DIR and writes the decisions to PROBE_DECISIONS_OUT"]
fn decisions_on_a_seed() {
    use std::fmt::Write as _;
    let (Some(seed), Some(out)) = (read_seed(), std::env::var_os("PROBE_DECISIONS_OUT")) else {
        eprintln!("PROBE_SEED_DIR or PROBE_DECISIONS_OUT not set");
        return;
    };
    let mut spots: Vec<(String, f64, f64)> = seed
        .nodes
        .iter()
        .filter(|n| !n.service_point)
        .map(|n| (n.id.clone(), n.position.x, n.position.y))
        .collect();
    spots.sort_by(|a, b| a.0.cmp(&b.0));
    let mut written = String::new();
    for (count, models, off) in [
        (131, true, 0.0),
        (300, true, 0.0),
        (300, false, 0.0),
        (300, true, 1.7),
    ] {
        let step = spots.len() / count;
        let mut inputs = inputs_of(&seed, count);
        for (i, input) in inputs.iter_mut().enumerate() {
            let (_, x, y) = &spots[i * step];
            input.position = (x + off, *y);
            if !models {
                input.model_id = None;
            }
        }
        let mut core = core_of(&seed);
        let t = Instant::now();
        core.send_idle_to_wait(&inputs, &HashSet::new());
        core.detect_off_graph(&inputs);
        let took = ms(t);
        let mut moves: Vec<(Uuid, String)> = core
            .wait_moves
            .iter()
            .map(|(robot, park)| (*robot, park.node.clone()))
            .collect();
        moves.sort();
        let mut off_graph: Vec<String> = core
            .active_alarms()
            .filter(|a| a.code.as_str() == OFF_GRAPH_CODE)
            .map(|a| format!("{} {:?}", a.source, a.params))
            .collect();
        off_graph.sort();
        eprintln!(
            "{count} robots (models {models}, {off} m off): {} wait moves, {} off the graph, {took:.0} ms",
            moves.len(),
            off_graph.len()
        );
        let _ = writeln!(written, "== {count} {models} {off}");
        for (robot, node) in moves {
            let _ = writeln!(written, "move {robot} {node}");
        }
        for line in off_graph {
            let _ = writeln!(written, "off {line}");
        }
    }
    write_charger_decisions(&seed, &mut written);
    std::fs::write(out, written).expect("written");
}

/// Appends to `written` where the fleet sends a charged robot on each
/// charger's node, the rest idle where the seed puts them: each charged robot's
/// wait node and each idle one's.
fn write_charger_decisions(seed: &Seed, written: &mut String) {
    use std::fmt::Write as _;
    let mut inputs = inputs_of(seed, seed.robots.len());
    for (input, (id, _)) in inputs.iter_mut().zip(&seed.chargers) {
        let node = seed
            .nodes
            .iter()
            .find(|n| n.id == *id)
            .expect("a charger's node");
        input.position = (node.position.x, node.position.y);
        input.battery = 0.95;
    }
    let mut core = core_of(seed);
    let t = Instant::now();
    let mut sent: Vec<(Uuid, String)> = core
        .send_charged_to_wait(&inputs, &HashSet::new())
        .iter()
        .map(|d| {
            (
                d.robot_id,
                d.spec
                    .target
                    .as_ref()
                    .map_or("-", TaskBinding::place)
                    .to_owned(),
            )
        })
        .collect();
    core.send_idle_to_wait(&inputs, &HashSet::new());
    let took = ms(t);
    sent.sort();
    let mut idle: Vec<(Uuid, String)> = core
        .wait_moves
        .iter()
        .filter(|(robot, _)| !sent.iter().any(|(s, _)| s == *robot))
        .map(|(robot, park)| (*robot, park.node.clone()))
        .collect();
    idle.sort();
    eprintln!(
        "{} robots, {} on chargers: {} charged sent, {} idle sent, {took:.0} ms",
        inputs.len(),
        seed.chargers.len(),
        sent.len(),
        idle.len()
    );
    let _ = writeln!(written, "== chargers {}", seed.chargers.len());
    for (robot, node) in sent {
        let _ = writeln!(written, "charged {robot} {node}");
    }
    for (robot, node) in idle {
        let _ = writeln!(written, "idle {robot} {node}");
    }
}

#[test]
#[ignore = "reads a seed named by PROBE_SEED_DIR and prints timings"]
fn wait_node_step_on_a_seed() {
    let Some(seed) = read_seed() else {
        eprintln!("PROBE_SEED_DIR not set");
        return;
    };
    eprintln!(
        "seed: {} nodes, {} links, {} zones, {} chargers, {} robots",
        seed.nodes.len(),
        seed.links.len(),
        seed.zones.len(),
        seed.chargers.len(),
        seed.robots.len()
    );
    for (count, models) in [(131, true), (300, true), (131, false), (300, false)] {
        eprintln!("— models {}", if models { "known" } else { "unknown" });
        let mut inputs = inputs_of(&seed, count);
        if !models {
            for input in &mut inputs {
                input.model_id = None;
            }
        }
        let given = HashSet::new();
        let mut core = core_of(&seed);
        let t = Instant::now();
        core.forget_course_changes(&inputs);
        let forget = ms(t);
        let t = Instant::now();
        core.push_idle_blockers(&inputs, &given);
        let push = ms(t);
        let t = Instant::now();
        core.send_idle_to_wait(&inputs, &given);
        let idle = ms(t);
        let t = Instant::now();
        let charged = core.send_charged_to_wait(&inputs, &given).len();
        let charged_ms = ms(t);
        let t = Instant::now();
        let rejoins = core.send_rejoins(&inputs, &given).len();
        let rejoin_ms = ms(t);
        eprintln!(
            "{count} robots, one call each: forget {forget:.1} ms · push {push:.1} · idle_to_wait {idle:.1} ({} sent) · charged {charged_ms:.1} ({charged}) · rejoins {rejoin_ms:.1} ({rejoins})",
            core.wait_moves.len()
        );

        let mut core = core_of(&seed);
        let mut ticks = Vec::new();
        for _ in 0..40 {
            let t = Instant::now();
            core.begin_tick(&inputs);
            core.finish_tick();
            ticks.push(ms(t));
        }
        let mut sorted = ticks.clone();
        sorted.sort_by(f64::total_cmp);
        eprintln!(
            "{count} robots, 40 ticks: first {:.1} ms · p50 {:.1} · max {:.1} · over 200 ms {} · wait moves {}",
            ticks[0],
            sorted[20],
            sorted[39],
            ticks.iter().filter(|t| **t > 200.0).count(),
            core.wait_moves.len()
        );
        print_parts(count, &mut core, &inputs);
    }
}

/// Prints what each step of a tick costs on `core`, ten dearest first, each run
/// five times on `inputs` as they stand.
fn print_parts(count: usize, core: &mut FleetCore, inputs: &[RobotInput]) {
    let mut parts: Vec<(&str, f64)> = Vec::new();
    let mut time = |name: &'static str, f: &mut dyn FnMut(&mut FleetCore)| {
        let t = Instant::now();
        for _ in 0..5 {
            f(core);
        }
        parts.push((name, ms(t) / 5.0));
    };
    time("judge_readiness", &mut |c| c.judge_readiness(inputs));
    time("plan_handovers", &mut |c| drop(c.plan_handovers(inputs)));
    time("reconcile_reports", &mut |c| {
        drop(c.reconcile_reports(inputs));
    });
    time("fold_reported_alarms", &mut |c| {
        c.fold_reported_alarms(inputs);
    });
    time("watch_doors", &mut |c| c.watch_doors(inputs));
    time("detect_state_mismatches", &mut |c| {
        c.detect_state_mismatches(inputs);
    });
    time("read_spots", &mut |c| c.read_spots(inputs));
    time("judge_rejoins", &mut |c| c.judge_rejoins(inputs));
    time("detect_off_graph", &mut |c| c.detect_off_graph(inputs));
    time("detect_stranded", &mut |c| c.detect_stranded(inputs));
    time("detect_comms_lost", &mut |c| c.detect_comms_lost(inputs));
    time("signal_readiness", &mut |c| c.signal_readiness(inputs));
    time("fail_tripped_robots_work", &mut |c| {
        c.fail_tripped_robots_work(inputs);
    });
    time("learn_load_of_holds", &mut |c| {
        c.learn_load_of_holds(inputs);
    });
    time("watch_holds", &mut |c| c.watch_holds(inputs));
    time("restore_routes", &mut |c| drop(c.restore_routes(inputs)));
    time("traffic", &mut |c| drop(c.traffic(inputs)));
    time("energy_tick", &mut |c| drop(c.energy_tick(inputs)));
    time("clear_the_way", &mut |c| drop(c.clear_the_way(inputs)));
    time("idle_with_nowhere", &mut |c| {
        drop(c.idle_with_nowhere(inputs));
    });
    let given = HashSet::new();
    time("gather_task_views", &mut |c| drop(c.gather_task_views()));
    time("gather_robot_views", &mut |c| {
        drop(c.gather_robot_views(inputs));
    });
    time("allocate", &mut |c| {
        drop(c.allocate(inputs, &mut Vec::new(), Vec::new()));
    });
    time("forget_course_changes", &mut |c| {
        c.forget_course_changes(inputs);
    });
    time("push_idle_blockers", &mut |c| {
        c.push_idle_blockers(inputs, &given);
    });
    time("send_idle_to_wait", &mut |c| {
        c.send_idle_to_wait(inputs, &given);
    });
    time("send_charged_to_wait", &mut |c| {
        drop(c.send_charged_to_wait(inputs, &given));
    });
    time("send_rejoins", &mut |c| {
        drop(c.send_rejoins(inputs, &given));
    });
    // Not a step of the tick: the console frame reads it once a tick after it.
    let positions: Vec<(Uuid, f64, f64)> = inputs
        .iter()
        .map(|i| (i.robot_id, i.position.0, i.position.1))
        .collect();
    time("zone_states", &mut |c| drop(c.zone_states(&positions)));
    parts.sort_by(|a, b| b.1.total_cmp(&a.1));
    eprintln!(
        "{count} robots, parts (ms per call): {}",
        parts
            .iter()
            .take(14)
            .map(|(n, t)| format!("{n} {t:.1}"))
            .collect::<Vec<_>>()
            .join(" · ")
    );
}

/// A robot as a run's frame has it: its id, position, heading and route.
type FrameRobot = (Uuid, (f64, f64), f64, Vec<String>);

/// The robots of the frame at `PROBE_FRAME`: each one's id, position, heading
/// and route, the routed ones only.
fn read_frame() -> Option<Vec<FrameRobot>> {
    let path = std::env::var_os("PROBE_FRAME")?;
    let frame: serde_json::Value =
        serde_json::from_slice(&std::fs::read(path).expect("frame file")).expect("json");
    Some(
        frame["robots"]
            .as_array()
            .expect("robots")
            .iter()
            .filter_map(|robot| {
                let route: Vec<String> = serde_json::from_value(robot["route"].clone()).ok()?;
                (!route.is_empty()).then(|| {
                    (
                        robot["robot_id"]
                            .as_str()
                            .expect("id")
                            .parse()
                            .expect("uuid"),
                        (
                            robot["x"].as_f64().expect("x"),
                            robot["y"].as_f64().expect("y"),
                        ),
                        robot["theta"].as_f64().unwrap_or(0.0),
                        route,
                    )
                })
            })
            .collect(),
    )
}

/// A robot as a run's frame has it, driving by releases when `releases`: its
/// route on `core`, and a release reaching two nodes past the one it drives to.
/// Returns its input and how far along the route it is: driving to the node
/// after the route node nearest it, or not saying when `said` is false.
fn on_its_route(
    core: &mut FleetCore,
    (id, at, theta, route): &FrameRobot,
    releases: bool,
    said: bool,
) -> (RobotInput, RouteProgress) {
    // It drives to the end of the route link it stands nearest, by the links' shapes.
    let world = core.world.as_ref().expect("a world");
    let next = (1..route.len())
        .filter_map(|i| {
            let shape = world.graph.shape(&route[i - 1], &route[i])?;
            Some((i, shape.place(at.0, at.1).0))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(0, |(i, _)| i);
    let mut robot = RobotInput {
        theta: *theta,
        ..input(*id, at.0, at.1, false)
    };
    if releases {
        robot.handover.announce = Some(probe_fleet_interface::RobotAnnounce {
            unsaid: Vec::new(),
            robot_id: *id,
            boot_id: "b".into(),
            software_version: "1".into(),
            contract_version: CONTRACT_VERSION,
            model: "m".into(),
            capabilities: Vec::new(),
            load_types: None,
            announced_at_ms: 0,
            drive: None,
            hardware: None,
            software_features: Vec::new(),
            counters_chain_id: String::new(),
            host_id: String::new(),
            slots: Vec::new(),
        });
        core.releases.insert(
            *id,
            RouteRelease {
                task: Uuid::nil(),
                attempt: 0,
                until: (next + 2).min(route.len().saturating_sub(1)),
                revision: 0,
                floor: 0,
                doors: Vec::new(),
                short_since: None,
                route_hash: String::new(),
            },
        );
    }
    core.routes.insert(*id, route.clone());
    // Judged as a route stored for a task is, which a run's routes all are.
    let known = core.world.as_ref().expect("a world").knows(route);
    core.route_known.insert(*id, known);
    let progress = if said {
        RouteProgress::Next(next)
    } else {
        RouteProgress::Unsaid { approaching: true }
    };
    (robot, progress)
}

/// What the traffic requests of a run's frame cost, robots driving by releases
/// and by hops, saying how far along their routes they are and not; and what
/// they are, written to `PROBE_DECISIONS_OUT` when it is set, for two builds
/// to be compared by their files.
#[test]
#[ignore = "reads a seed named by PROBE_SEED_DIR and a frame named by PROBE_FRAME, and prints timings"]
fn traffic_requests_on_a_frame() {
    use std::fmt::Write as _;
    let (Some(seed), Some(robots)) = (read_seed(), read_frame()) else {
        eprintln!("PROBE_SEED_DIR or PROBE_FRAME not set");
        return;
    };
    let legs: usize = robots.iter().map(|r| r.3.len().saturating_sub(1)).sum();
    eprintln!("frame: {} robots on a route, {legs} legs", robots.len());
    let mut written = String::new();
    for (releases, said) in [(true, true), (true, false), (false, true), (false, false)] {
        let mut core = core_of(&seed);
        let mut inputs = Vec::new();
        let mut progress = HashMap::new();
        for robot in &robots {
            let (input, at) = on_its_route(&mut core, robot, releases, said);
            progress.insert(input.robot_id, at);
            inputs.push(input);
        }
        let holds = core.node_holds(&inputs, &progress);
        let t = Instant::now();
        let mut read = None;
        for _ in 0..5 {
            read = core.traffic_requests(&inputs, &progress, &holds);
        }
        let took = ms(t) / 5.0;
        let (occupancy, turns, clear_ahead) = read.expect("a world");
        eprintln!(
            "releases {releases}, progress said {said}: {took:.1} ms a call · {} occupied · {} turns · {} clear ahead",
            occupancy.len(),
            turns.len(),
            clear_ahead.len()
        );
        let _ = writeln!(written, "== releases {releases} said {said}");
        let _ = writeln!(written, "{occupancy:?}");
        for turn in &turns {
            let _ = writeln!(written, "{turn:?}");
        }
        let _ = writeln!(written, "{clear_ahead:?}");
    }
    if let Some(out) = std::env::var_os("PROBE_DECISIONS_OUT") {
        std::fs::write(out, written).expect("written");
    }
}

/// What a robot needs for the work [`frame_inputs`] lays: the robots on a route
/// have it, the idle ones do not.
const CARRIES: &str = "bench.carries";

/// Lays a mission of two drives to `target` on `core`, the second after the
/// first, for a robot that [`CARRIES`]. Returns the first drive's id.
fn two_drives(core: &mut FleetCore, target: &str) -> Uuid {
    let drive = || {
        Task::new(NAVIGATE)
            .with_target(target)
            .with_capability(capability::NAVIGATION)
            .with_capability(CARRIES)
    };
    let first = drive();
    let second = drive().with_dependency(first.id());
    let id = first.id().as_uuid();
    let dag = TaskDag::new(vec![first, second]).expect("a dag");
    let mission = Mission::new(MissionSpec::new("bench"), dag);
    core.submit_mission(mission).expect("a mission");
    id
}

/// Has every mission on `core` be the one mission of an order of its own.
fn order_each_mission(core: &mut FleetCore, seed: &Seed) {
    let missions: Vec<MissionId> = core.missions.iter().map(Mission::id).collect();
    let place = seed.nodes[0].id.as_str();
    for (n, mission) in missions.into_iter().enumerate() {
        let order = Order::new(
            OrderSource::OrderSimulator,
            OrderSpec::new(place, place, "pallet"),
        );
        let id = order.id();
        core.orders.accept(order, format!("BENCH-{n}"), None);
        core.orders.link(id, vec![mission]).expect("an order");
    }
}

/// Every robot of `frame` as the fleet would read it on `core`: where the frame
/// has it, with its seed model and body, its battery; a robot on a route drives it
/// by releases and, when `reports_task`, says how far along it is for the task the
/// route is for; the rest stand idle.
///
/// With `waiting`, work is laid as a run's end has it: each robot on a route is on
/// the first of a mission's two drives, and that many more missions, the newest,
/// wait for a robot that [`CARRIES`], which no idle one does.
fn frame_inputs(
    core: &mut FleetCore,
    seed: &Seed,
    frame: &serde_json::Value,
    reports_task: bool,
    waiting: Option<usize>,
) -> Vec<RobotInput> {
    let mut inputs = Vec::new();
    for robot in frame["robots"].as_array().expect("robots") {
        let id: Uuid = robot["robot_id"]
            .as_str()
            .expect("id")
            .parse()
            .expect("uuid");
        let at = (
            robot["x"].as_f64().expect("x"),
            robot["y"].as_f64().expect("y"),
        );
        let theta = robot["theta"].as_f64().unwrap_or(0.0);
        let route: Vec<String> = serde_json::from_value(robot["route"].clone()).unwrap_or_default();
        let mut input = if route.is_empty() {
            RobotInput {
                theta,
                ..input(id, at.0, at.1, true)
            }
        } else {
            let work = waiting.map(|_| two_drives(core, route.last().expect("a node")));
            let (mut input, progress) = on_its_route(core, &(id, at, theta, route), true, true);
            if let RouteProgress::Next(next) = progress {
                input.route_next = Some(next);
            }
            input.release = core
                .releases
                .get(&id)
                .map(|r| ReleaseHeld::dispatched(u32::try_from(r.until).unwrap_or(u32::MAX)));
            // Its word on how far it has got counts only for the task the route is for:
            // without it the robot is placed as if it did not say.
            let task = work.unwrap_or(id);
            core.route_heads.insert(
                id,
                RouteHead {
                    task,
                    from: Some([at.0, at.1]),
                    past_first: true,
                    heard: true,
                    behind: None,
                    attempt: 0,
                    sent: RouteSent::default(),
                    hash: String::new(),
                },
            );
            if let Some(task) = work {
                core.confirm_dispatch(task, id);
                core.apply_robot_event(&RobotTaskEvent::TaskStarted {
                    robot_id: id,
                    task_id: task,
                });
                input.capabilities.add(CARRIES);
            }
            if reports_task {
                input.reported_executing = Some(task);
                input.reported_task = Some(task);
            }
            input
        };
        if let Some((model, body)) = robot["serial_number"]
            .as_str()
            .and_then(|serial| seed.by_serial.get(serial))
        {
            input.model_id = Some(model.clone());
            input.footprint = Some(*body);
        }
        let battery = robot["battery"].as_f64();
        input.battery = battery.unwrap_or(f64::NAN);
        input.battery_said = battery.is_some();
        inputs.push(input);
    }
    for _ in 0..waiting.unwrap_or(0) {
        two_drives(core, &seed.nodes[0].id);
    }
    inputs
}

/// The scene the tick ceilings are judged on: the `secondary_battery_300` reference
/// seed's route network, chargers and robots, with the last frame of a 300-robot run
/// on it, 204 robots on a route. Its `source` names the run. Made again with
/// `python deploy/drills/fleet_bench_scene.py <seed dir> <redis dump> <out.json>
/// [note]` from the seed directory and the run's rewind dump.
const SCENE: &str = include_str!("../../tests/data/secondary_battery_300_run_end.json");

/// [`SCENE`]'s seed and frame.
fn scene() -> (Seed, serde_json::Value) {
    let scene: serde_json::Value = serde_json::from_str(SCENE).expect("scene json");
    (
        seed_of(&scene["overlay"], &scene["bundle"]),
        scene["frame"].clone(),
    )
}

/// Runs `count` ticks of `inputs` on `core` after a first one, timing each step as a
/// run's tick report does. The first is left out: it works out the drive shadow's
/// and the node pairs' tables, which a run works out off its ticks. Returns each
/// tick's `begin_tick`, ms, and the times by step.
fn timed_ticks(
    core: &mut FleetCore,
    inputs: &[RobotInput],
    count: usize,
) -> (Vec<f64>, Arc<crate::tick_times::TickTimes>) {
    use crate::tick_times::{Phase, TickTimes};
    drop(core.begin_tick(inputs));
    core.finish_tick();
    let times = Arc::new(TickTimes::new(std::time::Duration::from_millis(200)));
    core.set_tick_times(times.clone());
    let ticks = (0..count)
        .map(|_| {
            let t = Instant::now();
            drop(core.begin_tick(inputs));
            let took = t.elapsed();
            times.record(Phase::Core, took);
            core.finish_tick();
            took.as_secs_f64() * 1e3
        })
        .collect();
    (ticks, times)
}

/// The middle of `ticks`, ms.
fn median(ticks: &[f64]) -> f64 {
    let mut sorted = ticks.to_vec();
    sorted.sort_by(f64::total_cmp);
    sorted[sorted.len() / 2]
}

/// Each step `times` recorded, its median and largest, one per line.
fn steps(times: &crate::tick_times::TickTimes) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    for phase in crate::tick_times::Phase::ALL {
        let exec = times.summary(phase).exec;
        if exec.samples > 0 {
            let ms = |us: u64| std::time::Duration::from_micros(us).as_secs_f64() * 1e3;
            let _ = writeln!(
                out,
                "  {:<26} p50 {:7.1} ms · max {:7.1} ms",
                phase.name(),
                ms(exec.p50_us),
                ms(exec.max_us)
            );
        }
    }
    out
}

/// How many times what it took when set, in a debug build, a scene's median tick may
/// take: room for a slower machine. CI's took up to 3.2 times as long.
const CEILING_FACTOR: f64 = 5.0;

/// Fails when the median of `count` ticks of `inputs` on `core` is over
/// [`CEILING_FACTOR`] times `set_ms`.
#[track_caller]
fn assert_under_ceiling(core: &mut FleetCore, inputs: &[RobotInput], count: usize, set_ms: f64) {
    let (ticks, times) = timed_ticks(core, inputs, count);
    let (median, ceiling) = (median(&ticks), CEILING_FACTOR * set_ms);
    println!("a tick took {median:.1} ms, its ceiling {ceiling} ms");
    assert!(
        median <= ceiling,
        "a tick took {median:.1} ms, over {ceiling} ms; by step:\n{}",
        steps(&times)
    );
}

/// A tick of 300 robots, 204 of them driving their routes, stays under its
/// ceiling.
#[test]
#[ignore = "timing: run alone, see the module"]
fn a_tick_of_300_robots_on_their_routes_stays_under_its_ceiling() {
    let (seed, frame) = scene();
    let mut core = core_of(&seed);
    let inputs = frame_inputs(&mut core, &seed, &frame, true, None);
    assert_eq!(core.routes.len(), 204, "the frame's routes are laid");
    assert_under_ceiling(&mut core, &inputs, 10, 28.0);
}

/// A tick of the same 300 robots stays under its ceiling when none of the 204
/// on a route reports the task its route is for: the fleet then takes no word of
/// how far along each is, and places it by the links it stands by.
#[test]
#[ignore = "timing: run alone, see the module"]
fn a_tick_of_300_robots_not_reporting_their_tasks_stays_under_its_ceiling() {
    let (seed, frame) = scene();
    let mut core = core_of(&seed);
    let inputs = frame_inputs(&mut core, &seed, &frame, false, None);
    assert_eq!(core.routes.len(), 204, "the frame's routes are laid");
    assert_under_ceiling(&mut core, &inputs, 10, 53.0);
}

/// The missions that waited for a robot as `frame`'s run ended: those under way
/// less one for each robot on a route. `None` for a frame that does not say how
/// many were under way.
fn waiting_in(frame: &serde_json::Value) -> Option<usize> {
    let under_way = usize::try_from(frame["missions_under_way"].as_u64()?).ok()?;
    let routed = frame["robots"]
        .as_array()?
        .iter()
        .filter(|robot| robot["route"].as_array().is_some_and(|r| !r.is_empty()))
        .count();
    under_way.checked_sub(routed)
}

/// Holds a tick of [`SCENE`]'s robots and `waiting` missions waiting for one under
/// [`CEILING_FACTOR`] times `set_ms`.
#[track_caller]
fn assert_with_work_waiting(waiting: usize, set_ms: f64) {
    let (seed, frame) = scene();
    let mut core = core_of(&seed);
    let inputs = frame_inputs(&mut core, &seed, &frame, true, Some(waiting));
    order_each_mission(&mut core, &seed);
    assert_eq!(core.routes.len(), 204, "the frame's routes are laid");
    assert_eq!(core.missions.len(), 204 + waiting, "and its work");
    assert_eq!(core.orders.records().len(), 204 + waiting, "as orders");
    assert_under_ceiling(&mut core, &inputs, 10, set_ms);
    assert_eq!(core.task_robot.len(), 204, "the work in flight stays so");
}

/// A tick of the same 300 robots with the work the run ended on stays under its
/// ceiling: each of the 204 on a route on a mission, and the 395 missions no robot
/// had taken waiting for a kind of robot none of the idle ones is.
#[test]
#[ignore = "timing: run alone, see the module"]
fn a_tick_of_300_robots_with_work_waiting_stays_under_its_ceiling() {
    let waiting = waiting_in(&scene().1).expect("the scene's missions");
    assert_eq!(waiting, 395);
    assert_with_work_waiting(waiting, 38.0);
}

/// A backlog does not slow the tick down: with 5,000 missions waiting it stays
/// under its ceiling, which a step that reads every mission for each robot or for
/// each waiting task does not.
#[test]
#[ignore = "timing: run alone, see the module"]
fn a_tick_with_5000_missions_waiting_stays_under_its_ceiling() {
    assert_with_work_waiting(5_000, 84.0);
}

/// A tick of 300 robots standing idle where the seed puts them stays under its
/// ceiling.
#[test]
#[ignore = "timing: run alone, see the module"]
fn a_tick_of_300_idle_robots_stays_under_its_ceiling() {
    let (seed, _) = scene();
    let mut core = core_of(&seed);
    let inputs = inputs_of(&seed, seed.robots.len());
    assert_eq!(inputs.len(), 300);
    assert_under_ceiling(&mut core, &inputs, 20, 18.0);
}

/// [`SCENE`]'s robots, the work of each on a route under way, with one of the idle ones broken
/// down in the middle of a link ahead of every third robot on a route.
fn with_links_shut() -> (FleetCore, Vec<RobotInput>) {
    let (seed, frame) = scene();
    let mut core = core_of(&seed);
    core.site.reroute_after_ms = 0;
    let mut inputs = frame_inputs(&mut core, &seed, &frame, true, Some(0));
    // Each let on to the next node for the work it is on: what lies past it is judged anew.
    for input in &mut inputs {
        let (Some(task), Some(next)) = (input.reported_task, input.route_next) else {
            continue;
        };
        input.release = Some(ReleaseHeld::dispatched(
            u32::try_from(next).expect("a node"),
        ));
        let attempt = core.find_task_mut(task).map_or(1, |t| t.attempt());
        if let Some(release) = core.releases.get_mut(&input.robot_id) {
            (release.task, release.attempt, release.until) = (task, attempt, next);
        }
        if let Some(head) = core.route_heads.get_mut(&input.robot_id) {
            head.attempt = attempt;
        }
    }
    let world = core.world.as_ref().expect("a world");
    let mut shut = HashSet::new();
    let mut ahead: Vec<(f64, f64)> = Vec::new();
    for input in inputs.iter().filter(|i| i.reported_task.is_some()) {
        let route = &core.routes[&input.robot_id];
        let next = input.route_next.unwrap_or(1).max(1);
        let Some([from, to]) = route.get(next..next + 2) else {
            continue;
        };
        let at = |id: &str| world.graph.get_node(id).expect("a node").position.clone();
        let (a, b) = (at(from), at(to));
        if a.distance_to(&b) > 3.0 && shut.insert((from.clone(), to.clone())) {
            ahead.push((f64::midpoint(a.x, b.x), f64::midpoint(a.y, b.y)));
        }
    }
    let idle = inputs.iter_mut().filter(|i| i.reported_task.is_none());
    for (input, at) in idle.zip(ahead.into_iter().step_by(3)) {
        input.position = at;
        input.available = false;
        input.reported_fault = RobotFaultState::Fault;
    }
    (core, inputs)
}

/// Runs `count` ticks of `inputs` on `core`, each robot answering the fleet as it would but
/// driving nowhere: it lets go of a drive that is called off, and takes what it is sent.
/// Returns each tick's `begin_tick`, ms, and how many drives were called off.
fn ticks_answered(
    core: &mut FleetCore,
    inputs: &mut [RobotInput],
    count: usize,
) -> (Vec<f64>, usize) {
    let mut called_off = 0;
    let mut attempts: HashMap<Uuid, u32> = HashMap::new();
    let ticks = (0..count)
        .map(|_| {
            let t = Instant::now();
            let decision = core.begin_tick(inputs);
            let took = t.elapsed().as_secs_f64() * 1e3;
            for input in inputs.iter_mut() {
                input.task_events.clear();
            }
            for dispatch in &decision.dispatches {
                let input = inputs
                    .iter_mut()
                    .find(|i| i.robot_id == dispatch.robot_id)
                    .expect("a robot");
                core.confirm_dispatch(dispatch.task_uuid, dispatch.robot_id);
                attempts.insert(dispatch.task_uuid, dispatch.spec.attempt);
                input.reported_task = Some(dispatch.task_uuid);
                input.reported_executing = input.reported_task;
                input.route_next = Some(1);
                let until = dispatch.spec.released_until.unwrap_or(0);
                input.release = Some(ReleaseHeld::dispatched(until));
            }
            for sent in &decision.interrupts {
                let Interrupt::CancelTask { task_id } = sent.interrupt else {
                    continue;
                };
                let attempt = attempts.get(&task_id).copied();
                let attempt = attempt
                    .or_else(|| core.find_task_mut(task_id).map(|t| t.attempt()))
                    .unwrap_or(1);
                let input = inputs
                    .iter_mut()
                    .find(|i| i.robot_id == sent.robot_id)
                    .expect("a robot");
                called_off += 1;
                (input.reported_task, input.reported_executing) = (None, None);
                (input.route_next, input.release) = (None, None);
                input.task_events.push(RobotTaskEvent::TaskFailed {
                    door: None,
                    robot_id: sent.robot_id,
                    task_id,
                    error: probe_fleet_interface::CANCELLED.to_owned(),
                    handshake: None,
                    attempt,
                });
            }
            core.finish_tick();
            took
        })
        .collect();
    (ticks, called_off)
}

/// A tick stays under its ceiling while many of 300 robots are held by robots broken down on
/// links, are sent round them, and are judged again on the way they were sent. The ceiling
/// catches a tick that runs away, not one that takes a few times as long: how much a change
/// costs is told by timing a release build before and after it.
#[test]
#[ignore = "timing: run alone, see the module"]
fn a_tick_of_300_robots_sent_round_shut_links_stays_under_its_ceiling() {
    let (mut core, mut inputs) = with_links_shut();
    // Until those broken down count as stopped.
    ticks_answered(&mut core, &mut inputs, 2);
    core.clock.advance(STOPPED_AFTER_MS).expect("a clock");
    let (ticks, called_off) = ticks_answered(&mut core, &mut inputs, 40);
    let most = ticks.iter().copied().fold(0.0, f64::max);
    let held = core.node_waits.len();
    println!(
        "a tick took {:.1} ms, the longest {most:.1} · {called_off} called off · {held} held · {} with no way round",
        median(&ticks),
        core.no_way_round.len()
    );
    assert!(
        called_off > 0 && held > 100,
        "{called_off} sent round, {held} held"
    );
    let ceiling = CEILING_FACTOR * 363.0;
    assert!(
        median(&ticks) <= ceiling,
        "a tick took {:.1} ms, over {ceiling} ms",
        median(&ticks)
    );
}

/// The robot by the first of two shut ways, and where it could be moved aside to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ByTheFirstWay {
    /// Broken down: it is not to be moved, so nobody looks for a place for it.
    BrokenDown,
    /// Idle, with a free node next to its own.
    IdleWithAPlace,
    /// Idle, with free nodes on the floor and a way to none of them.
    IdleWithNoPlace,
    /// Idle, with a free wait node of its kind past the node the robot it holds stands at: the
    /// one it could go to, and no way out of that robot's way.
    IdleWithAPlaceBehind,
}

/// How many forks [`two_ways_shut`] has, of four robots each.
const FORKS: usize = 75;

/// The nodes of a fork of [`forks`], each with where it is (m) from the first.
const PLACES: [(&str, (f64, f64)); 10] = [
    ("P", (0.0, 0.0)),
    ("E", (8.0, 4.0)),
    ("F", (16.0, 4.0)),
    ("O", (12.0, -16.0)),
    ("G", (24.0, 0.0)),
    ("S", (-6.0, 6.0)),
    ("Q", (-6.0, -12.0)),
    ("R", (-6.0, -18.0)),
    ("W", (8.0, 12.0)),
    ("J", (2.0, -8.0)),
];

/// Where the node `name` of the fork numbered `fork` is, m.
fn place_at(fork: usize, name: &str) -> (f64, f64) {
    let far = |n: usize| 40.0 * f64::from(u32::try_from(n).expect("few"));
    let found = PLACES.iter().find(|(id, _)| *id == name);
    let (x, y) = found.expect("a place").1;
    (far(fork % 15) + x, far(fork / 15) + y)
}

/// [`FORKS`] forks on one network. `P` parts to `E`, which leads on to `F` and `G`, and to `O`,
/// which leads to `G`; `G` leads to the next fork. `S`, `Q` and `R` lead to `P` and are reached
/// from nowhere: free once those that come from there have left, and no place to move to. `W` is
/// next to `E` where the robot there is to have a place, and `J` past `P` where that is behind.
fn forks(first: ByTheFirstWay) -> RouteGraph {
    let (mut nodes, mut links) = (Vec::new(), Vec::new());
    for fork in 0..FORKS {
        let id = |name: &str| format!("{name}{fork}");
        for (name, _) in PLACES {
            if name == "W" && first != ByTheFirstWay::IdleWithAPlace
                || name == "J" && first != ByTheFirstWay::IdleWithAPlaceBehind
            {
                continue;
            }
            let (x, y) = place_at(fork, name);
            let mut node = super::tests::node(&id(name), x, y);
            if name == "J" {
                node.service_point = true;
                node.wait_models = vec![format!("M{fork}")];
            }
            if name == "P" {
                node.constraints.push(node_constraint::NO_STOP.to_owned());
            }
            nodes.push(node);
        }
        let mut lead = |from: &str, to: String| {
            let from = id(from);
            links.push(super::tests::link(&format!("{from}-{to}"), &from, &to));
        };
        for (from, to) in [
            ("P", "E"),
            ("E", "F"),
            ("F", "G"),
            ("P", "O"),
            ("O", "G"),
            ("S", "P"),
            ("Q", "P"),
            ("R", "P"),
        ] {
            lead(from, id(to));
        }
        lead("G", format!("P{}", (fork + 1) % FORKS));
        if first == ByTheFirstWay::IdleWithAPlace {
            lead("E", id("W"));
            lead("W", id("E"));
        }
        if first == ByTheFirstWay::IdleWithAPlaceBehind {
            lead("E", id("P"));
            lead("P", id("J"));
        }
    }
    RouteGraph::from_nodes_and_links(nodes, &links)
}

/// 300 robots at the [`forks`]. At each of the first `held` of them a robot at `P` has been sent
/// round the one at `E` and now stands before one broken down at `O`; past `E` another has broken
/// down, so it has no way round and is judged again every tick. At the others the robot stands
/// idle at `G`, with no work.
fn two_ways_shut(held: usize, first: ByTheFirstWay) -> (FleetCore, Vec<RobotInput>) {
    let body = crate::node_pairs::Footprint {
        length_m: 1.2,
        width_m: 0.8,
        field_side_margin_m: 0.2,
        field_front_margin_m: 0.3,
    };
    let graph = forks(first);
    let mut core = FleetCore::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(graph.clone())),
        Box::new(BasicTrafficManager::new()),
    )
    .with_world(graph, Vec::new());
    core.site.reroute_after_ms = 0;
    core.site.work_done = WorkDone::Stay;
    core.site.give_way_to = GiveWayTo::FreeNode;
    let behind = first == ByTheFirstWay::IdleWithAPlaceBehind;
    if behind {
        core.site.give_way_to = GiveWayTo::WaitNode;
    }

    // At each fork the one with work, then those that come to stand at `E`, `F` and `O`. A way is
    // planned round robots that stand on it already, so each comes once the way is given.
    let mut inputs = Vec::new();
    for fork in 0..FORKS {
        let works = if fork < held { "P" } else { "G" };
        for name in [works, "S", "Q", "R"] {
            let (x, y) = place_at(fork, name);
            let robot = super::tests::input(Uuid::new_v4(), x, y, name == "P");
            let mut robot = super::tests::handed_over(robot, CONTRACT_VERSION, &[]);
            robot.footprint = Some(body);
            let broken = name == "Q" || name == "R";
            if broken || name == "S" && first == ByTheFirstWay::BrokenDown {
                robot.reported_fault = RobotFaultState::Fault;
            }
            if behind && name == "S" {
                robot.model_id = Some(format!("M{fork}"));
                robot.available = true;
            }
            inputs.push(robot);
        }
        if fork < held {
            let (mission, _) = super::tests::nav_mission_to(&format!("G{fork}"));
            core.submit_mission(mission).expect("a mission");
        }
    }
    let come_to = |core: &mut FleetCore, inputs: &mut [RobotInput], stand: &[(usize, &str)]| {
        for (fork, robots) in inputs.chunks_mut(4).enumerate() {
            for (robot, name) in stand {
                robots[*robot].position = place_at(fork, name);
            }
            // Not let on past `P` yet: what lies there is judged anew.
            if let Some(release) = core.releases.get_mut(&robots[0].robot_id) {
                release.until = 0;
                robots[0].release = Some(ReleaseHeld::dispatched(0));
            }
        }
        // Those broken down count as stopped only after a while.
        let (_, before) = ticks_answered(core, inputs, 1);
        core.clock.advance(STOPPED_AFTER_MS).expect("a clock");
        before + ticks_answered(core, inputs, 3).1
    };
    ticks_answered(&mut core, &mut inputs, 1);
    let sent_round = come_to(&mut core, &mut inputs, &[(1, "E"), (2, "F")]);
    assert_eq!(sent_round, held, "each is sent round once");
    for robots in inputs.chunks_mut(4) {
        robots[1].available = first != ByTheFirstWay::BrokenDown;
    }
    let sent_off = come_to(&mut core, &mut inputs, &[(3, "O")]);
    assert_eq!(sent_off, 0, "and has no way round after that");
    (core, inputs)
}

/// What a tick of 300 robots takes with 20 and with 75 of them before two shut ways, by who shuts
/// the first: next to one that is not to be moved, what it costs to look every tick for where an
/// idle one could be moved to. Prints it, and holds that the scene is the one it says.
#[test]
#[ignore = "timing: run alone, see the module"]
fn ticks_of_300_robots_with_many_before_two_shut_ways() {
    for held in [20, FORKS] {
        for first in [
            ByTheFirstWay::BrokenDown,
            ByTheFirstWay::IdleWithAPlace,
            ByTheFirstWay::IdleWithNoPlace,
            ByTheFirstWay::IdleWithAPlaceBehind,
        ] {
            let (mut core, mut inputs) = two_ways_shut(held, first);
            let count = if first == ByTheFirstWay::IdleWithNoPlace {
                5
            } else {
                20
            };
            let (ticks, called_off) = ticks_answered(&mut core, &mut inputs, count);
            let most = ticks.iter().copied().fold(0.0, f64::max);
            println!(
                "{held} before two shut ways, {first:?}: a tick took {:.1} ms, the longest {most:.1}",
                median(&ticks)
            );
            assert_eq!(called_off, 0, "nobody is sent off again");
            assert_eq!(core.node_waits.len(), held, "each is held");
            assert_eq!(core.no_way_round.len(), held, "with no way round");
            assert_eq!(core.reroutes.len(), held, "having been sent round once");
            let busy = core.busy_in_the_way(&inputs);
            for robots in inputs.chunks(4).take(held) {
                let aside = core.could_move_aside(&robots[1], &inputs, &busy);
                let has_a_place = [
                    ByTheFirstWay::IdleWithAPlace,
                    ByTheFirstWay::IdleWithAPlaceBehind,
                ];
                let has_a_place = has_a_place.contains(&first);
                assert_eq!(aside, has_a_place, "{first:?}");
            }
        }
    }
}

/// A tick stays under its ceiling while many of 300 robots are held by idle ones that have no
/// place to be moved to, though nodes stand free on the floor. A search for a route to each of
/// those nodes, for each idle robot, took it to 2,900 ms against 60.
#[test]
#[ignore = "timing: run alone, see the module"]
fn a_tick_of_300_robots_held_by_idle_ones_with_no_place_stays_under_its_ceiling() {
    let (mut core, mut inputs) = two_ways_shut(20, ByTheFirstWay::IdleWithNoPlace);
    let (ticks, _) = ticks_answered(&mut core, &mut inputs, 3);
    assert_eq!(core.no_way_round.len(), 20, "each is judged every tick");
    let (median, ceiling) = (median(&ticks), CEILING_FACTOR * 60.0);
    println!("a tick took {median:.1} ms, its ceiling {ceiling} ms");
    assert!(
        median <= ceiling,
        "a tick took {median:.1} ms, over {ceiling} ms"
    );
}

/// What a whole `begin_tick` costs on [`SCENE`]'s frame, or on the frame at
/// `PROBE_FRAME` on the seed at `PROBE_SEED_DIR` when both are set, and each timed
/// step of it; then what each part costs called alone.
#[test]
#[ignore = "prints timings"]
fn tick_on_a_frame() {
    let (seed, frame) = match (read_seed(), std::env::var_os("PROBE_FRAME")) {
        (Some(seed), Some(path)) => (
            seed,
            serde_json::from_slice(&std::fs::read(path).expect("frame file")).expect("json"),
        ),
        _ => scene(),
    };
    let scenes = [
        (true, None),
        (false, None),
        (true, waiting_in(&frame)),
        (true, Some(5_000)),
    ];
    for (reports_task, waiting) in scenes {
        let mut core = core_of(&seed);
        let inputs = frame_inputs(&mut core, &seed, &frame, reports_task, waiting);
        if waiting.is_some() {
            order_each_mission(&mut core, &seed);
        }
        let routed = core.routes.len();
        let (ticks, times) = timed_ticks(&mut core, &inputs, 20);
        eprintln!(
            "frame, tasks reported {reports_task}, missions waiting {waiting:?}: {} robots, {routed} on a route ({} left after the ticks) · core p50 {:.1} ms · max {:.1}\n{}",
            inputs.len(),
            core.routes.len(),
            median(&ticks),
            ticks.iter().copied().fold(0.0, f64::max),
            steps(&times)
        );
        print_parts(inputs.len(), &mut core, &inputs);
    }
}

/// Where each robot of [`SCENE`]'s frame is, the links it stands by read off the
/// grid are those a pass over every link of the seed's network reads.
#[test]
fn the_links_by_each_robot_of_the_scene_are_those_a_scan_reads() {
    let (seed, frame) = scene();
    let core = core_of(&seed);
    let world = core.world.as_ref().expect("a world");
    let reach = world.on_link_m().max(ON_LINK_M);
    let robots = frame["robots"].as_array().expect("robots");
    assert_eq!(robots.len(), 300);
    let mut by_a_link = 0;
    for robot in robots {
        let at = (
            robot["x"].as_f64().expect("x"),
            robot["y"].as_f64().expect("y"),
        );
        let scanned = crate::drive_shadow::links_by(&world.graph, at.0, at.1, reach);
        assert_eq!(world.links_by_at(at), scanned, "at {at:?}");
        by_a_link += usize::from(!scanned.is_empty());
    }
    assert!(by_a_link > 100, "{by_a_link} robots stand by a link");
}

/// Between the ends of each link of [`SCENE`]'s network, either way round, and
/// from each link's start to its neighbour's end, the top speed read off the
/// index is that of the first such link a pass over every link finds. The
/// scene's links have no top speed of their own, so two in three are given
/// one here, seven speeds in turn.
#[test]
fn the_speed_of_each_link_of_the_scene_is_that_a_scan_reads() {
    let (mut seed, _) = scene();
    for (i, link) in seed.links.iter_mut().enumerate() {
        if i % 3 != 0 {
            link.speed_limit = Some(0.3 + 0.2 * f64::from(u8::try_from(i % 7).expect("under 7")));
        }
    }
    let core = core_of(&seed);
    let world = core.world.as_ref().expect("a world");
    let links = world.graph.links();
    assert!(links.len() > 1_000, "the scene's links");
    let scanned = |from: &str, to: &str| {
        links
            .iter()
            .find(|link| link.from == from && link.to == to)
            .and_then(|link| link.speed_limit)
            .unwrap_or(UNLIMITED_LINK_SPEED_MPS)
    };
    let mut limited = 0;
    for (i, link) in links.iter().enumerate() {
        let next = &links[(i + 1) % links.len()];
        let pairs = [
            (&link.from, &link.to),
            (&link.to, &link.from),
            (&link.from, &next.to),
        ];
        for (from, to) in pairs {
            assert_eq!(
                world.link_speed(from, to).to_bits(),
                scanned(from, to).to_bits(),
                "{from} to {to}"
            );
        }
        limited += usize::from(link.speed_limit.is_some());
    }
    assert!(limited > 100, "{limited} links have a top speed");
}

/// [`WorldContext::route_entries`] as a pass over every zone for each link
/// reads it: what the grid of zones is held to.
fn route_entries_scanned(
    world: &WorldContext,
    route: &[String],
    (x, y): (f64, f64),
    current: &[&str],
    next: usize,
    stop_by: usize,
) -> Vec<(usize, Vec<String>)> {
    let nodes: Vec<&RouteNode> = route
        .iter()
        .filter_map(|id| world.graph.get_node(id))
        .collect();
    if nodes.len() != route.len() {
        return Vec::new();
    }
    let point = |n: &RouteNode| [n.position.x, n.position.y];
    let leg = |i: usize| -> Option<Vec<[f64; 2]>> {
        let (from, to) = (nodes.get(i)?, nodes.get(i + 1)?);
        Some(world.graph.shape(&from.id, &to.id).map_or_else(
            || vec![point(from), point(to)],
            |shape| shape.points.clone(),
        ))
    };
    let first = if next == 0 {
        nodes.first().map(|first| (0, vec![[x, y], point(first)]))
    } else {
        let (from, to) = (nodes[next - 1], nodes.get(next));
        to.map(|to| {
            let ahead = world.graph.shape(&from.id, &to.id).map_or_else(
                || {
                    LinkShape {
                        points: vec![point(from), point(to)],
                        length: distance(&point(from), &point(to)),
                    }
                    .ahead_of(x, y)
                },
                |shape| shape.ahead_of(x, y),
            );
            let mut way = vec![[x, y]];
            way.extend(ahead.into_iter().skip(1));
            (next - 1, way)
        })
    };
    let rest = (next..nodes.len().saturating_sub(1)).filter_map(|i| leg(i).map(|way| (i, way)));
    let mut seen: Vec<&str> = current.to_vec();
    let mut entries: Vec<(usize, Vec<String>)> = Vec::new();
    for (stop, way) in first.into_iter().chain(rest) {
        let met: Vec<&Zone> = world
            .traffic_zones_boxed()
            .filter(|(z, _)| !seen.contains(&z.id.as_str()))
            .filter(|(z, around)| around.meets(&way) && z.polygon.entry_along_path(&way).is_some())
            .map(|(z, _)| z)
            .collect();
        if met.is_empty() {
            continue;
        }
        seen.extend(met.iter().map(|z| z.id.as_str()));
        let met = met.iter().map(|z| z.id.clone());
        let at = point(nodes[stop]);
        match entries.last_mut() {
            Some((_, before)) if world.any_contains(before, at) => before.extend(met),
            _ => {
                entries.push((stop, met.collect()));
                if stop >= stop_by {
                    break;
                }
            }
        }
    }
    entries
}

/// For each robot of [`SCENE`]'s frame on a route, from where it stands and from
/// a point off to its side, heading for every fourth node of its route, read to
/// the route's end and to a node short of it, with and without the zones it
/// stands in left out, the zones its route enters are those a pass over every
/// zone for each link reads, in its order.
#[test]
fn the_zones_each_route_of_the_scene_enters_are_those_a_scan_reads() {
    let (seed, frame) = scene();
    let mut core = core_of(&seed);
    let inputs = frame_inputs(&mut core, &seed, &frame, true, None);
    assert_eq!(core.routes.len(), 204, "the frame's routes are laid");
    let world = core.world.as_ref().expect("a world");
    let (mut read, mut listed, mut joined) = (0, 0, 0);
    for input in &inputs {
        let Some(route) = core.routes.get(&input.robot_id) else {
            continue;
        };
        let (x, y) = input.position;
        for at in [(x, y), (x + 3.7, y - 2.9)] {
            let standing = world.zones_of(at.0, at.1);
            for current in [standing.as_slice(), &[]] {
                for next in (0..route.len()).step_by(4) {
                    for stop_by in [route.len(), next + 2] {
                        let entries =
                            world.route_entries(route, at.0, at.1, current, next, stop_by);
                        assert_eq!(
                            entries,
                            route_entries_scanned(world, route, at, current, next, stop_by),
                            "robot {} at {at:?}, next {next}, read to {stop_by}",
                            input.robot_id
                        );
                        read += 1;
                        listed += entries.len();
                        joined += entries.iter().filter(|(_, zones)| zones.len() > 1).count();
                    }
                }
            }
        }
    }
    assert!(
        read > 30_000 && listed > 70_000 && joined > 5_000,
        "{read} routes read, {listed} entries listed, {joined} of more than one zone"
    );
}

/// Where each robot of [`SCENE`]'s frame is, and on each zone's corners and
/// middle, the zones holding the point read off the grid are those a pass over
/// every zone reads, in its order.
#[test]
fn the_zones_holding_each_robot_of_the_scene_are_those_a_scan_reads() {
    let (seed, frame) = scene();
    let core = core_of(&seed);
    let world = core.world.as_ref().expect("a world");
    let robots = frame["robots"].as_array().expect("robots");
    let at_robots = robots.iter().map(|robot| {
        (
            robot["x"].as_f64().expect("x"),
            robot["y"].as_f64().expect("y"),
        )
    });
    let on_zones: Vec<(f64, f64)> = world
        .traffic_zones()
        .flat_map(|z| {
            let v = &z.polygon.vertices;
            #[expect(clippy::cast_precision_loss, reason = "a handful of vertices")]
            let n = v.len() as f64;
            let middle = (
                v.iter().map(|p| p[0]).sum::<f64>() / n,
                v.iter().map(|p| p[1]).sum::<f64>() / n,
            );
            v.iter()
                .map(|p| (p[0], p[1]))
                .chain([middle])
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(world.traffic_zones().count() > 50, "the scene's zones");
    let mut in_a_zone = 0;
    for (x, y) in at_robots.chain(on_zones) {
        let scanned: Vec<&str> = world
            .traffic_zones()
            .filter(|z| z.polygon.contains_point(x, y))
            .map(|z| z.id.as_str())
            .collect();
        assert_eq!(world.zones_of(x, y), scanned, "at ({x}, {y})");
        in_a_zone += usize::from(!scanned.is_empty());
    }
    assert!(in_a_zone > 50, "{in_a_zone} points in a zone");
}

/// What shaping every order for the ledger costs, and telling which of them
/// changed, with a run's orders held: a transport order for each mission the
/// scene's run had under way, between two nodes of its network.
#[test]
#[ignore = "prints timings"]
fn ledger_rows_of_a_run() {
    let (seed, frame) = scene();
    let mut core = core_of(&seed);
    let held = frame["missions_under_way"].as_u64().expect("missions");
    let (from, to) = (seed.nodes[0].id.as_str(), seed.nodes[1].id.as_str());
    for i in 0..held {
        let order = Order::new(
            OrderSource::OrderSimulator,
            OrderSpec::new(from, to, "pallet"),
        );
        core.submit_order(order, format!("BENCH-{i}"))
            .expect("an order");
    }
    let t = Instant::now();
    let mut rows = Vec::new();
    for _ in 0..5 {
        rows = core.order_ledger_rows(&[]);
    }
    let shaped = ms(t) / 5.0;
    let t = Instant::now();
    let mut bytes = 0;
    for row in &rows {
        let told = serde_json::to_string(&(&row.record, &row.missions, &row.bindings));
        bytes += told.expect("json").len();
    }
    let told = ms(t);
    let t = Instant::now();
    let mut stamps = Vec::new();
    for _ in 0..5 {
        stamps = core.order_ledger_stamps(&[]);
    }
    eprintln!(
        "{} orders, {} missions: rows shaped in {shaped:.1} ms · told apart in {told:.1} ms ({bytes} bytes) · {} stamps in {:.2} ms",
        rows.len(),
        core.missions.len(),
        stamps.len(),
        ms(t) / 5.0
    );
}

/// A tick that changes no order leaves every order's ledger stamp as it was, so
/// the ledger reads no row: the scene's run's work as 599 orders, 204 of them
/// under way on robots that report their tasks every tick. A task that then ends
/// moves the stamp of its order, and of no other.
#[test]
fn a_tick_that_changes_no_order_moves_no_ledger_stamp() {
    let (seed, frame) = scene();
    let mut core = core_of(&seed);
    let waiting = waiting_in(&frame).expect("the scene's missions");
    let inputs = frame_inputs(&mut core, &seed, &frame, true, Some(waiting));
    order_each_mission(&mut core, &seed);
    let tick = |core: &mut FleetCore, inputs: &[RobotInput]| {
        drop(core.begin_tick(inputs));
        core.finish_tick();
        core.order_ledger_stamps(inputs)
    };
    let settled = tick(&mut core, &inputs);
    assert_eq!(settled.len(), 599);
    for _ in 0..3 {
        assert_eq!(tick(&mut core, &inputs), settled, "no order changed");
    }

    let mut ended = inputs.clone();
    let robot = ended
        .iter_mut()
        .find(|input| input.reported_executing.is_some())
        .expect("a robot on a task");
    let task = robot.reported_executing.take().expect("its task");
    robot.reported_task = None;
    robot.task_events = vec![RobotTaskEvent::TaskCompleted {
        robot_id: robot.robot_id,
        task_id: task,
    }];
    let order = core.order_of_task(task).expect("the task's order");
    let after = tick(&mut core, &ended);
    let moved: Vec<Uuid> = settled
        .iter()
        .zip(&after)
        .filter(|(before, after)| before != after)
        .map(|(_, (order, _))| *order)
        .collect();
    assert_eq!(moved, [order], "the order whose task ended, alone");
}
