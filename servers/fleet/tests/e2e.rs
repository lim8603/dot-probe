//! Fleet Server end-to-end tests (TASK-051, MS-005 MVP).
//!
//! Drives the full orchestration stack — scheduler + planner (A*) + traffic
//! gating + energy policy — through **both** runtime paths (ADR-015 Dual-Loop):
//!
//! - **Async [`FleetRuntime`]** (production path, one tokio Actor per robot):
//!   wired to in-process simulated robots ([`SimAdapter`]). The Actor calls the
//!   port's `advance` hook each poll, so these tests exercise the *real*
//!   physics end-to-end — robots actually move, charge, and finish missions.
//! - **Sync [`FleetServer`]** (single-threaded decision driver): its tick does
//!   not advance robots (real adapters are I/O-driven; `advance` is a no-op),
//!   and it exposes no mutable session accessor, so the simulator cannot be
//!   stepped through it. The faithful E2E for the sync driver therefore feeds a
//!   **scripted port** that injects state/events — proving the decision logic
//!   (allocate → dispatch → gate → cancel → energy reserve) runs identically.
//!
//! Scenarios (per the decided scope): charge cycle, nav mission completion,
//! mission + charge running together, multi-robot zone contention, and mission
//! cancellation.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use probe_charger::{ChargerStatus, StubCharger};
use probe_event::{EventLog, ProbeEvent};
use probe_fleet_interface::{
    AdapterAck, AdapterError, Capabilities, FleetInterfacePort, Interrupt, RobotOperatingMode,
    RobotStateUpdated, RobotTaskEvent, TaskSpec, capability,
};
use probe_fleet_interface_stub::{SimAdapter, SimAdapterConfig};
use probe_fleet_server::runtime::DEFAULT_POLL_DT_MS;
use probe_fleet_server::{
    FleetRuntime, FleetServer, Mission, MissionSpec, MissionState, RobotSession, Task, TaskDag,
};
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::{Direction, Polygon, Pose, RouteGraph, RouteLink, RouteNode, Zone};
use uuid::Uuid;

// ───────────────────────── shared world + builders ─────────────────────────

fn node(id: &str, x: f64) -> RouteNode {
    node_at(id, x, 0.0)
}

fn node_at(id: &str, x: f64, y: f64) -> RouteNode {
    RouteNode {
        id: id.to_string(),
        label: None,
        position: Pose::new(x, y, 0.0),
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

fn square_zone(id: &str, x0: f64, x1: f64) -> Zone {
    Zone {
        id: id.to_string(),
        label: None,
        polygon: Polygon::new(vec![[x0, -5.0], [x1, -5.0], [x1, 5.0], [x0, 5.0]]),
        tags: vec![],
        rules_ref: None,
        work_instruction_ref: None,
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
        ],
    );
    let zones = vec![
        square_zone("ZA", -5.0, 5.0),
        square_zone("ZM", 5.0, 15.0),
        square_zone("ZB", 15.0, 25.0),
        // Dock zone around D(10, 8) — above the main line's y∈[-5, 5] band.
        Zone {
            id: "ZD".to_string(),
            label: None,
            polygon: Polygon::new(vec![[5.0, 5.0], [15.0, 5.0], [15.0, 11.0], [5.0, 11.0]]),
            tags: vec![],
            rules_ref: None,
            work_instruction_ref: None,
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

// ───────────────────────── async E2E (FleetRuntime + SimAdapter) ────────────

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

#[tokio::test]
async fn async_nav_mission_completes_with_zone_grants() {
    let (graph, zones) = line_world();
    let mut rt = async_runtime(graph, zones);

    let cfg = SimAdapterConfig::new(Uuid::new_v4(), nav_caps(), 7)
        .with_position(0.0, 0.0, 0.0)
        .with_max_velocity(8.0);
    rt.register_robot(RobotSession::new(Box::new(SimAdapter::new(cfg))));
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
    let cfg = SimAdapterConfig::new(Uuid::new_v4(), nav_caps(), 8)
        .with_position(0.0, 0.0, 0.0)
        .with_max_velocity(8.0)
        .with_initial_battery(0.2)
        .with_charge_rate(0.005);
    let robot_id = cfg.robot_id;
    rt.register_robot(RobotSession::new(Box::new(SimAdapter::new(cfg))));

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
    let m_cfg = SimAdapterConfig::new(Uuid::new_v4(), nav_caps(), 7)
        .with_position(0.0, 0.0, 0.0)
        .with_max_velocity(8.0);
    rt.register_robot(RobotSession::new(Box::new(SimAdapter::new(m_cfg))));
    rt.submit_mission(nav_mission("B", 20.0, 0.0))
        .expect("submit mission");

    // Robot 2: 20% SoC, no mission → fleet-managed charge at the dock.
    let c_cfg = SimAdapterConfig::new(Uuid::new_v4(), nav_caps(), 8)
        .with_position(0.0, 1.0, 0.0)
        .with_max_velocity(8.0)
        .with_initial_battery(0.2)
        .with_charge_rate(0.005);
    let charge_id = c_cfg.robot_id;
    rt.register_robot(RobotSession::new(Box::new(SimAdapter::new(c_cfg))));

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

    // Both start at A and diverge after the shared middle zone ZM: robot 1 → B,
    // robot 2 → the dock node D. They contend ZM (one waits) but never share a
    // destination zone, so both complete with no deadlock.
    let r1 = SimAdapterConfig::new(Uuid::new_v4(), nav_caps(), 11)
        .with_position(0.0, 0.0, 0.0)
        .with_max_velocity(8.0);
    let r2 = SimAdapterConfig::new(Uuid::new_v4(), nav_caps(), 12)
        .with_position(0.0, 1.0, 0.0)
        .with_max_velocity(8.0);
    rt.register_robot(RobotSession::new(Box::new(SimAdapter::new(r1))));
    rt.register_robot(RobotSession::new(Box::new(SimAdapter::new(r2))));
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

    let cfg = SimAdapterConfig::new(Uuid::new_v4(), nav_caps(), 7)
        .with_position(0.0, 0.0, 0.0)
        .with_max_velocity(2.0); // slow so it is still in-flight when cancelled
    rt.register_robot(RobotSession::new(Box::new(SimAdapter::new(cfg))));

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
            .expect("subscribe_state called twice (exactly-once contract, TASK-152 ④)")
    }
    fn subscribe_events(&self) -> Receiver<RobotTaskEvent> {
        self.event_rx
            .lock()
            .unwrap()
            .take()
            .expect("subscribe_events called twice (exactly-once contract, TASK-152 ④)")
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
    let mut state = RobotStateUpdated::new(robot_id, x, y, 0.0, RobotOperatingMode::Idle);
    state.set_battery(battery);
    state
}

#[test]
fn sync_mission_completes_through_ticks() {
    let (graph, zones) = line_world();
    let robot_id = Uuid::new_v4();
    let (port, handles) = scripted_port(robot_id, nav_caps());
    let mut server = sync_server(graph, zones);
    server.register_robot(RobotSession::new(Box::new(port)));

    handles
        .state_tx
        .send(idle_at(robot_id, 0.0, 0.0, 1.0))
        .unwrap();

    let mission = nav_mission("B", 20.0, 0.0);
    let mission_id = mission.id();
    server.submit_mission(mission).expect("submit");

    // Tick 1: reconcile Idle → allocate → dispatch the nav task.
    let report = server.tick();
    assert_eq!(report.allocations, 1);
    assert_eq!(report.dispatched, 1);
    let task_uuid = handles.dispatched.lock().unwrap()[0].task_id;

    // Robot reports it started then completed the task.
    handles
        .event_tx
        .send(RobotTaskEvent::TaskStarted {
            robot_id,
            task_id: task_uuid,
        })
        .unwrap();
    server.tick();
    handles
        .event_tx
        .send(RobotTaskEvent::TaskCompleted {
            robot_id,
            task_id: task_uuid,
        })
        .unwrap();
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
    let robot_id = Uuid::new_v4();
    let (port, handles) = scripted_port(robot_id, nav_caps());
    let mut server = sync_server(graph, zones);
    server.register_robot(RobotSession::new(Box::new(port)));

    handles
        .state_tx
        .send(idle_at(robot_id, 0.0, 0.0, 1.0))
        .unwrap();
    let mission = nav_mission("B", 20.0, 0.0);
    let mission_id = mission.id();
    server.submit_mission(mission).expect("submit");

    // Dispatch the task and mark it in-flight.
    server.tick();
    let task_uuid = handles.dispatched.lock().unwrap()[0].task_id;
    handles
        .event_tx
        .send(RobotTaskEvent::TaskStarted {
            robot_id,
            task_id: task_uuid,
        })
        .unwrap();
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
    let robot_id = Uuid::new_v4();
    let (port, handles) = scripted_port(robot_id, nav_caps());
    let mut server = sync_server(graph, zones)
        .with_charger(Box::new(StubCharger::new("dock-D", (10.0, 8.0), 7_000.0)))
        .with_energy_policy(0.25, 0.9);
    server.register_robot(RobotSession::new(Box::new(port)));

    // Idle robot at A with 20% battery (< 0.25 low threshold) and no mission.
    handles
        .state_tx
        .send(idle_at(robot_id, 0.0, 0.0, 0.2))
        .unwrap();

    let report = server.tick();

    // The energy policy reserved the charger and dispatched a nav-to-dock task.
    assert_eq!(
        report.dispatched, 1,
        "low-SoC robot should be sent to charge"
    );
    let spec = handles.dispatched.lock().unwrap()[0].clone();
    assert_eq!(spec.task_type, "navigate");
    assert_eq!(
        spec.target.as_deref(),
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
    let robot_id = Uuid::new_v4();
    let (port, handles) = scripted_port(robot_id, nav_caps());
    let mut server = sync_server(graph, zones)
        .with_charger(Box::new(StubCharger::new("dock-D", (10.0, 8.0), 7_000.0)))
        .with_energy_policy(0.25, 0.9);
    server.register_robot(RobotSession::new(Box::new(port)));

    // 80% battery — well above the low threshold, no mission.
    handles
        .state_tx
        .send(idle_at(robot_id, 0.0, 0.0, 0.8))
        .unwrap();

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
    let r1 = Uuid::new_v4();
    let r2 = Uuid::new_v4();
    let (p1, h1) = scripted_port(r1, nav_caps());
    let (p2, h2) = scripted_port(r2, nav_caps());
    let mut server = sync_server(graph, zones);
    server.register_robot(RobotSession::new(Box::new(p1)));
    server.register_robot(RobotSession::new(Box::new(p2)));

    // Robot 1 at A heads A→M→B; robot 2 at B heads B→M→A. They contend ZM.
    h1.state_tx.send(idle_at(r1, 0.0, 0.0, 1.0)).unwrap();
    h2.state_tx.send(idle_at(r2, 20.0, 0.0, 1.0)).unwrap();
    server
        .submit_mission(nav_mission("B", 20.0, 0.0))
        .expect("m1");
    server
        .submit_mission(nav_mission("A", 0.0, 0.0))
        .expect("m2");

    // Tick 1: both idle → allocate + dispatch (routes planned, gating issues
    // nothing yet because allocation runs after gating on the first tick).
    let d1 = server.tick();
    assert_eq!(d1.dispatched, 2);

    // Tick 2: both routed and want the middle zone ZM → the basic manager grants
    // the first robot (r1) and pauses the second (r2).
    server.tick();
    let pause_count = |h: &PortHandles| {
        h.interrupts
            .lock()
            .unwrap()
            .iter()
            .filter(|i| matches!(i, Interrupt::Pause))
            .count()
    };
    assert_eq!(
        pause_count(&h1),
        0,
        "granted robot (r1) should not be paused"
    );
    assert_eq!(
        pause_count(&h2),
        1,
        "waiting robot (r2) should be paused once"
    );
    assert!(event_names(server.event_log()).contains(&"ZoneEntryGranted"));
}
