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

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use probe_fleet_interface::types::{Capabilities, capability};
use probe_fleet_interface_conduit::{ConduitHub, MqttConduitRobot};
use probe_fleet_server::{FleetRuntime, RobotSession};
use uuid::Uuid;

use common::conduit::{branch_runtime, drive_until, snapshot, start_broker, to_b};

/// Brings robot `id` up at `(x, y)` on the broker and registers its channel;
/// returns the switch that puts it in a radio shadow.
async fn attach(
    rt: &mut FleetRuntime,
    hub: &ConduitHub,
    port: u16,
    id: Uuid,
    (x, y): (f64, f64),
) -> Arc<AtomicBool> {
    let robot = MqttConduitRobot::new(id).at_pose(x, y, 0.0);
    let shadow = robot.radio_shadow();
    robot.serve("127.0.0.1".to_owned(), port).await.unwrap();
    let mut caps = Capabilities::new();
    caps.add(capability::NAVIGATION);
    let adapter = hub.adapter(id, caps).unwrap();
    rt.register_robot(RobotSession::new(Box::new(adapter)));
    shadow
}

fn comms_alarm(rt: &FleetRuntime, id: Uuid) -> bool {
    rt.active_alarms()
        .any(|a| a.code.as_str() == "robot_comms_lost" && a.source == id.to_string())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_robot_in_a_radio_shadow_goes_offline_keeps_its_task_and_comes_back() {
    let (port, hub) = start_broker();
    let mut rt = branch_runtime();
    rt.comms().apply_secs(3).unwrap();

    let carrier = Uuid::new_v4();
    let shadow = attach(&mut rt, &hub, port, carrier, (0.0, 0.0)).await;
    let (mission, task) = to_b();
    rt.submit_mission(mission).unwrap();
    let taken = drive_until(&mut rt, Duration::from_secs(5), |rt| {
        snapshot(rt, carrier).current_task == Some(task)
    })
    .await;
    assert!(taken, "the carrier never took the task");
    // The spare stands by on the branch: on the line it would stand in the
    // carrier's way, and the carrier's drive would go to it.
    let spare = Uuid::new_v4();
    attach(&mut rt, &hub, port, spare, (10.0, 10.0)).await;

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
