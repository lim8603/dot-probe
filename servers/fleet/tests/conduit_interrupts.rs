//! Fleet interrupts reach conduit robots (ADR-052, ADR-053).
//!
//! Conduit robots on the fleet's own MQTT broker, driven by the async runtime: a
//! cancelled mission's robot drops the task and is free for work again, one
//! robot's emergency stop stops no other, an emergency stop does not wait for a
//! robot slow to answer its dispatch, a release the robot does not hold is sent
//! again, and a fleet that restarts while its robot drives leaves its task
//! running.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use std::time::{Duration, Instant};

use probe_fleet_interface::state::RobotFaultState;
use probe_fleet_interface::types::{Capabilities, capability};
use probe_fleet_interface_conduit::{ConduitHub, MqttConduitRobot, pb};
use probe_fleet_server::estop_latch::{LatchCause, Person, StopScope};
use probe_fleet_server::estop_live::EstopPhase;
use probe_fleet_server::persist::FleetPersistSnapshot;
use probe_fleet_server::runtime::DEFAULT_POLL_DT_MS;
use probe_fleet_server::{FleetRuntime, RobotSession, TaskId};
use uuid::Uuid;

use common::conduit::{line_runtime, snapshot, start_broker, to_b};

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

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_cancelled_conduit_robots_task_is_dropped_and_another_robots_stop_stops_only_itself() {
    let (port, hub) = start_broker();
    let mut rt = line_runtime();
    let robot = Uuid::new_v4();
    attach(&mut rt, &hub, port, robot, |r| r).await;
    let (mission, task) = to_b();
    let mission_id = mission.id().as_uuid();
    rt.submit_mission(mission).unwrap();

    let started = drive_until(&mut rt, 50, |rt| {
        snapshot(rt, robot).current_task == Some(task)
    })
    .await;
    assert!(started, "the robot never took its task");
    assert!(
        !snapshot(&rt, robot).paused,
        "a robot that drives by releases is stopped at the end of its release, not paused"
    );

    // Cancelling the mission: the robot drops the task, and the fleet lets go of
    // it instead of keeping it bound forever.
    rt.cancel_mission(mission_id).await.unwrap();
    let freed = drive_until(&mut rt, 50, |rt| snapshot(rt, robot).is_available()).await;
    assert!(
        freed,
        "the cancelled conduit robot was never free for work again"
    );

    // A robot that reports an emergency stop stops itself only: the conduit
    // robots around it keep running.
    let stopped = Uuid::new_v4();
    attach(&mut rt, &hub, port, stopped, |r| {
        r.at_pose(20.0, 0.0, 0.0).with_alarms(vec![pb::Alarm {
            code: "INTERLOCK_ESTOP_INPUT".to_owned(),
            grade: "Emergency".to_owned(),
            message: "pressed on the vehicle".to_owned(),
            recovery: "Manual".to_owned(),
            blocks_work: None,
            category: pb::AlarmCategory::Unspecified.into(),
            params: std::collections::HashMap::new(),
        }])
    })
    .await;
    let seen = drive_until(&mut rt, 50, |rt| {
        snapshot(rt, stopped).fault == RobotFaultState::EmergencyStop
    })
    .await;
    assert!(seen, "the pressed robot never read as stopped");
    drive_until(&mut rt, 10, |_| false).await;
    assert_ne!(
        snapshot(&rt, robot).fault,
        RobotFaultState::EmergencyStop,
        "one robot's emergency stop stopped another"
    );
    assert!(!rt.estop_latch().is_engaged());

    rt.shutdown().await;
}

/// The fleet's emergency stop reaches a conduit robot whose dispatch answer is
/// still to come at once, not once the answer comes (ADR-015 §11).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_emergency_stop_does_not_wait_for_a_robot_slow_to_answer_its_dispatch() {
    let (port, hub) = start_broker();
    let mut rt = line_runtime();
    rt.begin_service("sol-1").expect("sol-1 starts");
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

    // The solution's immediate stop stops the fleet.
    let pressed = Instant::now();
    rt.stop_for_solution("sol-1", true, None).await;
    let reached = drive_until(&mut rt, 50, |_| *interrupts.borrow() > 0).await;
    assert!(reached, "the emergency stop never reached the slow robot");
    assert!(
        pressed.elapsed() < Duration::from_secs(2),
        "the emergency stop waited {:?}, behind the dispatch answer",
        pressed.elapsed()
    );

    rt.shutdown().await;
}

/// A release the robot does not hold is not taken for done: the fleet sends it
/// again while the robot's state frames say it holds less (ADR-103).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_release_the_robot_does_not_hold_is_sent_again() {
    let (port, hub) = start_broker();
    let mut rt = line_runtime();
    let robot = Uuid::new_v4();
    let mut counter = None;
    attach(&mut rt, &hub, port, robot, |r| {
        let r = r.refusing_interrupts("held by an operator");
        counter = Some(r.interrupt_counter());
        r
    })
    .await;
    let counter = counter.unwrap();
    rt.submit_mission(to_b().0).unwrap();

    let resent = drive_until(&mut rt, 100, |_| *counter.borrow() >= 3).await;
    assert!(
        resent,
        "a refused release went out {} time(s)",
        *counter.borrow()
    );

    rt.shutdown().await;
}

/// A conduit robot says back the release it holds, as a robot does, so the fleet
/// does not send it again for as long as the task runs; a fleet that restarts
/// meanwhile leaves the task running.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_conduit_robot_saying_its_release_back_is_not_sent_it_again_through_a_restart() {
    let (port, hub) = start_broker();
    let mut before = line_runtime();
    let robot = Uuid::new_v4();
    let mut counter = None;
    attach(&mut before, &hub, port, robot, |r| {
        counter = Some(r.interrupt_counter());
        r
    })
    .await;
    let counter = counter.unwrap();
    before.submit_mission(to_b().0).unwrap();
    let released = drive_until(&mut before, 50, |_| *counter.borrow() >= 1).await;
    assert!(released, "the robot was never let drive on");
    // Past the pace the fleet sends a release again at, were the robot to say it
    // holds less.
    drive_until(&mut before, 50, |_| false).await;
    assert_eq!(*counter.borrow(), 1, "the release was sent again");
    assert!(!snapshot(&before, robot).paused);
    assert_eq!(before.active_alarms().count(), 0);

    // The fleet goes down; the robot keeps its task.
    let restored = FleetPersistSnapshot {
        missions: before.missions().to_vec(),
        ..FleetPersistSnapshot::default()
    };
    before.shutdown().await;
    let mut after = line_runtime();
    after.restore(restored);
    let mut caps = Capabilities::new();
    caps.add(capability::NAVIGATION);
    let adapter = hub.adapter(robot, caps).unwrap();
    after.register_robot(RobotSession::new(Box::new(adapter)));

    drive_until(&mut after, 40, |_| false).await;
    let after_state = snapshot(&after, robot);
    assert!(
        after_state.current_task.is_some(),
        "the restored fleet dropped the task"
    );
    assert!(
        !after_state.paused,
        "the restored fleet held a robot it was let drive"
    );
    assert_eq!(after.active_alarms().count(), 0);
    assert_eq!(
        *counter.borrow(),
        1,
        "the restored fleet sent the release again"
    );

    // The restored fleet took the release back from what the robot says it holds:
    // a robot sent the same way afterwards is let into no zone the first holds.
    let third = Uuid::new_v4();
    let mut third_counter = None;
    attach(&mut after, &hub, port, third, |r| {
        third_counter = Some(r.interrupt_counter());
        r
    })
    .await;
    let third_counter = third_counter.unwrap();
    after.submit_mission(to_b().0).unwrap();
    let sent = drive_until(&mut after, 50, |rt| {
        snapshot(rt, third).current_task.is_some()
    })
    .await;
    assert!(sent, "the third robot was never sent");
    drive_until(&mut after, 30, |_| false).await;
    assert_eq!(
        *third_counter.borrow(),
        0,
        "the third robot was let drive on into a zone the restored robot holds"
    );

    after.shutdown().await;
}

/// A fleet that restarts with no route kept for a drive asks the conduit
/// robot, which says what route it holds, for that route and takes it back:
/// the robot is neither paused nor called off, and once the route is back
/// nothing more is asked or sent.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_restarted_fleet_with_no_route_kept_asks_the_conduit_robot_and_takes_its_route_back() {
    let (port, hub) = start_broker();
    let mut before = line_runtime();
    let robot = Uuid::new_v4();
    let mut counter = None;
    attach(&mut before, &hub, port, robot, |r| {
        counter = Some(r.interrupt_counter());
        r
    })
    .await;
    let counter = counter.unwrap();
    let (mission, task) = to_b();
    before.submit_mission(mission).unwrap();
    let started = drive_until(&mut before, 50, |rt| {
        snapshot(rt, robot).current_task == Some(task) && *counter.borrow() >= 1
    })
    .await;
    assert!(started, "the robot never took its task and its release");
    drive_until(&mut before, 20, |_| false).await;
    let route = before.route_of(robot).expect("a route").to_vec();
    let said = snapshot(&before, robot)
        .held_route
        .and_then(|said| said.route)
        .expect("the robot says what route it holds");
    assert_eq!(
        said.hash,
        probe_fleet_interface::route_hash(
            said.layout.as_ref(),
            said.starts_on_link,
            said.rejoin,
            &route
        ),
        "the name the robot gives is the name of the route the fleet sent"
    );
    assert_eq!(*counter.borrow(), 1, "a release naming the route is taken");

    // The fleet goes down; what it reads back kept no route for the drive.
    let mut missions = before.missions().to_vec();
    for mission in &mut missions {
        if let Some(kept) = mission.dag_mut().task_mut(TaskId::from_uuid(task)) {
            kept.record_route(Vec::new());
        }
    }
    before.shutdown().await;
    let mut after = line_runtime();
    after.restore(FleetPersistSnapshot {
        missions,
        ..FleetPersistSnapshot::default()
    });
    let mut caps = Capabilities::new();
    caps.add(capability::NAVIGATION);
    let adapter = hub.adapter(robot, caps).unwrap();
    after.register_robot(RobotSession::new(Box::new(adapter)));

    let taken = drive_until(&mut after, 50, |rt| rt.route_of(robot).is_some()).await;
    assert!(taken, "the route was never taken back");
    assert_eq!(after.route_of(robot), Some(route.as_slice()));
    assert!(*counter.borrow() >= 2, "the robot was not asked");
    drive_until(&mut after, 15, |_| false).await;
    let settled = *counter.borrow();
    drive_until(&mut after, 40, |_| false).await;
    assert_eq!(
        *counter.borrow(),
        settled,
        "the robot went on being asked, or sent a release it does not take"
    );
    let state = snapshot(&after, robot);
    assert_eq!(state.current_task, Some(task), "the task was called off");
    assert!(!state.paused, "the robot was held");
    assert_eq!(after.active_alarms().count(), 0);

    after.shutdown().await;
}

/// A stand-in robot standing on a link, off its nodes and facing along none of
/// the links, is sent a rejoin as a robot of the contract is; it refuses it, as
/// a robot out of reach does, and the fleet leaves it to a person under the
/// alarm rather than send the rejoin again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_conduit_robot_refusing_its_rejoin_is_left_under_the_alarm_and_not_sent_it_again() {
    let (port, hub) = start_broker();
    let mut rt = line_runtime();
    let robot = Uuid::new_v4();
    let mut dispatches = None;
    attach(&mut rt, &hub, port, robot, |r| {
        // 0.57 m from A, off the link A-M by more than the arrival radius, its
        // nose toward A at 45 degrees to the link: no link to set off on.
        let r = r.at_pose(0.4, 0.4, std::f64::consts::FRAC_PI_4);
        dispatches = Some(r.dispatch_receiver());
        r
    })
    .await;
    let mut dispatches = dispatches.unwrap();
    let mut sent = 0;
    let mut tick = async |rt: &mut FleetRuntime| {
        tokio::time::sleep(Duration::from_millis(DEFAULT_POLL_DT_MS + 15)).await;
        rt.tick().await;
        if dispatches.has_changed().unwrap_or(false) {
            let seen = dispatches.borrow_and_update().clone();
            sent += usize::from(seen.is_some_and(|d| d.rejoin));
        }
        sent
    };
    let standing = |rt: &FleetRuntime| {
        rt.active_alarms()
            .any(|a| matches!(a.code.as_str(), "robot_stranded_on_link" | "off_graph"))
    };

    // The rejoin falls due once the key has been on automatic for a while.
    let mut stranded = false;
    for _ in 0..400 {
        let sent = tick(&mut rt).await;
        stranded = sent > 0 && standing(&rt);
        if stranded {
            break;
        }
    }
    assert!(stranded, "the refused rejoin left no alarm standing");

    // Well past the pace a rejoin is sent again at.
    let mut sent = 0;
    for _ in 0..60 {
        sent = tick(&mut rt).await;
    }
    assert_eq!(sent, 1, "the refused rejoin was sent {sent} time(s)");
    assert!(standing(&rt), "the alarm was cleared again");

    rt.shutdown().await;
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

/// A robot that announces no contract, as any robot of the VDA5050 kind, is held
/// back by a Pause where traffic must: the one held is paused, its cancelled
/// task is dropped, and a robot at work is not stopped by another's emergency stop.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_held_conduit_robot_pauses_drops_its_cancelled_task_and_runs_on_past_another_robots_stop()
{
    let (port, hub) = start_broker();
    let mut rt = line_runtime();
    let (r1, r2) = (Uuid::new_v4(), Uuid::new_v4());
    attach(&mut rt, &hub, port, r1, MqttConduitRobot::unannounced).await;
    attach(&mut rt, &hub, port, r2, MqttConduitRobot::unannounced).await;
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

    // A robot that reports an emergency stop stops itself only: the conduit
    // robots around it keep running.
    let stopped = Uuid::new_v4();
    attach(&mut rt, &hub, port, stopped, |r| {
        r.at_pose(20.0, 0.0, 0.0).with_alarms(vec![pb::Alarm {
            code: "INTERLOCK_ESTOP_INPUT".to_owned(),
            grade: "Emergency".to_owned(),
            message: "pressed on the vehicle".to_owned(),
            recovery: "Manual".to_owned(),
            blocks_work: None,
            category: pb::AlarmCategory::Unspecified.into(),
            params: std::collections::HashMap::new(),
        }])
    })
    .await;
    let seen = drive_until(&mut rt, 50, |rt| {
        snapshot(rt, stopped).fault == RobotFaultState::EmergencyStop
    })
    .await;
    assert!(seen, "the pressed robot never read as stopped");
    drive_until(&mut rt, 10, |_| false).await;
    for robot in [held, through] {
        assert_ne!(
            snapshot(&rt, robot).fault,
            RobotFaultState::EmergencyStop,
            "one robot's emergency stop stopped another"
        );
    }
    assert!(!rt.estop_latch().is_engaged());

    rt.shutdown().await;
}

/// A fleet that restarts while robots announcing no contract drive takes their
/// traffic back: a robot sent the same way afterwards is not let into a zone a
/// restored robot is driving into, and the robot the old fleet held stays held.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn robots_driving_through_a_fleet_restart_are_not_let_into_one_zone() {
    let (port, hub) = start_broker();
    let mut before = line_runtime();
    let (r1, r2) = (Uuid::new_v4(), Uuid::new_v4());
    attach(&mut before, &hub, port, r1, MqttConduitRobot::unannounced).await;
    attach(&mut before, &hub, port, r2, MqttConduitRobot::unannounced).await;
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
    let mut after = line_runtime();
    after.restore(restored);
    let mut caps = Capabilities::new();
    caps.add(capability::NAVIGATION);
    for id in [r1, r2] {
        let adapter = hub.adapter(id, caps.clone()).unwrap();
        after.register_robot(RobotSession::new(Box::new(adapter)));
    }

    // A third robot sent the same way asks for ZM too.
    let r3 = Uuid::new_v4();
    attach(&mut after, &hub, port, r3, MqttConduitRobot::unannounced).await;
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

/// The fleet stops one of its robots, releases it and resumes, over the broker: the robot
/// lets go of the stop and stands held until the resume, takes no work meanwhile, and the
/// other robot is told nothing of it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_conduit_robot_is_stopped_released_and_resumed_from_the_fleet() {
    let (port, hub) = start_broker();
    let mut rt = line_runtime();
    let (robot, other) = (Uuid::new_v4(), Uuid::new_v4());
    let mut told_other = None;
    attach(&mut rt, &hub, port, robot, |r| r).await;
    attach(&mut rt, &hub, port, other, |r| {
        let r = r.at_pose(20.0, 0.0, 0.0);
        told_other = Some(r.interrupt_counter());
        r
    })
    .await;
    let both = |rt: &FleetRuntime| {
        let ready = |id| snapshot(rt, id).is_available();
        ready(robot) && ready(other)
    };
    assert!(drive_until(&mut rt, 50, both).await);
    let person = || Person {
        sub: "u-1".to_owned(),
        role: "Administrator".to_owned(),
    };
    let latch = rt.estop_latch();
    let scope = StopScope::Robot(robot);
    latch.stop(scope, LatchCause::RobotStoppedByPerson, person().into());
    let stopped = |rt: &FleetRuntime| snapshot(rt, robot).fault == RobotFaultState::EmergencyStop;
    assert!(drive_until(&mut rt, 50, stopped).await);
    assert!(snapshot(&rt, other).is_available());

    latch.release(None, person()).unwrap();
    let held = |rt: &FleetRuntime| {
        let robot = snapshot(rt, robot);
        robot.paused && robot.fault == RobotFaultState::None
    };
    assert!(drive_until(&mut rt, 50, held).await);
    // Past the pace a robot that holds a pause the fleet does not is resumed at.
    drive_until(&mut rt, 60, |_| false).await;
    assert!(held(&rt), "nothing lets it go before the resume");
    assert_eq!(*told_other.unwrap().borrow(), 0);

    latch.resume(person()).unwrap();
    let goes_on = |rt: &FleetRuntime| {
        let live = rt.estop_live().expect("the stops are read");
        !snapshot(rt, robot).paused && live.phase == EstopPhase::None
    };
    assert!(drive_until(&mut rt, 100, goes_on).await);

    rt.shutdown().await;
}
