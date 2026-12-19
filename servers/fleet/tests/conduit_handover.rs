//! A conduit robot is handed over on the fleet's own broker (ADR-088).
//!
//! The robot announces its boot when it connects; the fleet answers with the
//! handover of that boot, once; the robot takes it and names the boot back in
//! its state frame, which is how the fleet knows it arrived.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use std::time::Duration;

use probe_fleet_interface::types::{Capabilities, capability};
use probe_fleet_interface_conduit::MqttConduitRobot;
use probe_fleet_server::{FleetRuntime, RobotSession};
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::{RouteGraph, RouteLink};
use uuid::Uuid;

use common::conduit::{drive_until, snapshot, start_broker};
use common::world::node;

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
