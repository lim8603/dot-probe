//! A conduit robot is handed over on the fleet's own broker (ADR-088).
//!
//! The robot announces its boot when it connects; the fleet answers with the
//! handover of that boot, once; the robot takes it and names the boot back in
//! its state frame, which is how the fleet knows it arrived.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::collections::HashMap;
use std::time::{Duration, Instant};

use probe_fleet_interface::types::{Capabilities, capability};
use probe_fleet_interface_conduit::{ConduitHub, MqttConduitRobot};
use probe_fleet_server::runtime::DEFAULT_POLL_DT_MS;
use probe_fleet_server::snapshot::RobotSnapshot;
use probe_fleet_server::{FleetRuntime, RobotSession};
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::{Pose, RouteGraph, RouteLink, RouteNode};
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

/// Two nodes, A and B, one link between them.
fn runtime() -> FleetRuntime {
    let link = |id: &str, from: &str, to: &str| RouteLink {
        trajectory: None,
        enabled: true,
        id: id.to_owned(),
        from: from.to_owned(),
        to: to.to_owned(),
        speed_limit: None,
        cost: None,
        drive: None,
    };
    let graph = RouteGraph::from_nodes_and_links(
        vec![node("A", 0.0), node("B", 10.0)],
        &[link("AB", "A", "B"), link("BA", "B", "A")],
    );
    FleetRuntime::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(graph.clone())),
        Box::new(BasicTrafficManager::new()),
    )
    .with_world(graph, Vec::new())
}

fn snapshot(rt: &FleetRuntime, id: Uuid) -> RobotSnapshot {
    rt.robot_snapshots()
        .into_iter()
        .find(|s| s.robot_id == id)
        .unwrap()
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

/// The robot's announcement is answered with the handover of its boot, the
/// robot takes it and names the boot back, and the fleet reads it handed over.
/// It is sent once: a robot that took it is not sent it again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_robot_that_announces_is_handed_over_once() {
    let (port, hub) = start_broker();
    let mut rt = runtime();
    let id = Uuid::new_v4();
    let robot = MqttConduitRobot::new(id).at_pose(0.0, 0.0, 0.0);
    let boot = robot.boot_id().to_owned();
    let taken = robot.handover_receiver();
    robot.serve("127.0.0.1".to_owned(), port).await.unwrap();
    let mut caps = Capabilities::new();
    caps.add(capability::NAVIGATION);
    rt.register_robot(RobotSession::new(Box::new(hub.adapter(id, caps).unwrap())));

    assert!(
        drive_until(&mut rt, Duration::from_secs(10), |rt| {
            snapshot(rt, id).handover.handed_over()
        })
        .await,
        "the robot was not handed over"
    );
    let handover = snapshot(&rt, id).handover;
    assert_eq!(handover.announce.unwrap().boot_id, boot);
    assert_eq!(
        handover.report.handover_boot_id.as_deref(),
        Some(boot.as_str())
    );
    assert!(handover.heard_wall_ms.is_some());

    // Past the resend pace, still one handover taken.
    drive_until(&mut rt, Duration::from_secs(6), |_| false).await;
    assert_eq!(*taken.borrow(), vec![boot]);
}
