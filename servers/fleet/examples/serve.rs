//! Fleet Server async runtime demo.
//!
//! Wires the async [`FleetRuntime`] (one tokio Actor per robot, ADR-015 §2–§5)
//! to in-process simulated robots ([`StubAdapter`] from `probe-fleet-interface-stub`)
//! over a small line world `A—M—B` with a charge dock `D` off `M`, one zone per node.
//! It shows two things at once:
//!
//! - **Operator work + traffic:** robot 1 runs a nav mission `A→B`, with the
//!   per-hop traffic gate arbitrating zone entries (`ZoneEntryGranted`).
//! - **Energy policy:** robot 2 starts at 20% `SoC` with *no* mission. The fleet
//!   detects the low charge, reserves the charger at `D`, drives the robot there,
//!   charges it to target, then releases the charger, emitting `ChargingStarted` /
//!   `ChargingCompleted`. Charging is fleet-managed housekeeping, pinned to that
//!   robot (it never takes operator work).
//!
//! The runtime stays **sim-agnostic**: it only talks to the `FleetInterfacePort`;
//! the simulator advances through the port's `advance` hook.
//!
//! Run with:
//!
//! ```text
//! cargo run -p probe-fleet-server --example serve
//! ```
// Developer-run example binary, not shipped: a panic here is the tool telling
// the person who ran it that the input was wrong.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use probe_charger::StubCharger;
use probe_event::ProbeEvent;
use probe_fleet_interface::{Capabilities, capability};
use probe_fleet_interface_stub::{StubAdapter, StubAdapterConfig};
use probe_fleet_server::{FleetRuntime, Mission, MissionSpec, RobotSession, Task, TaskDag};
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::{Polygon, Pose, RouteGraph, RouteLink, RouteNode, Zone};
use uuid::Uuid;

fn node(id: &str, x: f64) -> RouteNode {
    node_at(id, x, 0.0)
}

fn node_at(id: &str, x: f64, y: f64) -> RouteNode {
    RouteNode {
        enabled: true,
        id: id.to_string(),
        label: None,
        position: Pose::new(x, y, 0.0),
        constraints: vec![],
        service_point: false,
        wait_models: Vec::new(),
        arrival_radius: None,
    }
}

/// A two-way corridor = two one-way links (ADR-072).
fn link(id: &str, from: &str, to: &str) -> [RouteLink; 2] {
    let one_way = |id: String, from: &str, to: &str| RouteLink {
        trajectory: None,
        enabled: true,
        id,
        from: from.to_string(),
        to: to.to_string(),
        speed_limit: None,
        cost: None,
        drive: None,
    };
    [
        one_way(id.to_string(), from, to),
        one_way(format!("{id}~r"), to, from),
    ]
}

fn zone(id: &str, x0: f64, x1: f64) -> Zone {
    Zone {
        enabled: true,
        id: id.to_string(),
        label: None,
        polygon: Polygon::new(vec![[x0, -5.0], [x1, -5.0], [x1, 5.0], [x0, 5.0]]),
        tags: vec![],
        rules_ref: None,
        work_instruction_ref: None,
        wait_models: Vec::new(),
    }
}

/// Line world `A(0) — M(10) — B(20)` with a charge-dock branch `D(10, 8)` off
/// `M`, one zone per node. The dock hangs off `M` (not at the line's end) so the
/// charging robot's path `A→M→D` never crosses the zone where the mission robot
/// parks at `B` — avoiding the basic traffic manager's 1-zone-1-robot block.
fn line_world() -> (RouteGraph, Vec<Zone>) {
    let graph = RouteGraph::from_nodes_and_links(
        vec![
            node("A", 0.0),
            node("M", 10.0),
            node("B", 20.0),
            node_at("D", 10.0, 8.0),
        ],
        &[
            link("AM", "A", "M"),
            link("MB", "M", "B"),
            link("MD", "M", "D"),
        ]
        .concat(),
    );
    let zones = vec![
        zone("ZA", -5.0, 5.0),
        zone("ZM", 5.0, 15.0),
        zone("ZB", 15.0, 25.0),
        // Dock zone around D(10, 8) — above the main line's y∈[-5, 5] band.
        Zone {
            enabled: true,
            id: "ZD".to_string(),
            label: None,
            polygon: Polygon::new(vec![[5.0, 5.0], [15.0, 5.0], [15.0, 11.0], [5.0, 11.0]]),
            tags: vec![],
            rules_ref: None,
            work_instruction_ref: None,
            wait_models: Vec::new(),
        },
    ];
    (graph, zones)
}

fn nav_caps() -> Capabilities {
    let mut caps = Capabilities::new();
    caps.add(capability::NAVIGATION).add(capability::DOCKING);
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
    .with_world(graph, zones)
    // A charge station at the dock node D (10, 8); charge an idle robot at or
    // below 25% `SoC`, stop at 90%.
    .with_charger(Box::new(StubCharger::new("dock-D", (10.0, 8.0), 7_000.0)))
    .with_energy_policy(0.25, 0.9);

    // Robot 1: healthy, runs a nav mission A→B.
    let healthy = StubAdapterConfig::new(Uuid::new_v4(), nav_caps(), 7)
        .with_position(0.0, 0.0, 0.0)
        .with_max_velocity(8.0);
    let healthy_id = healthy.robot_id;
    runtime.register_robot(RobotSession::new(Box::new(StubAdapter::new(healthy))));
    runtime
        .submit_mission(nav_mission("B", 20.0, 0.0))
        .expect("submit mission");

    // Robot 2: starts at 20% `SoC` with NO mission, so the fleet sends it to charge
    // at D (a fast charge rate keeps the demo short).
    let low = StubAdapterConfig::new(Uuid::new_v4(), nav_caps(), 8)
        .with_position(0.0, 1.0, 0.0)
        .with_max_velocity(8.0)
        .with_initial_battery(0.2)
        .with_charge_rate(0.002);
    let low_id = low.robot_id;
    runtime.register_robot(RobotSession::new(Box::new(StubAdapter::new(low))));

    println!("robot 1 → nav mission A→B; robot 2 (20% `SoC`) → fleet-managed charge at dock D");

    // Drive the 5 Hz tick until the mission completes AND the charge cycle ends.
    let poll = std::time::Duration::from_millis(45);
    let mut mission_done = false;
    for tick in 1..=400 {
        let report = runtime.tick().await;
        if report.missions_completed > 0 {
            mission_done = true;
        }
        if report.dispatched > 0 || report.missions_completed > 0 {
            println!(
                "tick {tick:>3} | sim_t={:>5}ms | dispatched={} completed={}",
                report.sim_time_ms, report.dispatched, report.missions_completed
            );
        }
        let charge_done = runtime
            .event_log()
            .events()
            .iter()
            .any(|e| ProbeEvent::type_name(e) == "ChargingCompleted");
        if mission_done && charge_done {
            break;
        }
        tokio::time::sleep(poll).await;
    }

    let count = |name: &str| {
        runtime
            .event_log()
            .events()
            .iter()
            .filter(|e| ProbeEvent::type_name(e) == name)
            .count()
    };
    let battery = |id: Uuid| {
        runtime
            .robot_snapshots()
            .into_iter()
            .find(|s| s.robot_id == id)
            .map_or(f64::NAN, |s| s.health.battery)
    };
    println!(
        "\nmission completed={} | zone grants={} | charging started={} completed={}",
        count("MissionCompleted"),
        count("ZoneEntryGranted"),
        count("ChargingStarted"),
        count("ChargingCompleted"),
    );
    println!(
        "final battery — robot 1: {:.0}% | robot 2: {:.0}% (was 20%)",
        battery(healthy_id) * 100.0,
        battery(low_id) * 100.0,
    );
    println!("chargers: {:?}", runtime.charger_readouts());
    println!("event log ({} events):", runtime.event_log().events().len());
    for event in runtime.event_log().events() {
        println!("  {}", ProbeEvent::type_name(event));
    }

    runtime.shutdown().await;
}
