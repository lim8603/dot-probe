//! Fleet Server end-to-end tests.
//!
//! Drives the full orchestration stack (scheduler, A* planner, traffic gating,
//! energy policy) through **both** runtime paths (ADR-015 Dual-Loop):
//!
//! - **Async [`FleetRuntime`]** (production path, one tokio Actor per robot):
//!   wired to in-process simulated robots ([`StubAdapter`]). The Actor calls the
//!   port's `advance` hook each poll, so these tests exercise the *real*
//!   physics end-to-end: robots actually move, charge, and finish missions.
//! - **Sync [`FleetServer`]** (single-threaded decision driver): its tick does
//!   not advance robots (real adapters are I/O-driven; `advance` is a no-op),
//!   and it exposes no mutable session accessor, so the simulator cannot be
//!   stepped through it. The sync tests therefore feed a **scripted port** that
//!   injects state and events, exercising the decision logic (allocate →
//!   dispatch → gate → cancel → energy reserve) without a sim.
//!
//! Scenarios: charge cycle, nav mission completion, mission and charge running
//! together, multi-robot zone contention, mission cancellation, and the order
//! path (completion, pickup before drop-off, both legs on one robot, refusal,
//! withdrawal, and a failed task failing its order).
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use probe_charger::{ChargerStatus, StubCharger};
use probe_event::{EventLog, ProbeEvent};
use probe_fleet_interface::{
    AdapterAck, AdapterError, Capabilities, FleetInterfacePort, Interrupt, RobotRunState,
    RobotStateUpdated, RobotTaskEvent, TaskSpec, capability,
};
use probe_fleet_interface_stub::{StubAdapter, StubAdapterConfig};
use probe_fleet_server::runtime::DEFAULT_POLL_DT_MS;
use probe_fleet_server::{
    FleetRuntime, FleetServer, Mission, MissionSpec, MissionState, Order, OrderSource, OrderSpec,
    OrderState, RobotSession, Task, TaskDag,
};
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::{Polygon, Pose, RouteGraph, RouteLink, RouteNode, Zone};
use uuid::Uuid;

// ───────────────────────── shared world + builders ─────────────────────────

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

/// Line world `A(0) — M(10) — B(20)` with a charge-dock branch `D(10, 8)` off
/// `M`, one zone per node. The dock hangs off `M` so a robot driving to the dock
/// (`A→M→D`) shares only `ZA`/`ZM` with a mission robot heading to `B` — they
/// contend the middle zone but never the same destination zone.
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
        square_zone("ZA", -5.0, 5.0),
        square_zone("ZM", 5.0, 15.0),
        square_zone("ZB", 15.0, 25.0),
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
    Mission::new(MissionSpec::new("e2e-mission"), dag)
}

fn event_names(log: &EventLog) -> Vec<&'static str> {
    log.events().iter().map(ProbeEvent::type_name).collect()
}

fn count_event(log: &EventLog, name: &str) -> usize {
    log.events()
        .iter()
        .filter(|e| ProbeEvent::type_name(e) == name)
        .count()
}

// ───────────────────────── async E2E (FleetRuntime + StubAdapter) ────────────

fn async_runtime(graph: RouteGraph, zones: Vec<Zone>) -> FleetRuntime {
    FleetRuntime::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(graph.clone())),
        Box::new(BasicTrafficManager::new()),
    )
    .with_world(graph, zones)
}

/// Tick the runtime, sleeping a poll period each iteration so the per-robot
/// Actors actually step their sims before the next tick reads them, until
/// `done` holds or the tick budget runs out. Returns whether `done` was met.
async fn drive_until<F>(rt: &mut FleetRuntime, max_ticks: usize, done: F) -> bool
where
    F: Fn(&FleetRuntime) -> bool,
{
    let poll = Duration::from_millis(DEFAULT_POLL_DT_MS + 15);
    for _ in 0..max_ticks {
        tokio::time::sleep(poll).await;
        rt.tick().await;
        if done(rt) {
            return true;
        }
    }
    false
}

fn battery_of(rt: &FleetRuntime, id: Uuid) -> f64 {
    rt.robot_snapshots()
        .into_iter()
        .find(|s| s.robot_id == id)
        .map_or(f64::NAN, |s| s.health.battery)
}

/// Sim robot config at `(x, y)` with the standard nav caps and `vel` m/s.
fn sim_cfg(seed: u64, x: f64, y: f64, vel: f64) -> StubAdapterConfig {
    StubAdapterConfig::new(Uuid::new_v4(), nav_caps(), seed)
        .with_position(x, y, 0.0)
        .with_max_velocity(vel)
}

/// Register a simulated robot on the runtime, returning its id.
fn register_sim(rt: &mut FleetRuntime, cfg: StubAdapterConfig) -> Uuid {
    let robot_id = cfg.robot_id;
    rt.register_robot(RobotSession::new(Box::new(StubAdapter::new(cfg))));
    robot_id
}

#[tokio::test]
async fn async_nav_mission_completes_with_zone_grants() {
    let (graph, zones) = line_world();
    let mut rt = async_runtime(graph, zones);

    register_sim(&mut rt, sim_cfg(7, 0.0, 0.0, 8.0));
    rt.submit_mission(nav_mission("B", 20.0, 0.0))
        .expect("submit mission");

    let completed = drive_until(&mut rt, 200, |rt| {
        count_event(rt.event_log(), "MissionCompleted") > 0
    })
    .await;
    assert!(completed, "nav mission should complete through the runtime");

    let names = event_names(rt.event_log());
    assert!(names.contains(&"MissionStarted"));
    assert!(names.contains(&"MissionCompleted"));
    // Per-hop traffic gating granted zone entries along A→M→B.
    assert!(
        names.contains(&"ZoneEntryGranted"),
        "per-hop gating should grant zone entries, got {names:?}"
    );

    rt.shutdown().await;
}

#[tokio::test]
async fn async_charge_cycle_completes() {
    let (graph, zones) = line_world();
    let mut rt = async_runtime(graph, zones)
        .with_charger(Box::new(StubCharger::new("dock-D", (10.0, 8.0), 7_000.0)))
        .with_energy_policy(0.25, 0.9);

    // Idle robot starting at 20% SoC and NO mission → the fleet sends it to the
    // dock, charges it to target, then releases the charger.
    let robot_id = register_sim(
        &mut rt,
        sim_cfg(8, 0.0, 0.0, 8.0)
            .with_initial_battery(0.2)
            .with_charge_rate(0.005),
    );

    let charged = drive_until(&mut rt, 400, |rt| {
        count_event(rt.event_log(), "ChargingCompleted") > 0
    })
    .await;
    assert!(charged, "charge cycle should reach ChargingCompleted");

    let names = event_names(rt.event_log());
    assert!(
        names.contains(&"ChargingStarted"),
        "charge cycle should emit ChargingStarted, got {names:?}"
    );
    assert!(
        battery_of(&rt, robot_id) >= 0.9,
        "robot should be charged to the 90% target, got {}",
        battery_of(&rt, robot_id)
    );
    // The charger is released back to Available after the cycle.
    assert_eq!(
        rt.charger_readouts()[0].1.status,
        ChargerStatus::Available,
        "charger should be released after charging"
    );

    rt.shutdown().await;
}

#[tokio::test]
async fn async_mission_and_charge_run_together() {
    let (graph, zones) = line_world();
    let mut rt = async_runtime(graph, zones)
        .with_charger(Box::new(StubCharger::new("dock-D", (10.0, 8.0), 7_000.0)))
        .with_energy_policy(0.25, 0.9);

    // Robot 1: healthy, runs a nav mission A→B.
    register_sim(&mut rt, sim_cfg(7, 0.0, 0.0, 8.0));
    rt.submit_mission(nav_mission("B", 20.0, 0.0))
        .expect("submit mission");

    // Robot 2: 20% SoC, no mission → fleet-managed charge at the dock.
    let charge_id = register_sim(
        &mut rt,
        sim_cfg(8, 0.0, 0.1, 8.0)
            .with_initial_battery(0.2)
            .with_charge_rate(0.005),
    );

    let both_done = drive_until(&mut rt, 400, |rt| {
        count_event(rt.event_log(), "MissionCompleted") > 0
            && count_event(rt.event_log(), "ChargingCompleted") > 0
    })
    .await;
    assert!(
        both_done,
        "operator mission and fleet charge should both finish in one runtime"
    );
    assert!(battery_of(&rt, charge_id) >= 0.9);

    rt.shutdown().await;
}

#[tokio::test]
async fn async_two_robots_contend_a_zone_and_both_complete() {
    let (graph, zones) = line_world();
    let mut rt = async_runtime(graph, zones);

    // Both start at A: robot 1 heads to B, robot 2 to the dock node D. Both
    // routes cross ZM, so the traffic gate has to order them; neither shares a
    // destination zone, so both must complete with no deadlock.
    register_sim(&mut rt, sim_cfg(11, 0.0, 0.0, 8.0));
    register_sim(&mut rt, sim_cfg(12, 0.0, 0.1, 8.0));
    rt.submit_mission(nav_mission("B", 20.0, 0.0)).expect("m1");
    rt.submit_mission(nav_mission("D", 10.0, 8.0)).expect("m2");

    let both = drive_until(&mut rt, 400, |rt| {
        count_event(rt.event_log(), "MissionCompleted") >= 2
    })
    .await;
    assert!(
        both,
        "both contending missions should complete (no deadlock)"
    );
    assert!(event_names(rt.event_log()).contains(&"ZoneEntryGranted"));

    rt.shutdown().await;
}

#[tokio::test]
async fn async_cancel_mission_marks_cancelled() {
    let (graph, zones) = line_world();
    let mut rt = async_runtime(graph, zones);

    // Slow so it is still in-flight when cancelled.
    register_sim(&mut rt, sim_cfg(7, 0.0, 0.0, 2.0));

    let mission = nav_mission("B", 20.0, 0.0);
    let mission_id = mission.id();
    rt.submit_mission(mission).expect("submit mission");

    // Let it dispatch and start moving, but not finish.
    let started = drive_until(&mut rt, 40, |rt| {
        count_event(rt.event_log(), "MissionStarted") > 0
    })
    .await;
    assert!(started, "mission should start before cancellation");

    rt.cancel_mission(mission_id.as_uuid())
        .await
        .expect("cancel mission");

    let cancelled = rt
        .missions()
        .iter()
        .find(|m| m.id() == mission_id)
        .map(Mission::state);
    assert_eq!(cancelled, Some(MissionState::Cancelled));

    rt.shutdown().await;
}

// ───────────────────────── sync E2E (FleetServer + scripted port) ───────────

/// A test-driven robot interface: the test holds the tx handles to inject state
/// reports and task events, and shared logs of what the server dispatched and
/// which interrupts it sent. Mirrors the production port contract without a sim
/// (the sync server never advances adapters — see the module docs).
struct ScriptedPort {
    adapter_id: Uuid,
    robot_id: Uuid,
    caps: Capabilities,
    state_rx: Mutex<Option<Receiver<RobotStateUpdated>>>,
    event_rx: Mutex<Option<Receiver<RobotTaskEvent>>>,
    dispatched: Arc<Mutex<Vec<TaskSpec>>>,
    interrupts: Arc<Mutex<Vec<Interrupt>>>,
}

struct PortHandles {
    state_tx: Sender<RobotStateUpdated>,
    event_tx: Sender<RobotTaskEvent>,
    dispatched: Arc<Mutex<Vec<TaskSpec>>>,
    interrupts: Arc<Mutex<Vec<Interrupt>>>,
}

fn scripted_port(robot_id: Uuid, caps: Capabilities) -> (ScriptedPort, PortHandles) {
    let (state_tx, state_rx) = mpsc::channel();
    let (event_tx, event_rx) = mpsc::channel();
    let dispatched = Arc::new(Mutex::new(Vec::new()));
    let interrupts = Arc::new(Mutex::new(Vec::new()));
    let port = ScriptedPort {
        adapter_id: Uuid::new_v4(),
        robot_id,
        caps,
        state_rx: Mutex::new(Some(state_rx)),
        event_rx: Mutex::new(Some(event_rx)),
        dispatched: Arc::clone(&dispatched),
        interrupts: Arc::clone(&interrupts),
    };
    let handles = PortHandles {
        state_tx,
        event_tx,
        dispatched,
        interrupts,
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
    fn interrupt(&mut self, interrupt: &Interrupt) -> Result<AdapterAck, AdapterError> {
        self.interrupts.lock().unwrap().push(interrupt.clone());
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

fn sync_server(graph: RouteGraph, zones: Vec<Zone>) -> FleetServer {
    FleetServer::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(graph.clone())),
        Box::new(BasicTrafficManager::new()),
    )
    .with_world(graph, zones)
}

fn idle_at(robot_id: Uuid, x: f64, y: f64, battery: f64) -> RobotStateUpdated {
    let mut state = RobotStateUpdated::new(robot_id, x, y, 0.0, RobotRunState::Idle);
    state.set_battery(battery);
    state
}

/// Register a scripted robot and report it idle at `(x, y)` with `battery`.
fn scripted_robot(server: &mut FleetServer, x: f64, y: f64, battery: f64) -> (Uuid, PortHandles) {
    let robot_id = Uuid::new_v4();
    let (port, handles) = scripted_port(robot_id, nav_caps());
    server.register_robot(RobotSession::new(Box::new(port)));
    handles
        .state_tx
        .send(idle_at(robot_id, x, y, battery))
        .unwrap();
    (robot_id, handles)
}

impl PortHandles {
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
    /// The first task the server dispatched to this robot.
    fn first_dispatched(&self) -> TaskSpec {
        self.dispatched.lock().unwrap()[0].clone()
    }
    fn pause_count(&self) -> usize {
        self.interrupts
            .lock()
            .unwrap()
            .iter()
            .filter(|i| matches!(i, Interrupt::Pause))
            .count()
    }
}

#[test]
fn sync_mission_completes_through_ticks() {
    let (graph, zones) = line_world();
    let mut server = sync_server(graph, zones);
    let (robot_id, handles) = scripted_robot(&mut server, 0.0, 0.0, 1.0);

    let mission = nav_mission("B", 20.0, 0.0);
    let mission_id = mission.id();
    server.submit_mission(mission).expect("submit");

    // Tick 1: reconcile Idle → allocate → dispatch the nav task.
    let report = server.tick();
    assert_eq!(report.allocations, 1);
    assert_eq!(report.dispatched, 1);
    let task_uuid = handles.first_dispatched().task_id;

    // Robot reports it started then completed the task.
    handles.started(robot_id, task_uuid);
    server.tick();
    handles.completed(robot_id, task_uuid);
    let report = server.tick();
    assert_eq!(report.missions_completed, 1);

    let mission = server
        .missions()
        .iter()
        .find(|m| m.id() == mission_id)
        .unwrap();
    assert_eq!(mission.state(), MissionState::Completed);
    assert!(event_names(server.event_log()).contains(&"MissionCompleted"));
}

#[test]
fn sync_cancel_mission_interrupts_robot_and_marks_cancelled() {
    let (graph, zones) = line_world();
    let mut server = sync_server(graph, zones);
    let (robot_id, handles) = scripted_robot(&mut server, 0.0, 0.0, 1.0);

    let mission = nav_mission("B", 20.0, 0.0);
    let mission_id = mission.id();
    server.submit_mission(mission).expect("submit");

    // Dispatch the task and mark it in-flight.
    server.tick();
    handles.started(robot_id, handles.first_dispatched().task_id);
    server.tick();

    server.cancel_mission(mission_id.as_uuid()).expect("cancel");

    // The executing robot received a CancelTask interrupt.
    assert!(
        handles
            .interrupts
            .lock()
            .unwrap()
            .iter()
            .any(|i| matches!(i, Interrupt::CancelTask { .. })),
        "cancelled robot should get a CancelTask interrupt"
    );
    let mission = server
        .missions()
        .iter()
        .find(|m| m.id() == mission_id)
        .unwrap();
    assert_eq!(mission.state(), MissionState::Cancelled);
}

#[test]
fn sync_low_soc_robot_reserves_charger_and_is_dispatched() {
    let (graph, zones) = line_world();
    let mut server = sync_server(graph, zones)
        .with_charger(Box::new(StubCharger::new("dock-D", (10.0, 8.0), 7_000.0)))
        .with_energy_policy(0.25, 0.9);

    // Idle robot at A with 20% battery (< 0.25 low threshold) and no mission.
    let (_, handles) = scripted_robot(&mut server, 0.0, 0.0, 0.2);

    let report = server.tick();

    // The energy policy reserved the charger and dispatched a nav-to-dock task.
    assert_eq!(
        report.dispatched, 1,
        "low-SoC robot should be sent to charge"
    );
    let spec = handles.first_dispatched();
    assert_eq!(spec.task_type, "navigate");
    assert_eq!(
        spec.target
            .as_ref()
            .map(probe_fleet_interface::TaskBinding::place),
        Some("D"),
        "should route to the dock node"
    );
    assert_eq!(
        server.charger_readouts()[0].1.status,
        ChargerStatus::Reserved,
        "charger should be reserved for the robot"
    );
}

#[test]
fn sync_healthy_robot_is_not_sent_to_charge() {
    let (graph, zones) = line_world();
    let mut server = sync_server(graph, zones)
        .with_charger(Box::new(StubCharger::new("dock-D", (10.0, 8.0), 7_000.0)))
        .with_energy_policy(0.25, 0.9);

    // 80% battery — well above the low threshold, no mission.
    let (_, handles) = scripted_robot(&mut server, 0.0, 0.0, 0.8);

    let report = server.tick();
    assert_eq!(report.dispatched, 0);
    assert!(handles.dispatched.lock().unwrap().is_empty());
    assert_eq!(
        server.charger_readouts()[0].1.status,
        ChargerStatus::Available
    );
}

#[test]
fn sync_two_robots_contend_a_zone_one_waits() {
    let (graph, zones) = line_world();
    let mut server = sync_server(graph, zones);

    // Robot 1 at A heads A→M→B; robot 2 at B heads B→M→A. They contend ZM.
    // Each is given its work while the other is not free to take it: the robot
    // already at a place would be given the work there.
    let (_, h1) = scripted_robot(&mut server, 0.0, 0.0, 1.0);
    server
        .submit_mission(nav_mission("B", 20.0, 0.0))
        .expect("m1");
    let d1 = server.tick();
    assert_eq!(d1.dispatched, 1);
    let (_, h2) = scripted_robot(&mut server, 20.0, 0.0, 1.0);
    server
        .submit_mission(nav_mission("A", 0.0, 0.0))
        .expect("m2");
    let d2 = server.tick();
    assert_eq!(d2.dispatched, 1);

    // Both routed and want the middle zone ZM → the basic manager grants
    // robot 1, asked first, and pauses robot 2.
    server.tick();
    assert_eq!(
        h1.pause_count(),
        0,
        "granted robot (r1) should not be paused"
    );
    assert_eq!(
        h2.pause_count(),
        1,
        "waiting robot (r2) should be paused once"
    );
    assert!(event_names(server.event_log()).contains(&"ZoneEntryGranted"));
}

// ───────────────────────── order axis ───────────────────────────────────────

/// An upstream order for `origin → destination`.
fn transport_order(origin: &str, destination: &str) -> Order {
    Order::new(
        OrderSource::OrderSimulator,
        OrderSpec::new(origin, destination, "pallet"),
    )
}

/// An order handed in by an upstream system turns into work, the work runs,
/// and the order reports back as completed.
#[tokio::test]
async fn async_order_flows_from_intake_to_completion() {
    let (graph, zones) = line_world();
    let mut rt = async_runtime(graph, zones);
    register_sim(&mut rt, sim_cfg(11, 0.0, 0.0, 8.0));

    rt.submit_order(transport_order("M", "B"), "MES-1")
        .expect("submit order");

    let done = drive_until(&mut rt, 400, |rt| {
        count_event(rt.event_log(), "OrderCompleted") > 0
    })
    .await;
    assert!(done, "the order should complete through the runtime");

    let names = event_names(rt.event_log());
    assert!(names.contains(&"OrderReceived"), "got {names:?}");
    assert!(names.contains(&"MissionCompleted"));
    // Received is recorded before the missions it produced — the order enters
    // the fleet's world first, and every later duration is measured from there.
    let received = names.iter().position(|n| *n == "OrderReceived");
    let started = names.iter().position(|n| *n == "MissionStarted");
    assert!(
        received < started,
        "OrderReceived must precede its missions"
    );

    let record = &rt.orders()[0];
    assert_eq!(record.external_id(), "MES-1");
    assert_eq!(record.order().state(), OrderState::Completed);
    assert_eq!(record.missions().len(), 1);

    rt.shutdown().await;
}

/// A transport order must make the robot actually visit the pickup before
/// the drop-off: a mission that skips past the origin is not the order the
/// upstream placed.
#[tokio::test]
async fn async_order_visits_the_pickup_before_the_dropoff() {
    let (graph, zones) = line_world();
    let mut rt = async_runtime(graph, zones);
    let robot = register_sim(&mut rt, sim_cfg(12, 0.0, 0.0, 8.0));

    // Pick up at M(10, 0), drop off back at A(0, 0): if the second leg ran
    // first the robot would never leave the origin and this would pass
    // vacuously — so assert it reached M in between.
    rt.submit_order(transport_order("M", "A"), "MES-2")
        .expect("submit order");

    // `drive_until` takes an `Fn`, so the observation is recorded through a Cell.
    let reached_pickup = std::cell::Cell::new(false);
    let done = drive_until(&mut rt, 400, |rt| {
        if rt
            .robot_snapshots()
            .iter()
            .any(|s| s.robot_id == robot && (s.x - 10.0).abs() < 0.6)
        {
            reached_pickup.set(true);
        }
        count_event(rt.event_log(), "OrderCompleted") > 0
    })
    .await;

    assert!(done, "the order should complete");
    assert!(
        reached_pickup.get(),
        "the robot never visited the pickup node M"
    );
    let back = rt
        .robot_snapshots()
        .into_iter()
        .find(|s| s.robot_id == robot)
        .expect("robot");
    assert!(
        back.x.abs() < 0.6,
        "expected the drop-off at A, got {}",
        back.x
    );

    rt.shutdown().await;
}

/// Both legs of a transport run on **one** robot. Without that binding the
/// greedy scheduler hands the second leg to whichever robot is listed first,
/// and the payload stays behind on the other one.
#[tokio::test]
async fn async_both_legs_of_a_transport_run_on_one_robot() {
    let (graph, zones) = line_world();
    let mut rt = async_runtime(graph, zones);
    // Two idle robots — the condition under which first-fit would switch.
    let r1 = register_sim(&mut rt, sim_cfg(13, 0.0, 0.0, 8.0));
    let r2 = register_sim(&mut rt, sim_cfg(14, 0.0, 0.0, 8.0));

    rt.submit_order(transport_order("M", "B"), "MES-3")
        .expect("submit order");

    // Record every robot that held a task on any tick.
    let carriers: std::cell::RefCell<std::collections::HashSet<Uuid>> =
        std::cell::RefCell::new(std::collections::HashSet::new());
    let done = drive_until(&mut rt, 400, |rt| {
        for snapshot in rt.robot_snapshots() {
            if snapshot.current_task.is_some() {
                carriers.borrow_mut().insert(snapshot.robot_id);
            }
        }
        count_event(rt.event_log(), "OrderCompleted") > 0
    })
    .await;

    let carriers = carriers.into_inner();
    assert!(done, "the order should complete");
    assert_eq!(
        carriers.len(),
        1,
        "both legs must run on one robot, saw {carriers:?} (r1={r1}, r2={r2})"
    );
    assert_eq!(count_event(rt.event_log(), "TaskCompleted"), 2);

    rt.shutdown().await;
}

/// The upstream path end to end (ADR-034): an order the fleet cannot carry is
/// **refused with a reason**, through the real runtime, not just the core, so
/// the upstream hears a verdict instead of the order vanishing.
#[tokio::test]
async fn async_an_unroutable_order_is_refused_through_the_runtime() {
    let (graph, zones) = line_world();
    let mut rt = async_runtime(graph, zones);
    register_sim(&mut rt, sim_cfg(21, 0.0, 0.0, 8.0));
    let host = probe_fleet_server::host_queue::QueuedHost::new(
        "order-sim",
        probe_host_interface::HostSystem::Simulator,
    );
    rt.set_host(Box::new(host.clone()));

    // `PLATFORM-9` is not in this world — the order names a place we do not have.
    host.submit(probe_host_interface::HostOrder::new(
        "MES-E2E-1",
        "M",
        "PLATFORM-9",
        "pallet",
    ));

    let judged = drive_until(&mut rt, 40, |_| host.status_of("MES-E2E-1").is_some()).await;
    assert!(judged, "the tick must answer the upstream");

    let report = host.status_of("MES-E2E-1").expect("verdict");
    assert_eq!(report.state, probe_host_interface::HostOrderState::Rejected);
    assert_eq!(
        report.reason,
        Some(probe_host_interface::HostRejectionReason::DestinationUnavailable)
    );
    assert_eq!(count_event(rt.event_log(), "OrderRejected"), 1);
    assert_eq!(
        count_event(rt.event_log(), "OrderReceived"),
        0,
        "a refused order was never received"
    );
    assert!(rt.missions().is_empty(), "nothing may be planned for it");

    rt.shutdown().await;
}

/// A withdrawal reaches the robot: the order goes terminal, its mission is
/// cancelled, and the carrier is named — in a transport the payload's location
/// is what the operator's next move turns on.
#[tokio::test]
async fn async_a_cancelled_order_stops_the_robot_carrying_it() {
    let (graph, zones) = line_world();
    let mut rt = async_runtime(graph, zones);
    let robot = register_sim(&mut rt, sim_cfg(22, 0.0, 0.0, 8.0));
    let host = probe_fleet_server::host_queue::QueuedHost::new(
        "order-sim",
        probe_host_interface::HostSystem::Simulator,
    );
    rt.set_host(Box::new(host.clone()));
    host.submit(probe_host_interface::HostOrder::new(
        "MES-E2E-2",
        "M",
        "B",
        "pallet",
    ));

    // Wait until a robot is actually carrying it, so this is `InFlight` and not
    // a withdrawal that beat the dispatch.
    let carrying = drive_until(&mut rt, 80, |rt| {
        rt.robot_snapshots()
            .iter()
            .any(|s| s.robot_id == robot && s.current_task.is_some())
    })
    .await;
    assert!(carrying, "the order should have reached a robot");

    host.cancel("MES-E2E-2");
    let withdrawn = drive_until(&mut rt, 80, |rt| {
        count_event(rt.event_log(), "OrderCancelled") > 0
    })
    .await;
    assert!(withdrawn, "the cancellation must be acted on");

    assert_eq!(rt.orders()[0].order().state(), OrderState::Cancelled);
    let report = host.status_of("MES-E2E-2").expect("verdict");
    assert_eq!(
        report.state,
        probe_host_interface::HostOrderState::Cancelled
    );
    assert_eq!(
        report.cancel_kind,
        Some(probe_host_interface::HostCancelKind::InFlight)
    );
    // The robot must actually be released — a withdrawn order whose robot keeps
    // driving is not withdrawn.
    // (`carrying` above proves the robot did hold a task, so this is a real
    // transition rather than a condition that was true all along.)
    let released = drive_until(&mut rt, 40, |rt| {
        rt.robot_snapshots()
            .iter()
            .all(|s| s.robot_id != robot || s.current_task.is_none())
    })
    .await;
    assert!(released, "the carrier must be freed");

    rt.shutdown().await;
}

/// An order whose work cannot finish must still resolve: a failed task fails
/// its mission and its order, so the order does not stay open forever.
#[tokio::test]
async fn async_a_failed_task_fails_its_mission_and_its_order() {
    let (graph, zones) = line_world();
    let mut rt = async_runtime(graph, zones);
    let robot = register_sim(&mut rt, sim_cfg(15, 0.0, 0.0, 8.0));

    rt.submit_order(transport_order("B", "A"), "MES-4")
        .expect("submit order");

    // Let the first leg get under way, then E-stop the robot: the stub reports
    // its in-flight task as failed.
    let under_way = drive_until(&mut rt, 60, |rt| {
        rt.robot_snapshots()
            .iter()
            .any(|s| s.robot_id == robot && s.current_task.is_some())
    })
    .await;
    assert!(under_way, "the order should have reached a robot");
    rt.interrupt_robot(robot, Interrupt::EmergencyStop).await;

    let resolved = drive_until(&mut rt, 200, |rt| {
        count_event(rt.event_log(), "OrderFailed") > 0
    })
    .await;
    assert!(resolved, "a failed task must resolve its order");

    let names = event_names(rt.event_log());
    assert!(names.contains(&"MissionFailed"), "got {names:?}");
    assert_eq!(rt.orders()[0].order().state(), OrderState::Failed);

    rt.shutdown().await;
}
