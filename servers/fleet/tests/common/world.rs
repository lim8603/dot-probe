//! The small line world and the missions the scripted-robot suites share.

use probe_event::{EventLog, ProbeEvent};
use probe_fleet_interface::{Capabilities, capability};
use probe_fleet_server::{Mission, MissionSpec, Task, TaskDag};
use probe_world::{Polygon, Pose, RouteGraph, RouteLink, RouteNode, Zone};

/// A node on the x axis.
pub fn node(id: &str, x: f64) -> RouteNode {
    node_at(id, x, 0.0)
}

pub fn node_at(id: &str, x: f64, y: f64) -> RouteNode {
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
pub fn link(id: &str, from: &str, to: &str) -> [RouteLink; 2] {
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

pub fn zone(id: &str, x0: f64, x1: f64) -> Zone {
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
/// `M`, one zone per node. The dock hangs off `M` so a robot driving to the dock
/// (`A→M→D`) shares only `ZA`/`ZM` with a mission robot heading to `B` — they
/// contend the middle zone but never the same destination zone.
pub fn line_world() -> (RouteGraph, Vec<Zone>) {
    let graph = RouteGraph::from_nodes_and_links(
        vec![
            node_at("A", 0.0, 0.0),
            node_at("M", 10.0, 0.0),
            node_at("B", 20.0, 0.0),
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

pub fn nav_caps() -> Capabilities {
    let mut caps = Capabilities::new();
    caps.add(capability::NAVIGATION).add(capability::DOCKING);
    caps
}

/// A mission to navigate to node `target` at world position `(tx, ty)`.
pub fn nav_mission(target: &str, tx: f64, ty: f64) -> Mission {
    let task = Task::new("navigate")
        .with_capability(capability::NAVIGATION)
        .with_target(target)
        .with_param("target_x", serde_json::json!(tx))
        .with_param("target_y", serde_json::json!(ty));
    let dag = TaskDag::new(vec![task]).expect("valid single-task dag");
    Mission::new(MissionSpec::new("nav-mission"), dag)
}

pub fn event_names(log: &EventLog) -> Vec<&'static str> {
    log.events().iter().map(ProbeEvent::type_name).collect()
}

pub fn count_event(log: &EventLog, name: &str) -> usize {
    log.events()
        .iter()
        .filter(|e| ProbeEvent::type_name(e) == name)
        .count()
}
