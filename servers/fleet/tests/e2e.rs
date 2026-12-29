//! Fleet Server end-to-end tests.
//!
//! Drives the full orchestration stack (scheduler, A* planner, traffic gating,
//! energy policy) two ways:
//!
//! - **Async [`FleetRuntime`]** (production path, one tokio Actor per robot):
//!   wired to in-process simulated robots ([`StubAdapter`]). The Actor calls the
//!   port's `advance` hook each poll, so these tests exercise the *real*
//!   physics end-to-end: robots actually move, charge, and finish missions.
//! - **Scripted robots on [`FleetCore`]** (`common::sync_fleet`): a one-thread
//!   driver that does not advance robots (real adapters are I/O-driven), so the
//!   tests feed a **scripted port** that injects state and events, exercising
//!   the decision logic (allocate → dispatch → gate → cancel → energy reserve)
//!   without a sim.
//!
//! Scenarios: charge cycle, nav mission completion, mission and charge running
//! together, multi-robot zone contention, mission cancellation, and the order
//! path (completion, pickup before drop-off, both legs on one robot, refusal,
//! withdrawal, and a failed task failing its order).
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use std::time::Duration;

use probe_charger::{ChargerStatus, StubCharger};
use probe_fleet_interface::{Capabilities, Interrupt};
use probe_fleet_interface_stub::{StubAdapter, StubAdapterConfig};
use probe_fleet_server::runtime::DEFAULT_POLL_DT_MS;
use probe_fleet_server::{
    FleetRuntime, Mission, MissionState, Order, OrderSource, OrderSpec, OrderState, RobotSession,
};
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::{RouteGraph, Zone};
use uuid::Uuid;

use common::reports::first_reports;
use common::scripted::{PortHandles, scripted_port};
use common::sync_fleet::SyncFleet;
use common::world::{count_event, event_names, line_world, nav_caps, nav_mission};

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
        .map_or(f64::NAN, |s| s.known_battery())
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

// ───────────────────────── scripted robots (SyncFleet) ──────────────────────

/// Register a scripted robot on `fleet` and report it idle at `(x, y)` with
/// `battery`.
fn scripted_robot(fleet: &mut SyncFleet, x: f64, y: f64, battery: f64) -> (Uuid, PortHandles) {
    let robot_id = Uuid::new_v4();
    let (port, handles) = scripted_port(robot_id, nav_caps());
    fleet.register_robot(RobotSession::new(Box::new(port)));
    handles.state(robot_id, x, y, battery);
    (robot_id, handles)
}

#[test]
fn sync_mission_completes_through_ticks() {
    let (graph, zones) = line_world();
    let mut fleet = SyncFleet::new(graph, zones);
    let (robot_id, handles) = scripted_robot(&mut fleet, 0.0, 0.0, 1.0);

    let mission = nav_mission("B", 20.0, 0.0);
    let mission_id = mission.id();
    fleet.submit_mission(mission).expect("submit");

    // Tick 1: reconcile Idle → allocate → dispatch the nav task.
    let report = fleet.tick();
    assert_eq!(report.allocations, 1);
    assert_eq!(report.dispatched, 1);
    let task_uuid = handles.first_dispatched().task_id;

    // Robot reports it started then completed the task.
    handles.started(robot_id, task_uuid);
    fleet.tick();
    handles.completed(robot_id, task_uuid);
    let report = fleet.tick();
    assert_eq!(report.missions_completed, 1);

    let mission = fleet
        .core
        .missions()
        .iter()
        .find(|m| m.id() == mission_id)
        .unwrap();
    assert_eq!(mission.state(), MissionState::Completed);
    assert!(event_names(fleet.core.event_log()).contains(&"MissionCompleted"));
}

/// A robot that reports progress only on the state stream, as a conduit robot
/// does, becomes assignable again once it lists its task as completed.
#[test]
fn sync_a_state_only_robot_is_reassigned_after_reporting_completion() {
    let (graph, zones) = line_world();
    let mut fleet = SyncFleet::new(graph, zones);
    let (robot_id, handles) = scripted_robot(&mut fleet, 20.0, 0.0, 1.0);

    fleet
        .submit_mission(nav_mission("B", 20.0, 0.0))
        .expect("first");
    assert_eq!(fleet.tick().dispatched, 1);
    let first_task = handles.first_dispatched().task_id;

    handles.state_completed(robot_id, 20.0, 0.0, &[first_task]);
    fleet.tick();

    fleet
        .submit_mission(nav_mission("A", 0.0, 0.0))
        .expect("second");
    fleet.tick();
    let dispatched: Vec<Uuid> = handles
        .dispatched
        .lock()
        .unwrap()
        .iter()
        .map(|t| t.task_id)
        .collect();
    assert_eq!(
        dispatched.len(),
        2,
        "the second mission reaches the same robot"
    );
    assert_eq!(dispatched[0], first_task);
}

#[test]
fn sync_no_capable_robot_means_no_dispatch() {
    let (graph, zones) = line_world();
    let mut fleet = SyncFleet::new(graph, zones);
    // The robot lacks the navigation capability the mission needs.
    let robot_id = Uuid::new_v4();
    let (port, handles) = scripted_port(robot_id, Capabilities::new());
    fleet.register_robot(RobotSession::new(Box::new(port)));
    handles.state(robot_id, 0.0, 0.0, 1.0);

    fleet
        .submit_mission(nav_mission("B", 20.0, 0.0))
        .expect("submit");
    let report = fleet.tick();
    assert_eq!(report.allocations, 0);
    assert_eq!(report.dispatched, 0);
    assert!(handles.dispatched.lock().unwrap().is_empty());
}

#[test]
fn sync_a_robot_never_heard_from_is_not_allocated() {
    let (graph, zones) = line_world();
    let mut fleet = SyncFleet::new(graph, zones);
    // No state report: the robot stays offline and unavailable.
    let (port, handles) = scripted_port(Uuid::new_v4(), nav_caps());
    fleet.register_robot(RobotSession::new(Box::new(port)));

    fleet
        .submit_mission(nav_mission("B", 20.0, 0.0))
        .expect("submit");
    let report = fleet.tick();
    assert_eq!(report.dispatched, 0);
    assert!(handles.dispatched.lock().unwrap().is_empty());
}

#[test]
fn sync_cancel_mission_interrupts_robot_and_marks_cancelled() {
    let (graph, zones) = line_world();
    let mut fleet = SyncFleet::new(graph, zones);
    let (robot_id, handles) = scripted_robot(&mut fleet, 0.0, 0.0, 1.0);

    let mission = nav_mission("B", 20.0, 0.0);
    let mission_id = mission.id();
    fleet.submit_mission(mission).expect("submit");

    // Dispatch the task and mark it in-flight.
    fleet.tick();
    handles.started(robot_id, handles.first_dispatched().task_id);
    fleet.tick();

    fleet.cancel_mission(mission_id.as_uuid()).expect("cancel");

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
    let mission = fleet
        .core
        .missions()
        .iter()
        .find(|m| m.id() == mission_id)
        .unwrap();
    assert_eq!(mission.state(), MissionState::Cancelled);
}

#[test]
fn sync_low_soc_robot_reserves_charger_and_is_dispatched() {
    let (graph, zones) = line_world();
    let mut fleet = SyncFleet::new(graph, zones);
    fleet
        .core
        .register_charger(Box::new(StubCharger::new("dock-D", (10.0, 8.0), 7_000.0)));
    fleet.core.set_energy_policy(0.25, 0.9);

    // Idle robot at A with 20% battery (< 0.25 low threshold) and no mission.
    let (_, handles) = scripted_robot(&mut fleet, 0.0, 0.0, 0.2);

    let report = fleet.tick();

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
        fleet.core.charger_readouts()[0].1.status,
        ChargerStatus::Reserved,
        "charger should be reserved for the robot"
    );
}

#[test]
fn sync_healthy_robot_is_not_sent_to_charge() {
    let (graph, zones) = line_world();
    let mut fleet = SyncFleet::new(graph, zones);
    fleet
        .core
        .register_charger(Box::new(StubCharger::new("dock-D", (10.0, 8.0), 7_000.0)));
    fleet.core.set_energy_policy(0.25, 0.9);

    // 80% battery — well above the low threshold, no mission.
    let (_, handles) = scripted_robot(&mut fleet, 0.0, 0.0, 0.8);

    let report = fleet.tick();
    assert_eq!(report.dispatched, 0);
    assert!(handles.dispatched.lock().unwrap().is_empty());
    assert_eq!(
        fleet.core.charger_readouts()[0].1.status,
        ChargerStatus::Available
    );
}

#[test]
fn sync_two_robots_contend_a_zone_one_waits() {
    let (graph, zones) = line_world();
    let mut fleet = SyncFleet::new(graph, zones);

    // Robot 1 at A heads A→M→B; robot 2 at B heads B→M→A. They contend ZM.
    // Each is given its work while the other is not free to take it: the robot
    // already at a place would be given the work there.
    let (_, h1) = scripted_robot(&mut fleet, 0.0, 0.0, 1.0);
    fleet
        .submit_mission(nav_mission("B", 20.0, 0.0))
        .expect("m1");
    let d1 = fleet.tick();
    assert_eq!(d1.dispatched, 1);
    let (_, h2) = scripted_robot(&mut fleet, 20.0, 0.0, 1.0);
    fleet
        .submit_mission(nav_mission("A", 0.0, 0.0))
        .expect("m2");
    let d2 = fleet.tick();
    assert_eq!(d2.dispatched, 1);

    // Both routed and want the middle zone ZM → the basic manager grants
    // robot 1, asked first, and pauses robot 2.
    fleet.tick();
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
    assert!(event_names(fleet.core.event_log()).contains(&"ZoneEntryGranted"));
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
    first_reports(&rt).await;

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
    first_reports(&rt).await;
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

/// An order whose work cannot finish must still resolve: two robots fail it on the way to
/// the pickup, one after the other, and the order does not stay open forever.
#[tokio::test]
async fn async_a_failed_task_fails_its_mission_and_its_order() {
    let (graph, zones) = line_world();
    let mut rt = async_runtime(graph, zones);
    register_sim(&mut rt, sim_cfg(15, 0.0, 0.0, 8.0));
    register_sim(&mut rt, sim_cfg(16, 10.0, 0.0, 8.0));

    rt.submit_order(transport_order("B", "A"), "MES-4")
        .expect("submit order");

    // Let the first leg get under way, then E-stop its robot: the stub reports
    // its in-flight task as failed.
    let at_work = |rt: &FleetRuntime| {
        let snapshots = rt.robot_snapshots();
        let its = snapshots.iter().find(|s| s.current_task.is_some());
        its.map(|s| s.robot_id)
    };
    let mut stopped = Vec::new();
    for _ in 0..2 {
        assert_eq!(count_event(rt.event_log(), "OrderFailed"), 0, "too early");
        let under_way = drive_until(&mut rt, 60, |rt| at_work(rt).is_some()).await;
        assert!(under_way, "the order should have reached a robot");
        let robot = at_work(&rt).expect("under way");
        rt.interrupt_robot(robot, Interrupt::EmergencyStop).await;
        assert!(drive_until(&mut rt, 60, |rt| at_work(rt) != Some(robot)).await);
        stopped.push(robot);
    }
    assert_ne!(stopped[0], stopped[1]);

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
