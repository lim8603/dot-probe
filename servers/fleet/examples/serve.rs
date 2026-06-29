//! Fleet Server async runtime demo (TASK-049 slice).
//!
//! Wires the async [`FleetRuntime`] (one tokio Actor per robot, ADR-015 §2–§5)
//! to in-process simulated robots ([`SimAdapter`] from `probe-fleet-interface-stub`)
//! over a small line world `A—M—B—C` with one zone per node. Both robots start
//! at `A` and head the same way to **different** destinations (robot 1 → `C`,
//! robot 2 → `B`), so they **queue one zone at a time**: the per-hop traffic
//! gate grants the leader and pauses the follower until each zone frees
//! (ADR-015 §1), and both still complete (no head-on deadlock).
//!
//! Demonstrates the in-tick planner + traffic auto-wiring (TASK-049 part d): the
//! tick snaps each robot pose to a route node, plans `A→M→B`, and arbitrates the
//! per-hop zone entries — emitting `ZoneEntryGranted` events along the way.
//!
//! The runtime stays **sim-agnostic**: it only talks to the `FleetInterfacePort`;
//! the simulator advances through the port's `advance` hook.
//!
//! Run with:
//!
//! ```text
//! cargo run -p probe-fleet-server --example serve
//! ```

use probe_event::ProbeEvent;
use probe_fleet_interface::{Capabilities, capability};
use probe_fleet_interface_stub::{SimAdapter, SimAdapterConfig};
use probe_fleet_server::{FleetRuntime, Mission, MissionSpec, RobotSession, Task, TaskDag};
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::{Direction, Polygon, Pose, RouteGraph, RouteLink, RouteNode, Zone};
use uuid::Uuid;

fn node(id: &str, x: f64) -> RouteNode {
    RouteNode {
        id: id.to_string(),
        label: None,
        position: Pose::new(x, 0.0, 0.0),
        constraints: vec![],
    }
}

fn link(id: &str, from: &str, to: &str) -> RouteLink {
    RouteLink {
        id: id.to_string(),
        from: from.to_string(),
        to: to.to_string(),
        direction: Direction::Bidirectional,
        speed_limit: None,
        cost: None,
    }
}

fn zone(id: &str, x0: f64, x1: f64) -> Zone {
    Zone {
        id: id.to_string(),
        label: None,
        polygon: Polygon::new(vec![[x0, -5.0], [x1, -5.0], [x1, 5.0], [x0, 5.0]]),
        tags: vec![],
        rules_ref: None,
        work_instruction_ref: None,
    }
}

/// Line world `A(0) — M(10) — B(20) — C(30)` with one zone per node.
fn line_world() -> (RouteGraph, Vec<Zone>) {
    let graph = RouteGraph::from_nodes_and_links(
        vec![
            node("A", 0.0),
            node("M", 10.0),
            node("B", 20.0),
            node("C", 30.0),
        ],
        &[
            link("AM", "A", "M"),
            link("MB", "M", "B"),
            link("BC", "B", "C"),
        ],
    );
    let zones = vec![
        zone("ZA", -5.0, 5.0),
        zone("ZM", 5.0, 15.0),
        zone("ZB", 15.0, 25.0),
        zone("ZC", 25.0, 35.0),
    ];
    (graph, zones)
}

fn nav_caps() -> Capabilities {
    let mut caps = Capabilities::new();
    caps.add(capability::NAVIGATION);
    caps
}

/// A mission to navigate to node `target` at world position `(tx, ty)`.
fn nav_mission(target: &str, tx: f64, ty: f64) -> Mission {
    let task = Task::new("navigate")
        .with_capability(capability::NAVIGATION)
        .with_target(target)
        .with_param("target_x", serde_json::json!(tx))
        .with_param("target_y", serde_json::json!(ty));
    let dag = TaskDag::new(vec![task]).expect("valid single-task dag");
    Mission::new(MissionSpec::new("demo-mission"), dag)
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt::init();

    let (graph, zones) = line_world();
    let mut runtime = FleetRuntime::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(graph.clone())),
        Box::new(BasicTrafficManager::new()),
    )
    .with_world(graph, zones);

    // Two robots starting in zone ZA, leader (robot 1) → C, follower → B. They
    // queue one zone at a time and both finish in distinct end zones.
    let plan = [("C", 30.0, 0.0_f64), ("B", 20.0, 1.0)];
    for (idx, &(target, tx, lane)) in plan.iter().enumerate() {
        let seed = 7 + u64::try_from(idx).unwrap_or(0);
        let config = SimAdapterConfig::new(Uuid::new_v4(), nav_caps(), seed)
            .with_position(0.0, lane, 0.0)
            .with_max_velocity(8.0);
        runtime.register_robot(RobotSession::new(Box::new(SimAdapter::new(config))));
        runtime
            .submit_mission(nav_mission(target, tx, lane))
            .expect("submit mission");
    }
    let robots = plan.len();
    println!(
        "registered {robots} robots heading from A (robot 1→C, robot 2→B), queueing through zones"
    );

    // Drive the 5 Hz tick until both missions complete (bounded).
    let poll = std::time::Duration::from_millis(45);
    let mut completed = 0;
    for tick in 1..=400 {
        let report = runtime.tick().await;
        completed += report.missions_completed;
        if report.dispatched > 0 || report.missions_completed > 0 {
            println!(
                "tick {tick:>3} | sim_t={:>5}ms | dispatched={} completed={}",
                report.sim_time_ms, report.dispatched, report.missions_completed
            );
        }
        if completed >= robots {
            break;
        }
        tokio::time::sleep(poll).await;
    }

    let granted = runtime
        .event_log()
        .events()
        .iter()
        .filter(|e| ProbeEvent::type_name(e) == "ZoneEntryGranted")
        .count();
    println!("\n{completed}/{robots} missions completed | {granted} zone entries granted");
    println!("event log ({} events):", runtime.event_log().events().len());
    for event in runtime.event_log().events() {
        println!("  {}", ProbeEvent::type_name(event));
    }

    runtime.shutdown().await;
}
