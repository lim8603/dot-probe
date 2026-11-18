//! A conduit robot that falls silent goes offline (ADR-052, ADR-055).
//!
//! A robot on the fleet's own MQTT broker goes into a radio shadow: its
//! connection stays open, but nothing comes from it. Past the offline threshold
//! the fleet reads it as offline, raises `robot_comms_lost`, holds it out of
//! assignment and keeps its task waiting for it rather than handing it to the
//! robot standing by. A robot that only stands idle keeps beating and stays
//! online. Out of the shadow, the robot is back and the alarm clears.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use probe_fleet_interface::types::{Capabilities, capability};
use probe_fleet_interface_conduit::{ConduitHub, MqttConduitRobot};
use probe_fleet_server::runtime::DEFAULT_POLL_DT_MS;
use probe_fleet_server::snapshot::RobotSnapshot;
use probe_fleet_server::{FleetRuntime, Mission, MissionSpec, RobotSession, Task, TaskDag};
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::{Polygon, Pose, RouteGraph, RouteLink, RouteNode, Zone};
use uuid::Uuid;

/// Starts a plaintext broker on a free loopback port with the fleet's hub linked
/// to it, the way the fleet links its own.
fn start_broker() -> (u16, ConduitHub) {
    let port = probe_fleet_interface_conduit::test_port::loopback_test_port();
    let server = rumqttd::ServerSettings {
        name: "v4".to_owned(),
        listen: format!("127.0.0.1:{port}").parse().unwrap(),
        tls: None,
        next_connection_delay_ms: 0,
        connections: rumqttd::ConnectionSettings {
            connection_timeout_ms: 10_000,
            max_payload_size: 1024 * 1024,
            max_inflight_count: 100,
            auth: None,
            external_auth: None,
            dynamic_filters: false,
        },
    };
    let config = rumqttd::Config {
        id: 0,
        router: rumqttd::RouterConfig {
            max_connections: 100,
            max_outgoing_packet_count: 200,
            max_segment_size: 104_857_600,
            max_segment_count: 10,
            ..Default::default()
        },
        v4: Some(HashMap::from([("v4".to_owned(), server)])),
        ..Default::default()
    };
    let mut broker = rumqttd::Broker::new(config);
    let hub = ConduitHub::attach(&broker).unwrap();
    std::thread::spawn(move || {
        let _ = broker.start();
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    while std::net::TcpStream::connect(("127.0.0.1", port)).is_err() {
        assert!(Instant::now() <= deadline, "broker did not come up");
        std::thread::sleep(Duration::from_millis(20));
    }
    (port, hub)
}

fn node(id: &str, x: f64) -> RouteNode {
    RouteNode {
        enabled: true,
        id: id.to_owned(),
        label: None,
        position: Pose::new(x, 0.0, 0.0),
        constraints: vec![],
        service_point: false,
        wait_models: Vec::new(),
        arrival_radius: None,
    }
}

fn link(id: &str, from: &str, to: &str) -> [RouteLink; 2] {
    let one_way = |id: String, from: &str, to: &str| RouteLink {
        trajectory: None,
        enabled: true,
        id,
        from: from.to_owned(),
        to: to.to_owned(),
        speed_limit: None,
        cost: None,
        drive: None,
    };
    [
        one_way(id.to_owned(), from, to),
        one_way(format!("{id}~r"), to, from),
    ]
}

fn zone(id: &str, x0: f64, x1: f64) -> Zone {
    Zone {
        enabled: true,
        id: id.to_owned(),
        label: None,
        polygon: Polygon::new(vec![[x0, -5.0], [x1, -5.0], [x1, 5.0], [x0, 5.0]]),
        tags: vec![],
        rules_ref: None,
        work_instruction_ref: None,
        wait_models: Vec::new(),
    }
}

/// A line A(0)—M(10)—B(20), one zone per node: every route from A to B asks for
/// ZM first.
fn runtime() -> FleetRuntime {
    let graph = RouteGraph::from_nodes_and_links(
        vec![node("A", 0.0), node("M", 10.0), node("B", 20.0)],
        &[link("AM", "A", "M"), link("MB", "M", "B")].concat(),
    );
    let zones = vec![
        zone("ZA", -5.0, 5.0),
        zone("ZM", 5.0, 15.0),
        zone("ZB", 15.0, 25.0),
    ];
    FleetRuntime::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(graph.clone())),
        Box::new(BasicTrafficManager::new()),
    )
    .with_world(graph, zones)
}

/// A mission to drive to B, and the id of its one task.
fn to_b() -> (Mission, Uuid) {
    let task = Task::new("navigate")
        .with_capability(capability::NAVIGATION)
        .with_target("B");
    let task_id = task.id().as_uuid();
    let dag = TaskDag::new(vec![task]).unwrap();
    (Mission::new(MissionSpec::new("to-b"), dag), task_id)
}

/// Brings robot `id` up at A on the broker and registers its channel; returns
/// the switch that puts it in a radio shadow.
async fn attach(rt: &mut FleetRuntime, hub: &ConduitHub, port: u16, id: Uuid) -> Arc<AtomicBool> {
    let robot = MqttConduitRobot::new(id).at_pose(0.0, 0.0, 0.0);
    let shadow = robot.radio_shadow();
    robot.serve("127.0.0.1".to_owned(), port).await.unwrap();
    let mut caps = Capabilities::new();
    caps.add(capability::NAVIGATION);
    let adapter = hub.adapter(id, caps).unwrap();
    rt.register_robot(RobotSession::new(Box::new(adapter)));
    shadow
}

fn snapshot(rt: &FleetRuntime, id: Uuid) -> RobotSnapshot {
    rt.robot_snapshots()
        .into_iter()
        .find(|s| s.robot_id == id)
        .unwrap()
}

fn comms_alarm(rt: &FleetRuntime, id: Uuid) -> bool {
    rt.active_alarms()
        .any(|a| a.code.as_str() == "robot_comms_lost" && a.source == id.to_string())
}

/// Ticks the runtime a poll period apart until `done` holds or `budget` runs
/// out. Returns whether `done` was met.
async fn drive_until(
    rt: &mut FleetRuntime,
    budget: Duration,
    done: impl Fn(&FleetRuntime) -> bool,
) -> bool {
    let deadline = Instant::now() + budget;
    while Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(DEFAULT_POLL_DT_MS + 15)).await;
        rt.tick().await;
        if done(rt) {
            return true;
        }
    }
    false
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_robot_in_a_radio_shadow_goes_offline_keeps_its_task_and_comes_back() {
    let (port, hub) = start_broker();
    let mut rt = runtime();
    rt.comms().apply_secs(3).unwrap();

    let carrier = Uuid::new_v4();
    let shadow = attach(&mut rt, &hub, port, carrier).await;
    let (mission, task) = to_b();
    rt.submit_mission(mission).unwrap();
    let taken = drive_until(&mut rt, Duration::from_secs(5), |rt| {
        snapshot(rt, carrier).current_task == Some(task)
    })
    .await;
    assert!(taken, "the carrier never took the task");
    let spare = Uuid::new_v4();
    attach(&mut rt, &hub, port, spare).await;

    // Standing idle past the threshold is not silence: the spare robot beats.
    let idle_long = drive_until(&mut rt, Duration::from_secs(4), |_| false).await;
    assert!(!idle_long);
    assert!(
        !snapshot(&rt, spare).silent,
        "an idle robot read as offline"
    );
    assert!(snapshot(&rt, spare).is_available());

    shadow.store(true, Ordering::Relaxed);
    let since = Instant::now();
    let lost = drive_until(&mut rt, Duration::from_secs(8), |rt| {
        snapshot(rt, carrier).silent
    })
    .await;
    let after = since.elapsed();
    assert!(lost, "the silent robot never went offline");
    assert!(
        after >= Duration::from_millis(2_500),
        "offline after {after:?}, before the 3 s threshold"
    );
    // A snapshot judges silence when it is read, the core when it ticks: the
    // alarm follows within a tick of the robot reading as offline.
    let alarmed = drive_until(&mut rt, Duration::from_millis(500), |rt| {
        comms_alarm(rt, carrier)
    })
    .await;
    assert!(alarmed, "no robot_comms_lost alarm");
    assert!(!snapshot(&rt, carrier).is_available());

    // The task waits for its robot; the spare gets nothing.
    let handed = drive_until(&mut rt, Duration::from_secs(2), |rt| {
        snapshot(rt, spare).current_task.is_some()
    })
    .await;
    assert!(!handed, "the silent robot's task went to the spare");
    assert_eq!(rt.robot_of_task(task), Some(carrier));

    // Heard again, it settles before the alarm clears: half the threshold of
    // steady reports.
    shadow.store(false, Ordering::Relaxed);
    let heard = drive_until(&mut rt, Duration::from_secs(5), |rt| {
        !snapshot(rt, carrier).silent
    })
    .await;
    assert!(heard, "the robot was never heard again");
    assert!(snapshot(&rt, carrier).settling);
    assert!(comms_alarm(&rt, carrier), "cleared on the first report");
    let back = drive_until(&mut rt, Duration::from_secs(5), |rt| {
        !snapshot(rt, carrier).settling && !comms_alarm(rt, carrier)
    })
    .await;
    assert!(back, "the robot never came back from the shadow");
    assert_eq!(snapshot(&rt, carrier).current_task, Some(task));

    rt.shutdown().await;
}
