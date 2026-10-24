//! Fleet interrupts reach conduit robots (ADR-052, ADR-053).
//!
//! Conduit robots on the fleet's own MQTT broker, driven by the async runtime: the
//! traffic gate's Pause reaches the robot it holds back, a cancelled mission's
//! robot drops the task and is free for work again, one robot's emergency stop
//! stops the others, a Pause the robot did not take is sent again, and a fleet
//! that restarts while its robots drive takes their traffic back.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::collections::HashMap;
use std::time::{Duration, Instant};

use probe_fleet_interface::state::RobotFaultState;
use probe_fleet_interface::types::{Capabilities, capability};
use probe_fleet_interface_conduit::{ConduitHub, MqttConduitRobot, pb};
use probe_fleet_server::persist::FleetPersistSnapshot;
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

/// Brings robot `id` up on the broker, built by `build` from a fresh robot at A,
/// and registers its channel with the runtime.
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

fn snapshot(rt: &FleetRuntime, id: Uuid) -> RobotSnapshot {
    rt.robot_snapshots()
        .into_iter()
        .find(|s| s.robot_id == id)
        .unwrap()
}

/// Ticks the runtime a poll period apart until `done` holds or the budget runs
/// out. Returns whether `done` was met.
async fn drive_until(
    rt: &mut FleetRuntime,
    ticks: usize,
    done: impl Fn(&FleetRuntime) -> bool,
) -> bool {
    for _ in 0..ticks {
        tokio::time::sleep(Duration::from_millis(DEFAULT_POLL_DT_MS + 15)).await;
        rt.tick().await;
        if done(rt) {
            return true;
        }
    }
    false
}

/// The robot the traffic gate holds back is the one paused; returns it and the
/// one let through.
fn held_and_through(rt: &FleetRuntime, a: Uuid, b: Uuid) -> (Uuid, Uuid) {
    if snapshot(rt, a).paused {
        (a, b)
    } else {
        (b, a)
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_held_conduit_robot_pauses_drops_its_cancelled_task_and_stops_with_the_fleet() {
    let (port, hub) = start_broker();
    let mut rt = runtime();
    let (r1, r2) = (Uuid::new_v4(), Uuid::new_v4());
    attach(&mut rt, &hub, port, r1, |r| r).await;
    attach(&mut rt, &hub, port, r2, |r| r).await;
    let (m1, t1) = to_b();
    let (m2, _) = to_b();
    let (m1_id, m2_id) = (m1.id().as_uuid(), m2.id().as_uuid());
    rt.submit_mission(m1).unwrap();
    rt.submit_mission(m2).unwrap();

    // Both start at A and ask for ZM: one goes through, the other is held, and it
    // is the robot that says it is paused.
    let held = drive_until(&mut rt, 50, |rt| {
        snapshot(rt, r1).paused || snapshot(rt, r2).paused
    })
    .await;
    assert!(held, "the Pause never reached a conduit robot");
    let (held, through) = held_and_through(&rt, r1, r2);
    assert!(!snapshot(&rt, through).paused);

    // Cancelling the held robot's mission: the robot drops the task, and the fleet
    // lets go of it instead of keeping it bound forever.
    let task = snapshot(&rt, held)
        .current_task
        .expect("the held robot is on a task");
    rt.cancel_mission(if task == t1 { m1_id } else { m2_id })
        .await
        .unwrap();
    let freed = drive_until(&mut rt, 50, |rt| snapshot(rt, held).is_available()).await;
    assert!(
        freed,
        "the cancelled conduit robot was never free for work again"
    );

    // A robot that reports an emergency stop stops the whole fleet, conduit
    // robots included: the one still driving drops its task.
    let stopped = Uuid::new_v4();
    attach(&mut rt, &hub, port, stopped, |r| {
        r.at_pose(20.0, 0.0, 0.0).with_alarms(vec![pb::Alarm {
            code: "INTERLOCK_ESTOP_INPUT".to_owned(),
            grade: "Emergency".to_owned(),
            message: "pressed on the vehicle".to_owned(),
            recovery: "Manual".to_owned(),
            blocks_work: None,
            category: pb::AlarmCategory::Unspecified.into(),
        }])
    })
    .await;
    let all = drive_until(&mut rt, 50, |rt| {
        [held, through]
            .iter()
            .all(|r| snapshot(rt, *r).fault == RobotFaultState::EmergencyStop)
    })
    .await;
    assert!(
        all,
        "the fleet's emergency stop did not reach the conduit robots"
    );
    let gone = drive_until(&mut rt, 50, |rt| {
        snapshot(rt, through).current_task.is_none()
    })
    .await;
    assert!(gone, "the stopped robot kept its task");

    rt.shutdown().await;
}

/// The fleet's emergency stop reaches a conduit robot whose dispatch answer is
/// still to come at once, not once the answer comes (ADR-015 §11).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_emergency_stop_does_not_wait_for_a_robot_slow_to_answer_its_dispatch() {
    let (port, hub) = start_broker();
    let mut rt = runtime();
    let slow = Uuid::new_v4();
    let (mut dispatches, mut interrupts) = (None, None);
    attach(&mut rt, &hub, port, slow, |r| {
        let r = r.answering_dispatches_after(Duration::from_secs(5));
        dispatches = Some(r.dispatch_receiver());
        interrupts = Some(r.interrupt_counter());
        r
    })
    .await;
    let (dispatches, interrupts) = (dispatches.unwrap(), interrupts.unwrap());
    rt.submit_mission(to_b().0).unwrap();
    let sent = drive_until(&mut rt, 50, |_| dispatches.borrow().is_some()).await;
    assert!(sent, "the dispatch never reached the robot");

    // Another robot pressing its emergency stop stops the fleet.
    let pressed = Instant::now();
    attach(&mut rt, &hub, port, Uuid::new_v4(), |r| {
        r.at_pose(20.0, 0.0, 0.0).with_alarms(vec![pb::Alarm {
            code: "INTERLOCK_ESTOP_INPUT".to_owned(),
            grade: "Emergency".to_owned(),
            message: "pressed on the vehicle".to_owned(),
            recovery: "Manual".to_owned(),
            blocks_work: None,
            category: pb::AlarmCategory::Unspecified.into(),
        }])
    })
    .await;
    let reached = drive_until(&mut rt, 50, |_| *interrupts.borrow() > 0).await;
    assert!(reached, "the emergency stop never reached the slow robot");
    assert!(
        pressed.elapsed() < Duration::from_secs(2),
        "the emergency stop waited {:?}, behind the dispatch answer",
        pressed.elapsed()
    );

    rt.shutdown().await;
}

/// A Pause the robot refuses is not taken for done: the fleet sends it again
/// until the robot takes it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_refused_pause_is_sent_again() {
    let (port, hub) = start_broker();
    let mut rt = runtime();
    let (r1, r2) = (Uuid::new_v4(), Uuid::new_v4());
    let mut counters = Vec::new();
    for id in [r1, r2] {
        attach(&mut rt, &hub, port, id, |r| {
            let r = r.refusing_interrupts("held by an operator");
            counters.push(r.interrupt_counter());
            r
        })
        .await;
    }
    rt.submit_mission(to_b().0).unwrap();
    rt.submit_mission(to_b().0).unwrap();

    let total =
        |c: &[tokio::sync::watch::Receiver<u32>]| c.iter().map(|r| *r.borrow()).sum::<u32>();
    let resent = drive_until(&mut rt, 50, |_| total(&counters) >= 3).await;
    assert!(
        resent,
        "a refused Pause went out {} time(s)",
        total(&counters)
    );

    rt.shutdown().await;
}

/// A fleet that restarts while its robots drive takes their traffic back: a
/// robot sent the same way afterwards is not let into a zone a restored robot
/// is driving into, and the robot the old fleet held stays held.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn robots_driving_through_a_fleet_restart_are_not_let_into_one_zone() {
    let (port, hub) = start_broker();
    let mut before = runtime();
    let (r1, r2) = (Uuid::new_v4(), Uuid::new_v4());
    attach(&mut before, &hub, port, r1, |r| r).await;
    attach(&mut before, &hub, port, r2, |r| r).await;
    before.submit_mission(to_b().0).unwrap();
    before.submit_mission(to_b().0).unwrap();
    let contested = drive_until(&mut before, 50, |rt| {
        snapshot(rt, r1).paused || snapshot(rt, r2).paused
    })
    .await;
    assert!(contested, "the two robots never contested ZM");

    // The fleet goes down; the robots keep their tasks and their Pause. The new
    // one gets back the work in progress, not the traffic state.
    let restored = FleetPersistSnapshot {
        missions: before.missions().to_vec(),
        ..FleetPersistSnapshot::default()
    };
    before.shutdown().await;
    let mut after = runtime();
    after.restore(restored);
    let mut caps = Capabilities::new();
    caps.add(capability::NAVIGATION);
    for id in [r1, r2] {
        let adapter = hub.adapter(id, caps.clone()).unwrap();
        after.register_robot(RobotSession::new(Box::new(adapter)));
    }

    // A third robot sent the same way asks for ZM too.
    let r3 = Uuid::new_v4();
    attach(&mut after, &hub, port, r3, |r| r).await;
    after.submit_mission(to_b().0).unwrap();
    let sent = drive_until(&mut after, 50, |rt| snapshot(rt, r3).current_task.is_some()).await;
    assert!(sent, "the third robot was never sent");
    drive_until(&mut after, 10, |_| false).await;

    let driving: Vec<Uuid> = [r1, r2, r3]
        .into_iter()
        .filter(|r| {
            let s = snapshot(&after, *r);
            s.current_task.is_some() && !s.paused
        })
        .collect();
    assert_eq!(
        driving.len(),
        1,
        "robots let into ZM after the restart: {driving:?}"
    );

    after.shutdown().await;
}
