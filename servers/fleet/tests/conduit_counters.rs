//! A counters command asked through the fleet reaches a conduit robot and its
//! answer comes back, and a robot that cannot be asked is answered at once.
//! See ADR-091.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::time::{Duration, Instant};

use probe_fleet_interface::types::{Capabilities, capability};
use probe_fleet_interface::{AdapterError, CountersAnswer, CountersCommand};
use probe_fleet_interface_conduit::{ConduitHub, MqttConduitRobot, pb};
use probe_fleet_server::runtime::{CountersReply, DEFAULT_POLL_DT_MS};
use probe_fleet_server::{FleetRuntime, RobotSession};
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::{Pose, RouteGraph, RouteNode};
use tokio::sync::oneshot;
use uuid::Uuid;

#[path = "../../robot/tests/support/broker.rs"]
mod broker;

fn runtime() -> FleetRuntime {
    let node = RouteNode {
        enabled: true,
        id: "A".to_owned(),
        label: None,
        position: Pose::new(0.0, 0.0, 0.0),
        constraints: vec![],
        service_point: false,
        wait_models: Vec::new(),
        arrival_radius: None,
    };
    let graph = RouteGraph::from_nodes_and_links(vec![node], &[]);
    FleetRuntime::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(graph.clone())),
        Box::new(BasicTrafficManager::new()),
    )
    .with_world(graph, Vec::new())
}

fn row(seq: u64) -> pb::CounterChainRow {
    pb::CounterChainRow {
        seq,
        kind: pb::CounterRowKind::Report.into(),
        body: format!("body {seq}").into_bytes(),
        hash: vec![u8::try_from(seq).unwrap(); 32],
    }
}

async fn attach(
    rt: &mut FleetRuntime,
    hub: &ConduitHub,
    port: u16,
    id: Uuid,
    build: impl FnOnce(MqttConduitRobot) -> MqttConduitRobot,
) {
    let robot = build(MqttConduitRobot::new(id).at_pose(0.0, 0.0, 0.0));
    robot.serve("127.0.0.1".to_owned(), port).await.unwrap();
    let mut caps = Capabilities::new();
    caps.add(capability::NAVIGATION);
    let adapter = hub.adapter(id, caps).unwrap();
    rt.register_robot(RobotSession::new(Box::new(adapter)));
}

/// Ticks until every robot in `ids` is heard and has announced its boot.
async fn until_announced(rt: &mut FleetRuntime, ids: &[Uuid]) {
    for _ in 0..100 {
        tokio::time::sleep(Duration::from_millis(DEFAULT_POLL_DT_MS + 15)).await;
        rt.tick().await;
        let snapshots = rt.robot_snapshots();
        let ready = ids.iter().all(|id| {
            snapshots
                .iter()
                .any(|s| s.robot_id == *id && s.reported && s.handover.announce.is_some())
        });
        if ready {
            return;
        }
    }
    panic!("the robots never announced themselves");
}

fn ask(rt: &FleetRuntime, robot: Uuid, seq: u64) -> oneshot::Receiver<CountersReply> {
    let (reply, answer) = oneshot::channel();
    rt.counters_command(robot, CountersCommand::ChainAfter { seq, limit: 0 }, reply);
    answer
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_robot_keeping_its_chain_answers_the_rows_after_a_number_through_the_fleet() {
    let (port, hub) = broker::broker_with(|broker| ConduitHub::attach(broker).unwrap());
    let mut rt = runtime();
    let (keeper, plain) = (Uuid::new_v4(), Uuid::new_v4());
    attach(&mut rt, &hub, port, keeper, |r| {
        r.with_counters_chain((1..=3).map(row).collect())
    })
    .await;
    attach(&mut rt, &hub, port, plain, |r| r).await;
    until_announced(&mut rt, &[keeper, plain]).await;

    let answer = ask(&rt, keeper, 1).await.expect("an answer");
    match answer {
        Ok(CountersAnswer::Done { rows, more }) => {
            assert_eq!(rows.iter().map(|r| r.seq).collect::<Vec<_>>(), [2, 3]);
            assert_eq!(rows[0].body, b"body 2");
            assert!(!more);
        }
        other => panic!("expected the rows, got {other:?}"),
    }

    // Not asked at all: answered before any robot could have answered.
    let at_once = Instant::now();
    let unsupported = ask(&rt, plain, 0).await.expect("an answer");
    assert!(
        matches!(unsupported, Ok(CountersAnswer::Unsupported(_))),
        "{unsupported:?}"
    );
    let unknown = ask(&rt, Uuid::new_v4(), 0).await.expect("an answer");
    assert!(
        matches!(unknown, Err(AdapterError::NotConnected(_))),
        "{unknown:?}"
    );
    assert!(at_once.elapsed() < Duration::from_secs(1));
}
