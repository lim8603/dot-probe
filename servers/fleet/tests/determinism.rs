//! Determinism regression gate.
//!
//! Runs the same scripted scenario repeatedly through the **sync** decision
//! driver ([`FleetServer`]), the deterministic runtime path (ADR-015): no wall
//! clock, no tokio, robots driven by a scripted port. Every run must produce an
//! **identical event log** (diff = 0) once the only intentionally random field,
//! freshly minted `Uuid`s (`event_id`, mission/task ids), is normalized away by
//! first-appearance aliasing. The aliasing preserves *referential* structure: a
//! UUID that repeats must repeat identically in both runs, so a swapped
//! robot/task assignment still fails the diff.
//!
//! `cargo test --workspace` picks it up with no DB and no feature flags, so any
//! plugin or core change that lets nondeterminism leak into the decision path
//! (unordered map iteration, time- or randomness-dependent ordering) turns the
//! diff red.
//!
//! The async `FleetRuntime` path polls on wall-clock sleeps and is not covered
//! here; the sync decision driver is the determinism boundary.
//!
//! Structural limit: all runs share one process, so nondeterminism keyed on
//! process-global state (a per-process hash seed, a `static`/`OnceLock`
//! initialized on the first run, address-dependent ordering stable within one
//! address space) produces identical logs here and only diverges across
//! processes. Catching that class needs a spawn-per-run harness; until one
//! exists, treat a cross-machine or CI-only diff as this gate's blind spot rather
//! than as flakiness.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

use probe_charger::StubCharger;
use probe_event::{EventLog, ProbeEvent};
use probe_fleet_interface::{
    AdapterAck, AdapterError, Capabilities, FleetInterfacePort, Interrupt, RobotRunState,
    RobotStateUpdated, RobotTaskEvent, TaskSpec, capability,
};
use probe_fleet_server::{FleetServer, Mission, MissionSpec, RobotSession, Task, TaskDag};
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::{Polygon, Pose, RouteGraph, RouteLink, RouteNode, Zone};
use serde_json::Value;
use uuid::Uuid;

// ───────────────────────── world ────────────────────────────────────────────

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

fn square_zone(id: &str, x0: f64, x1: f64) -> Zone {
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

/// Line world `A(0) — M(10) — B(20)` plus dock `D(10, 8)` off `M` (the same
/// shape the E2E suite drives, kept local so the two suites stay independent).
fn line_world() -> (RouteGraph, Vec<Zone>) {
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
        square_zone("ZA", -5.0, 5.0),
        square_zone("ZM", 5.0, 15.0),
        square_zone("ZB", 15.0, 25.0),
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

fn nav_mission(target: &str, tx: f64, ty: f64) -> Mission {
    let task = Task::new("navigate")
        .with_capability(capability::NAVIGATION)
        .with_target(target)
        .with_param("target_x", serde_json::json!(tx))
        .with_param("target_y", serde_json::json!(ty));
    let dag = TaskDag::new(vec![task]).expect("valid single-task dag");
    Mission::new(MissionSpec::new("determinism-mission"), dag)
}

// ───────────────────────── scripted port (pinned ids) ───────────────────────

/// Scripted robot interface with **pinned** adapter/robot ids so both runs
/// start from byte-identical inputs (the E2E port mints random ids).
struct ScriptedPort {
    adapter_id: Uuid,
    robot_id: Uuid,
    caps: Capabilities,
    state_rx: Mutex<Option<Receiver<RobotStateUpdated>>>,
    event_rx: Mutex<Option<Receiver<RobotTaskEvent>>>,
    dispatched: Arc<Mutex<Vec<TaskSpec>>>,
}

struct PortHandles {
    state_tx: Sender<RobotStateUpdated>,
    event_tx: Sender<RobotTaskEvent>,
    dispatched: Arc<Mutex<Vec<TaskSpec>>>,
}

fn scripted_port(robot_id: Uuid, caps: Capabilities) -> (ScriptedPort, PortHandles) {
    let (state_tx, state_rx) = mpsc::channel();
    let (event_tx, event_rx) = mpsc::channel();
    let dispatched = Arc::new(Mutex::new(Vec::new()));
    let port = ScriptedPort {
        // Derived, not random: the adapter id must match across runs.
        adapter_id: Uuid::from_u128(robot_id.as_u128() ^ 0xFEED),
        robot_id,
        caps,
        state_rx: Mutex::new(Some(state_rx)),
        event_rx: Mutex::new(Some(event_rx)),
        dispatched: Arc::clone(&dispatched),
    };
    let handles = PortHandles {
        state_tx,
        event_tx,
        dispatched,
    };
    (port, handles)
}

impl FleetInterfacePort for ScriptedPort {
    fn adapter_id(&self) -> Uuid {
        self.adapter_id
    }
    fn robot_id(&self) -> Uuid {
        self.robot_id
    }
    fn capabilities(&self) -> &Capabilities {
        &self.caps
    }
    fn dispatch(&mut self, task: &TaskSpec) -> Result<AdapterAck, AdapterError> {
        self.dispatched.lock().unwrap().push(task.clone());
        Ok(AdapterAck::Accepted)
    }
    fn interrupt(&mut self, _interrupt: &Interrupt) -> Result<AdapterAck, AdapterError> {
        Ok(AdapterAck::Accepted)
    }
    fn subscribe_state(&self) -> Receiver<RobotStateUpdated> {
        self.state_rx
            .lock()
            .unwrap()
            .take()
            .expect("subscribe_state called twice (exactly-once contract)")
    }
    fn subscribe_events(&self) -> Receiver<RobotTaskEvent> {
        self.event_rx
            .lock()
            .unwrap()
            .take()
            .expect("subscribe_events called twice (exactly-once contract)")
    }
}

impl PortHandles {
    fn state(&self, robot_id: Uuid, x: f64, y: f64, battery: f64) {
        let mut state = RobotStateUpdated::new(robot_id, x, y, 0.0, RobotRunState::Idle);
        state.set_battery(battery);
        self.state_tx.send(state).unwrap();
    }
    fn started(&self, robot_id: Uuid, task_id: Uuid) {
        self.event_tx
            .send(RobotTaskEvent::TaskStarted { robot_id, task_id })
            .unwrap();
    }
    fn completed(&self, robot_id: Uuid, task_id: Uuid) {
        self.event_tx
            .send(RobotTaskEvent::TaskCompleted { robot_id, task_id })
            .unwrap();
    }
    /// The most recent task the server dispatched to this robot.
    fn last_task(&self) -> Uuid {
        self.dispatched
            .lock()
            .unwrap()
            .last()
            .expect("dispatched")
            .task_id
    }
}

// ───────────────────────── UUID normalization ───────────────────────────────

/// Replace every UUID-shaped string with `uuid-N` in first-appearance order.
/// Fresh ids (`event_id`, mission/task uuids) then compare equal across runs
/// as long as their *pattern of reuse* is identical; a run that hands a task
/// to a different robot changes the pattern and fails the diff.
fn canonicalize_uuids(value: &mut Value, aliases: &mut HashMap<String, String>) {
    match value {
        Value::String(s) => {
            if Uuid::parse_str(s).is_ok() {
                let next = format!("uuid-{}", aliases.len());
                let alias = aliases.entry(s.clone()).or_insert(next);
                s.clone_from(alias);
            }
        }
        Value::Array(items) => {
            for item in items {
                canonicalize_uuids(item, aliases);
            }
        }
        Value::Object(map) => {
            for (_, item) in map.iter_mut() {
                canonicalize_uuids(item, aliases);
            }
        }
        _ => {}
    }
}

fn canonical_log(log: &EventLog) -> String {
    let json = log.to_json().expect("serialize event log");
    let mut value: Value = serde_json::from_str(&json).expect("parse event log");
    canonicalize_uuids(&mut value, &mut HashMap::new());
    serde_json::to_string_pretty(&value).expect("re-serialize event log")
}

fn event_names(log: &EventLog) -> Vec<&'static str> {
    log.events().iter().map(ProbeEvent::type_name).collect()
}

// ───────────────────────── the scenario ─────────────────────────────────────

/// Outcome of one scripted run: the canonicalized event log, the event names
/// and the per-tick report counts.
struct ScenarioRun {
    canonical_log: String,
    names: Vec<&'static str>,
    /// Per-tick `(allocations, dispatched, missions_completed)`.
    reports: Vec<(usize, usize, usize)>,
}

/// One full scripted run: an operator mission (A→B) racing two fleet-managed
/// charge cycles (both docks at `D`), with zone contention over `ZM`. Two
/// concurrent charge assignments make the run sensitive to unordered map
/// iteration in the energy policy — exactly the class of regression this gate
/// exists to catch. Returns the canonicalized event log plus the per-tick
/// report counts.
fn run_scenario() -> ScenarioRun {
    let (graph, zones) = line_world();
    let r1 = Uuid::from_u128(0xA1); // mission robot at A
    let r2 = Uuid::from_u128(0xB2); // low-SoC robot at B
    let r3 = Uuid::from_u128(0xC3); // low-SoC robot at A
    let (p1, h1) = scripted_port(r1, nav_caps());
    let (p2, h2) = scripted_port(r2, nav_caps());
    let (p3, h3) = scripted_port(r3, nav_caps());

    let mut server = FleetServer::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(graph.clone())),
        Box::new(BasicTrafficManager::new()),
    )
    .with_world(graph, zones)
    .with_charger(Box::new(StubCharger::new("dock-D1", (10.0, 8.0), 7_000.0)))
    .with_charger(Box::new(StubCharger::new("dock-D2", (10.0, 8.0), 7_000.0)))
    .with_energy_policy(0.25, 0.9);
    server.register_robot(RobotSession::new(Box::new(p1)));
    server.register_robot(RobotSession::new(Box::new(p2)));
    server.register_robot(RobotSession::new(Box::new(p3)));

    let mut reports = Vec::new();
    let mut tick = |server: &mut FleetServer| {
        let report = server.tick();
        reports.push((
            report.allocations,
            report.dispatched,
            report.missions_completed,
        ));
    };

    // Tick 1 — everyone reports in; the mission is allocated to r1 and both
    // low-SoC robots are sent to their docks.
    h1.state(r1, 0.0, 0.0, 1.0);
    h2.state(r2, 20.0, 0.0, 0.2);
    // Beside r1 at A, within the node's arrival radius: a robot a metre off both
    // node and link could set off for nowhere without crossing open ground.
    h3.state(r3, 0.0, 0.1, 0.2);
    server
        .submit_mission(nav_mission("B", 20.0, 0.0))
        .expect("submit");
    tick(&mut server);

    let mission_task = h1.last_task();
    let nav2 = h2.last_task();
    let nav3 = h3.last_task();

    // Tick 2 — all three accept and start their nav tasks.
    h1.started(r1, mission_task);
    h2.started(r2, nav2);
    h3.started(r3, nav3);
    tick(&mut server);

    // Tick 3 — both charge robots arrive at the dock; the mission robot is
    // mid-route in ZM. Arrival completes the nav leg → Docking stage dispatches
    // the charge task.
    h1.state(r1, 10.0, 0.0, 1.0);
    h2.state(r2, 10.0, 8.0, 0.2);
    h3.state(r3, 10.0, 8.0, 0.2);
    h2.completed(r2, nav2);
    h3.completed(r3, nav3);
    tick(&mut server);

    let charge2 = h2.last_task();
    let charge3 = h3.last_task();

    // Tick 4 — both robots latch onto their chargers (Charging stage).
    h2.started(r2, charge2);
    h3.started(r3, charge3);
    tick(&mut server);

    // Tick 5 — both batteries hit the 90% target in the same tick: the energy
    // policy walks its assignment map for two robots at once (the ordering
    // hazard under test) and completes both cycles.
    h2.state(r2, 10.0, 8.0, 0.95);
    h3.state(r3, 10.0, 8.0, 0.95);
    tick(&mut server);

    // Tick 6 — the mission robot finishes A→B.
    h1.state(r1, 20.0, 0.0, 1.0);
    h1.completed(r1, mission_task);
    tick(&mut server);

    // Two settle ticks — nothing new may happen, deterministically.
    tick(&mut server);
    tick(&mut server);

    ScenarioRun {
        canonical_log: canonical_log(server.event_log()),
        names: event_names(server.event_log()),
        reports,
    }
}

// ───────────────────────── the gate ─────────────────────────────────────────

#[test]
fn same_scripted_inputs_produce_identical_event_log() {
    // Detection power is probabilistic per re-run: a 2-entry map (exactly the
    // "two concurrent charge assignments" this scenario stages) iterates in
    // the same order across two fresh `RandomState` seeds ~50% of the time, so
    // a single re-run would pass such a regression half the time and then
    // flake on unrelated PRs. Repeating the (IO-free, sub-second) scenario
    // drives the miss rate down to ~(1/2)^(RUNS-1).
    const RUNS: usize = 6;
    let a = run_scenario();

    // The scenario must be non-trivial before the diff means anything.
    assert!(
        a.names.contains(&"MissionCompleted"),
        "scenario must complete the mission, got {:?}",
        a.names
    );
    // Two cycles, not one: the ordering hazard needs both assignments live at once.
    let count = |name: &str| a.names.iter().filter(|n| **n == name).count();
    assert!(
        count("ChargingStarted") == 2 && count("ChargingCompleted") == 2,
        "scenario must start and complete two charge cycles, got {:?}",
        a.names
    );
    // The traffic gate must actually run: if a routing change quietly stops
    // robots from crossing zones, the gate would go blind to traffic-order
    // regressions while staying green.
    assert!(
        a.names.contains(&"ZoneEntryGranted"),
        "scenario must exercise the zone traffic gate, got {:?}",
        a.names
    );

    for run in 1..RUNS {
        let b = run_scenario();
        assert_eq!(
            a.reports, b.reports,
            "run {run}: per-tick decision counts must be identical across runs"
        );
        // Name sequence first: on regression this diff reads much better than
        // the full canonical JSON below.
        assert_eq!(
            a.names, b.names,
            "run {run}: event name sequence must be identical across runs"
        );
        // The core gate: full event log, byte-identical after UUID aliasing.
        assert_eq!(
            a.canonical_log, b.canonical_log,
            "run {run}: same scripted inputs must produce an identical event log (determinism regression)"
        );
    }
}
