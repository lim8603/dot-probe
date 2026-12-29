//! The link against the fleet's own conduit adapter through a broker in the test
//! process, on a robot process with stub strategies; and what makes a state frame
//! worth sending before the next heartbeat.

use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use chrono::FixedOffset;
use probe_fleet_interface::handover::{BundleNotice, LayoutRef, LayoutSlot};
use probe_fleet_interface::types::{
    AboardPayload, AdapterAck, Capabilities, Interrupt, LoadAboard, TaskSpec, capability,
};
use probe_fleet_interface::{
    CANCELLED, FleetInterfacePort, InitRobot, RobotStateUpdated, RobotTaskEvent,
};
use probe_fleet_interface_conduit::{MqttConduitAdapter, pb};
use probe_localization::StubLocalization;
use probe_navigation::StubNavigation;
use probe_perception::StubPerception;
use probe_robot::AlarmTable;
use probe_robot::StartWarningConfig;
use probe_robot::runtime::RobotRuntimeConfig;
use probe_runtime::control_thread::ControlCommand;
use probe_runtime::{RobotProcess, RobotProcessConfig};
use probe_world::{
    BUNDLE_KIND_LAYOUT, LAYOUT_FORMAT, LAYOUT_FRAME, LayoutBundle, LayoutLink, LayoutNode,
};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use uuid::Uuid;

use super::{
    Brokers, Ending, FrameAlarms, RobotFeed, Seat, Topics, changed, count_transfer, ending_level,
    init_topic, interrupt_topic, spawn,
};
use crate::boot::Boot;
use crate::counters::{CounterBook, items};
use crate::dock_marker::DockMarker;
use crate::fleet_link::{Identity, Link};

#[test]
fn a_frame_is_new_when_what_the_robot_does_changes_not_where_it_stands() {
    let base = pb::RobotState {
        x: 1.0,
        battery: Some(0.5),
        wall_clock_ms: Some(1),
        mode: i32::from(pb::OperatingMode::Automatic),
        ..pb::RobotState::default()
    };
    let moved = pb::RobotState {
        x: 2.0,
        theta: 1.0,
        battery: Some(0.49),
        wall_clock_ms: Some(2),
        ..base.clone()
    };
    assert!(!changed(&base, &moved), "the heartbeat carries those");
    // Where it stands on its link and how high are continuous as the pose is.
    let along = pb::RobotState {
        route_offset_mm: Some(1_250),
        z: Some(3.5),
        ..base.clone()
    };
    assert!(!changed(&base, &along), "the pose's own rhythm");
    // The release it holds is what it does, so a new one goes out at once.
    let released = pb::RobotState {
        release: Some(pb::ReleaseHeld {
            revision: 1,
            until: 2,
            beyond_mm: 0,
        }),
        ..base.clone()
    };
    assert!(changed(&base, &released));
    let limited = |value: f64, kind: pb::LimitSourceKind| pb::RobotState {
        drive_limits: Some(pb::DriveLimitsReport {
            speed_mps: Some(pb::AxisLimit {
                value,
                source: Some(pb::LimitSource {
                    kind: kind.into(),
                    ..pb::LimitSource::default()
                }),
            }),
            ..pb::DriveLimitsReport::default()
        }),
        ..base.clone()
    };
    let held = limited(0.4, pb::LimitSourceKind::SlowingHeld);
    assert!(
        !changed(&held, &limited(0.35, pb::LimitSourceKind::SlowingHeld)),
        "a number that moves with its source the same"
    );
    assert!(changed(&held, &limited(0.4, pb::LimitSourceKind::Hardware)));
    assert!(changed(&base, &held));
    for now in [
        pb::RobotState {
            mode: i32::from(pb::OperatingMode::Manual),
            ..base.clone()
        },
        pb::RobotState {
            localized: Some(false),
            ..base.clone()
        },
        pb::RobotState {
            handover_boot_id: "b".into(),
            ..base.clone()
        },
        pb::RobotState {
            alarms: vec![pb::Alarm::default()],
            ..base.clone()
        },
    ] {
        assert!(changed(&base, &now), "{now:?}");
    }
}

#[path = "../../../tests/support/broker.rs"]
mod test_broker;

#[path = "../../../tests/support/relay.rs"]
mod relay;

/// The order and the times the seat keeps on the wire.
mod wire;

use test_broker::broker;

fn await_state(
    states: &mpsc::Receiver<RobotStateUpdated>,
    what: &str,
    wanted: impl Fn(&RobotStateUpdated) -> bool,
) -> RobotStateUpdated {
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut frames = 0;
    let mut last = None;
    loop {
        assert!(
            Instant::now() <= deadline,
            "no state {what} arrived; {frames} frames, the last {last:?}"
        );
        if let Ok(state) = states.recv_timeout(Duration::from_millis(200)) {
            if wanted(&state) {
                return state;
            }
            frames += 1;
            last = Some((
                state.x,
                state.run_state,
                state.executing_task,
                state.completed_tasks.clone(),
            ));
        }
    }
}

/// A layout whose node `B` stands at `bx` along x from `A` at the origin.
fn layout(bx: f64) -> (BundleNotice, Vec<u8>) {
    layout_at(bx, 0.0)
}

/// A layout whose node `B` stands at `(bx, by)` from `A` at the origin.
fn layout_at(bx: f64, by: f64) -> (BundleNotice, Vec<u8>) {
    let node = |id: &str, x: f64, y: f64| LayoutNode {
        id: id.into(),
        x,
        y,
        theta: 0.0,
        z: None,
        constraints: Vec::new(),
        service_point: false,
        enabled: true,
        arrival_radius: None,
    };
    let bundle = LayoutBundle {
        format: LAYOUT_FORMAT.into(),
        map: "f1".into(),
        frame: LAYOUT_FRAME.into(),
        nodes: vec![node("A", 0.0, 0.0), node("B", bx, by)],
        links: ["A", "B"]
            .iter()
            .zip(["B", "A"])
            .map(|(from, to)| LayoutLink {
                trajectory: None,
                id: format!("{from}-{to}"),
                from: (*from).into(),
                to: to.into(),
                speed_limit: None,
                cost: None,
                drive: None,
                enabled: true,
            })
            .collect(),
        node_arrival_radius: probe_world::DEFAULT_NODE_ARRIVAL_RADIUS_M,
    };
    let bytes = bundle.to_bytes();
    let id = bundle.identity();
    (
        BundleNotice {
            kind: BUNDLE_KIND_LAYOUT.into(),
            map: id.map,
            hash: id.hash,
            size: bytes.len() as u64,
            url: String::new(),
        },
        bytes,
    )
}

/// The robot process on stub strategies, initialized, and its link connected to
/// the broker on `port`: handed over for this boot and running on `on` when
/// given, else waiting for the fleet's handover.
fn robot_on(
    runtime: &tokio::runtime::Runtime,
    robot_id: Uuid,
    on: Option<&(BundleNotice, Vec<u8>)>,
    port: u16,
) -> RobotProcess {
    keeping_robot_on(runtime, robot_id, on, port, Keeps::default())
}

/// What a robot keeps in its data directory, which the link writes to.
#[derive(Default)]
struct Keeps {
    counters: Option<Arc<CounterBook>>,
    dock_marker: Option<DockMarker>,
}

/// As [`robot_on`], keeping what `keeps` holds.
fn keeping_robot_on(
    runtime: &tokio::runtime::Runtime,
    robot_id: Uuid,
    on: Option<&(BundleNotice, Vec<u8>)>,
    port: u16,
    keeps: Keeps,
) -> RobotProcess {
    let process = robot_starting(runtime, robot_id, on, port, keeps);
    runtime
        .block_on(process.send_command(ControlCommand::Initialize))
        .unwrap();
    process
}

/// Waits until the robot's runtime has started up. The wire says no more than
/// that the robot is localized, which it reports before the runtime is idle, so a
/// test that dispatches at once reads the runtime itself.
fn started(runtime: &tokio::runtime::Runtime, process: &RobotProcess) {
    let mut duty = process.async_handle.duty_rx.clone();
    runtime
        .block_on(async {
            tokio::time::timeout(
                Duration::from_secs(30),
                duty.wait_for(|d| d.run == probe_robot::RobotRunState::Idle),
            )
            .await
        })
        .expect("the runtime started up")
        .unwrap_or_else(|_| panic!("the robot stopped: {:?}", process.liveness().why_stopped()));
}

/// As [`robot_on`], with the runtime not yet told to initialize: still starting
/// up.
fn robot_starting(
    runtime: &tokio::runtime::Runtime,
    robot_id: Uuid,
    on: Option<&(BundleNotice, Vec<u8>)>,
    port: u16,
    keeps: Keeps,
) -> RobotProcess {
    tuned_robot_starting(runtime, robot_id, on, port, keeps, |_| {})
}

/// As [`robot_starting`], with its process configured by `tune` first.
fn tuned_robot_starting(
    runtime: &tokio::runtime::Runtime,
    robot_id: Uuid,
    on: Option<&(BundleNotice, Vec<u8>)>,
    port: u16,
    keeps: Keeps,
    tune: impl FnOnce(&mut RobotProcessConfig),
) -> RobotProcess {
    let _inside = runtime.enter();
    let (process, link) = process_and_link(robot_id, on, tune);
    spawn(
        link,
        feed_of(&process, keeps),
        Brokers {
            addrs: vec![("127.0.0.1".to_owned(), port)],
            tls: None,
        },
    )
    .unwrap();
    process
}

/// The robot process on stub strategies, configured by `tune` and not yet told to
/// initialize, and its link: handed over for this boot and running on `on` when
/// given, else waiting for the fleet's handover. Inside a runtime.
fn process_and_link(
    robot_id: Uuid,
    on: Option<&(BundleNotice, Vec<u8>)>,
    tune: impl FnOnce(&mut RobotProcessConfig),
) -> (RobotProcess, Link) {
    let mut caps = Capabilities::new();
    caps.add(capability::NAVIGATION);
    let config = RobotRuntimeConfig::new(robot_id, caps).with_start_warning(StartWarningConfig {
        warning_ms: 0,
        ..StartWarningConfig::default()
    });
    let mut process_config = RobotProcessConfig::new(config);
    tune(&mut process_config);
    // The link judges work by the legs the runtime drives, as a robot assembled
    // from its model does.
    let docking = crate::port_work::DockingModel {
        tuning: process_config.robot.leg_tuning,
        ..crate::port_work::DockingModel::default()
    };
    let process = RobotProcess::spawn(
        process_config,
        Box::new(StubLocalization::new(probe_robot::types::Pose::ORIGIN)),
        Box::new(StubNavigation::new()),
        Box::new(StubPerception::new()),
    );

    let boot = Boot {
        id: Uuid::new_v4(),
        utc_offset: FixedOffset::east_opt(0).unwrap(),
    };
    let mut link = Link::new(
        Identity {
            robot_id,
            model: "virtual-amr".into(),
            capabilities: vec!["navigation".into()],
            charges: false,
            senses_load: true,
            slots: Vec::new(),
            docking,
            corner_radius: None,
            hardware: probe_fleet_interface::AnnouncedLimits::default(),
        },
        boot,
        AlarmTable::catalog(),
    );
    if let Some(on) = on {
        let notice = pb::BundleNotice {
            kind: on.0.kind.clone(),
            map: on.0.map.clone(),
            hash: on.0.hash.clone(),
            size: on.0.size,
            url: String::new(),
        };
        link.take_init(&pb::InitRobot {
            robot_id: robot_id.to_string(),
            boot_id: boot.id.to_string(),
            fleet_epoch: "e1".into(),
            layout_current: Some(notice),
            ..pb::InitRobot::default()
        });
        assert!(link.receive_layout(&on.0, &on.1).unwrap());
    }
    (process, link)
}

/// What the link reads of `process` and keeps through it, keeping what `keeps`
/// holds.
fn feed_of(process: &RobotProcess, keeps: Keeps) -> RobotFeed {
    let handle = &process.async_handle;
    RobotFeed {
        motion: handle.motion_rx.clone(),
        duty: handle.duty_rx.clone(),
        alarms: handle.alarms_rx.clone(),
        self_check: handle.self_check_rx.clone(),
        events: handle.subscribe_events(),
        control: handle.sender(),
        judge: None,
        deck: crate::deck::Deck::default(),
        port: None,
        dock_marker: keeps.dock_marker,
        kept: None,
        kept_settings: None,
        counters: keeps.counters,
        drive: Mutex::new(process.drive.clone()),
        drive_report: handle.drive_report_rx.clone(),
        field_sets: None,
        alarm_params: crate::alarm_params::AlarmParams::default(),
        work: tokio::sync::watch::Sender::new(None),
        link: None,
        ending_for_system_reset: Arc::default(),
    }
}

#[test]
fn a_task_drives_its_route_on_the_layout_and_a_cancel_stops_it_on_the_way() {
    let port = broker();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let robot_id = Uuid::new_v4();
    let on = layout(2.0);
    let process = robot_on(&runtime, robot_id, Some(&on), port);
    let mut fleet =
        MqttConduitAdapter::connect("127.0.0.1".to_owned(), port, robot_id, Capabilities::new())
            .unwrap();
    let states = fleet.subscribe_state();
    let events = fleet.subscribe_events();
    // Subscribed by the time it announces: a dispatch is not kept for later.
    fleet
        .subscribe_announce()
        .unwrap()
        .recv_timeout(Duration::from_secs(10))
        .expect("the robot's announcement");
    let planned = LayoutRef {
        map: on.0.map.clone(),
        hash: on.0.hash.clone(),
    };
    started(&runtime, &process);

    let near = TaskSpec::new(Uuid::new_v4(), "navigate")
        .with_route(vec!["A".into(), "B".into()], planned.clone());
    assert_eq!(fleet.dispatch(&near).unwrap(), AdapterAck::Accepted);
    let done = await_state(&states, "with the task done", |s| {
        s.completed_tasks.contains(&near.task_id)
    });
    assert!((done.x - 2.0).abs() < 0.2, "at node B: {}", done.x);

    let away = TaskSpec::new(Uuid::new_v4(), "navigate")
        .with_mission(Uuid::new_v4())
        .with_route(vec!["A".into()], planned);
    assert_eq!(fleet.dispatch(&away).unwrap(), AdapterAck::Accepted);
    await_state(&states, "on the way back", |s| {
        s.executing_task == Some(away.task_id)
    });
    assert_eq!(
        fleet
            .interrupt(&Interrupt::CancelTask {
                task_id: away.task_id
            })
            .unwrap(),
        AdapterAck::Accepted
    );
    // The robot finishes the turn it has begun before it obeys the cancel, so the ending
    // gets the same room a state wait gets: a loaded host is slow, not wrong.
    match events.recv_timeout(Duration::from_secs(30)) {
        Ok(RobotTaskEvent::TaskFailed { task_id, error, .. }) => {
            assert_eq!((task_id, error.as_str()), (away.task_id, CANCELLED));
        }
        other => panic!("expected the cancelled task's ending, got {other:?}"),
    }
    let stopped = await_state(&states, "idle again", |s| s.executing_task.is_none());
    assert!(
        stopped.x > 0.1,
        "stopped on the way, not driven home: {}",
        stopped.x
    );
    // Long enough for a path started after the cancel to be under way.
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(
        process.async_handle.duty_rx.borrow().task,
        None,
        "the runtime dropped the path"
    );
    runtime.block_on(process.shutdown()).unwrap();
}

/// A rejoin the fleet sends is judged from where the robot stands and driven onto
/// its node's precise position, turned by the arc and nowhere standing; the start
/// warning goes ahead of it, however briefly the robot stood. See ADR-107.
#[test]
fn a_rejoin_drives_onto_its_node_after_the_start_warning_however_briefly_the_robot_stood() {
    const WARNING_MS: u64 = 1_500;
    let port = broker();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let robot_id = Uuid::new_v4();
    // B lies 0.84 m from A, about 17 degrees left of the robot's heading there.
    let on = layout_at(0.8, 0.25);
    let process = tuned_robot_starting(
        &runtime,
        robot_id,
        Some(&on),
        port,
        Keeps::default(),
        |config| {
            config.robot.leg_tuning.curve_lateral_accel = Some(0.5);
            config.robot.leg_tuning.creep_mps = 0.3;
            config.robot.start_warning.warning_ms = WARNING_MS;
        },
    );
    runtime
        .block_on(process.send_command(ControlCommand::Initialize))
        .unwrap();
    let mut fleet =
        MqttConduitAdapter::connect("127.0.0.1".to_owned(), port, robot_id, Capabilities::new())
            .unwrap();
    let states = fleet.subscribe_state();
    fleet
        .subscribe_announce()
        .unwrap()
        .recv_timeout(Duration::from_secs(10))
        .expect("the robot's announcement");
    let planned = LayoutRef {
        map: on.0.map.clone(),
        hash: on.0.hash.clone(),
    };
    started(&runtime, &process);
    let rejoin = |node: &str| {
        let mut spec = TaskSpec::new(Uuid::new_v4(), "navigate")
            .with_mission(Uuid::new_v4())
            .with_route(vec![node.into()], planned.clone());
        spec.rejoin = true;
        spec
    };
    let pose = || process.async_handle.motion_rx.borrow().pose;
    // A rejoin ends within the node stop of the centre, or what one 20 ms control
    // tick at the 0.3 m/s approach speed carried it past.
    let centre = 0.3f64.mul_add(0.02, probe_robot::LegTuning::default().node_stop_m);
    // How long the robot stands after `spec` is taken before it moves, ms.
    let held_before_moving = |fleet: &mut MqttConduitAdapter, spec: &TaskSpec| {
        let from = pose();
        assert_eq!(fleet.dispatch(spec).unwrap(), AdapterAck::Accepted);
        let taken = Instant::now();
        while (pose().x - from.x).hypot(pose().y - from.y) < 0.01 {
            assert!(taken.elapsed() < Duration::from_secs(10), "never moved");
            std::thread::sleep(Duration::from_millis(10));
        }
        taken.elapsed()
    };

    let onto_b = rejoin("B");
    held_before_moving(&mut fleet, &onto_b);
    let done = await_state(&states, "with the rejoin onto B done", |s| {
        s.completed_tasks.contains(&onto_b.task_id)
    });
    let at = pose();
    assert!((at.x - 0.8).hypot(at.y - 0.25) <= centre, "on B: {at:?}");
    let turned = 2.0 * 0.25f64.atan2(0.8);
    assert!(
        probe_robot::kinematics::delta_theta(at.theta, turned).abs() < 3f64.to_radians(),
        "turned by the arc, {turned} rad: {at:?}"
    );
    assert!((done.x - at.x).abs() < 0.05, "reported where it stands");

    // A lies behind the robot now, about 17 degrees off its tail: it backs onto
    // A, warned though it stood for less than a standstill that calls for one.
    let onto_a = rejoin("A");
    let held = held_before_moving(&mut fleet, &onto_a);
    assert!(
        held >= Duration::from_millis(WARNING_MS),
        "warned first: held {held:?}"
    );
    await_state(&states, "with the rejoin onto A done", |s| {
        s.completed_tasks.contains(&onto_a.task_id)
    });
    let at = pose();
    assert!(at.x.hypot(at.y) <= centre, "on A: {at:?}");
    runtime.block_on(process.shutdown()).unwrap();
}

/// A path the fleet sent, driven to its end, takes the robot off any dock, so it
/// removes the dock marker; one the robot leaves on the way does not. A robot that
/// started on a dock, or stayed docked after a handshake failed, drives away so.
#[test]
fn a_path_driven_to_its_end_removes_the_dock_marker_and_one_left_does_not() {
    let port = broker();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let robot_id = Uuid::new_v4();
    let on = layout(2.0);
    let dir = std::env::temp_dir().join(format!("probe-link-dock-{robot_id}"));
    std::fs::create_dir_all(&dir).unwrap();
    let marker = DockMarker::in_dir(&dir);
    runtime.block_on(marker.set("A")).unwrap();
    let process = keeping_robot_on(
        &runtime,
        robot_id,
        Some(&on),
        port,
        Keeps {
            dock_marker: Some(marker.clone()),
            ..Keeps::default()
        },
    );
    let mut fleet =
        MqttConduitAdapter::connect("127.0.0.1".to_owned(), port, robot_id, Capabilities::new())
            .unwrap();
    let states = fleet.subscribe_state();
    let events = fleet.subscribe_events();
    fleet
        .subscribe_announce()
        .unwrap()
        .recv_timeout(Duration::from_secs(10))
        .expect("the robot's announcement");
    let planned = LayoutRef {
        map: on.0.map.clone(),
        hash: on.0.hash.clone(),
    };
    started(&runtime, &process);

    let away = TaskSpec::new(Uuid::new_v4(), "navigate")
        .with_mission(Uuid::new_v4())
        .with_route(vec!["A".into(), "B".into()], planned.clone());
    assert_eq!(fleet.dispatch(&away).unwrap(), AdapterAck::Accepted);
    await_state(&states, "on the way", |s| {
        s.executing_task == Some(away.task_id) && s.x > 0.1
    });
    assert_eq!(
        fleet
            .interrupt(&Interrupt::CancelTask {
                task_id: away.task_id
            })
            .unwrap(),
        AdapterAck::Accepted
    );
    match events.recv_timeout(Duration::from_secs(10)) {
        Ok(RobotTaskEvent::TaskFailed { task_id, .. }) => assert_eq!(task_id, away.task_id),
        other => panic!("expected the cancelled task's ending, got {other:?}"),
    }
    await_state(&states, "idle again", |s| s.executing_task.is_none());
    // Long enough for the watcher of the path left to have seen it end.
    std::thread::sleep(Duration::from_millis(500));
    assert!(marker.stands(), "a path left on the way removes nothing");

    let near = TaskSpec::new(Uuid::new_v4(), "navigate")
        .with_route(vec!["A".into(), "B".into()], planned.clone());
    // The robot may still be coming to a stop from the cancel.
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match fleet.dispatch(&near).unwrap() {
            AdapterAck::Accepted => break,
            AdapterAck::Rejected { reason } if reason == "busy" => {
                assert!(Instant::now() <= deadline, "the robot stayed busy");
                std::thread::sleep(Duration::from_millis(100));
            }
            other => panic!("the robot refused the work: {other:?}"),
        }
    }
    await_state(&states, "with the task done", |s| {
        s.completed_tasks.contains(&near.task_id)
    });
    assert!(!marker.stands(), "driven to its end, the marker is gone");

    // A marker naming another dock stays: the drive left `B`, not `A`.
    runtime.block_on(marker.set("A")).unwrap();
    let back =
        TaskSpec::new(Uuid::new_v4(), "navigate").with_route(vec!["B".into(), "A".into()], planned);
    assert_eq!(fleet.dispatch(&back).unwrap(), AdapterAck::Accepted);
    await_state(&states, "with the drive back done", |s| {
        s.completed_tasks.contains(&back.task_id)
    });
    std::thread::sleep(Duration::from_millis(500));
    assert!(marker.stands(), "it left another node than the one marked");
    runtime.block_on(process.shutdown()).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

/// A robot whose runtime is still starting up refuses a dispatch, naming why,
/// rather than taking it and failing it at once; once started it takes the same
/// work.
#[test]
fn a_robot_still_starting_up_refuses_work_until_it_has_started() {
    let port = broker();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let robot_id = Uuid::new_v4();
    let on = layout(2.0);
    let process = robot_starting(&runtime, robot_id, Some(&on), port, Keeps::default());
    let mut fleet =
        MqttConduitAdapter::connect("127.0.0.1".to_owned(), port, robot_id, Capabilities::new())
            .unwrap();
    let states = fleet.subscribe_state();
    fleet
        .subscribe_announce()
        .unwrap()
        .recv_timeout(Duration::from_secs(10))
        .expect("the robot's announcement");
    let near = TaskSpec::new(Uuid::new_v4(), "navigate").with_route(
        vec!["A".into(), "B".into()],
        LayoutRef {
            map: on.0.map.clone(),
            hash: on.0.hash.clone(),
        },
    );
    assert_eq!(
        fleet.dispatch(&near).unwrap(),
        AdapterAck::Rejected {
            reason: probe_fleet_interface::INITIALIZING.to_owned()
        }
    );

    runtime
        .block_on(process.send_command(ControlCommand::Initialize))
        .unwrap();
    started(&runtime, &process);
    assert_eq!(fleet.dispatch(&near).unwrap(), AdapterAck::Accepted);
    await_state(&states, "with the task done", |s| {
        s.completed_tasks.contains(&near.task_id)
    });
    runtime.block_on(process.shutdown()).unwrap();
}

/// Answers the robot's fetches over plaintext HTTP, as a fleet's listener does
/// in a test build: first that it does not hold the bundle, then the bundle.
async fn serve_bundle(files: tokio::net::TcpListener, bytes: Vec<u8>) {
    for answer in 0.. {
        let Ok((mut stream, _)) = files.accept().await else {
            return;
        };
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            if stream.read(&mut byte).await.unwrap_or(0) == 0 {
                break;
            }
            head.push(byte[0]);
        }
        let (status, body) = if answer == 0 {
            ("404 Not Found", &[][..])
        } else {
            ("200 OK", bytes.as_slice())
        };
        let mut reply = format!(
            "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
            body.len()
        )
        .into_bytes();
        reply.extend_from_slice(body);
        let _ = stream.write_all(&reply).await;
        let _ = stream.shutdown().await;
    }
}

#[test]
fn a_layout_the_handover_names_is_fetched_from_the_fleet_and_driven_on() {
    let port = broker();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let robot_id = Uuid::new_v4();
    let on = layout(2.0);
    let files = runtime
        .block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
        .unwrap();
    let url = format!(
        "http://{}/files/v1/layout/{}",
        files.local_addr().unwrap(),
        on.0.hash
    );
    runtime.spawn(serve_bundle(files, on.1.clone()));
    let counters = Arc::new(CounterBook::default());
    let process = keeping_robot_on(
        &runtime,
        robot_id,
        None,
        port,
        Keeps {
            counters: Some(Arc::clone(&counters)),
            ..Keeps::default()
        },
    );
    let mut fleet =
        MqttConduitAdapter::connect("127.0.0.1".to_owned(), port, robot_id, Capabilities::new())
            .unwrap();
    let states = fleet.subscribe_state();
    let announced = fleet
        .subscribe_announce()
        .unwrap()
        .recv_timeout(Duration::from_secs(10))
        .expect("the robot's announcement");

    fleet
        .init(&InitRobot {
            robot_id,
            boot_id: announced.boot_id,
            fleet_epoch: "e1".into(),
            reclaim: Vec::new(),
            layout_current: Some(BundleNotice {
                url,
                ..on.0.clone()
            }),
            layout_next: None,
            emergency_stop: false,
            paused: false,
            fleet_clock_ms: 0,
            not_ready: Vec::new(),
            layout_generation: 0,
            robot_settings: None,
            robot_settings_generation: 0,
            robot_settings_hash: String::new(),
        })
        .unwrap();
    let planned = LayoutRef {
        map: on.0.map.clone(),
        hash: on.0.hash.clone(),
    };
    await_state(&states, "on the layout fetched", |s| {
        s.handover.layout_active
            == Some(LayoutSlot {
                layout: Some(planned.clone()),
            })
    });

    let near =
        TaskSpec::new(Uuid::new_v4(), "navigate").with_route(vec!["A".into(), "B".into()], planned);
    assert_eq!(fleet.dispatch(&near).unwrap(), AdapterAck::Accepted);
    let done = await_state(&states, "with the task done", |s| {
        s.completed_tasks.contains(&near.task_id)
    });
    assert!((done.x - 2.0).abs() < 0.2, "at node B: {}", done.x);
    assert!((counters.value(items::TASKS_DONE) - 1.0).abs() < f64::EPSILON);
    assert!(
        counters.value(items::TRANSFERS).abs() < f64::EPSILON,
        "no equipment"
    );
    runtime.block_on(process.shutdown()).unwrap();
}

/// What `run` returns, and the top speed `motion` reported while it ran, sampled
/// every 5 ms.
fn top_speed_during<T>(
    motion: &tokio::sync::watch::Receiver<probe_runtime::control_thread::MotionSample>,
    run: impl FnOnce() -> T,
) -> (T, f64) {
    use std::sync::atomic::{AtomicBool, Ordering};

    let peak = Arc::new(Mutex::new(0.0_f64));
    let done = Arc::new(AtomicBool::new(false));
    let watcher = {
        let (peak, done) = (Arc::clone(&peak), Arc::clone(&done));
        let motion = motion.clone();
        std::thread::spawn(move || {
            while !done.load(Ordering::Acquire) {
                let speed = motion.borrow().speed;
                let mut peak = peak.lock().unwrap();
                *peak = peak.max(speed);
                drop(peak);
                std::thread::sleep(Duration::from_millis(5));
            }
        })
    };
    let ran = run();
    done.store(true, Ordering::Release);
    watcher.join().unwrap();
    let peak = *peak.lock().unwrap();
    (ran, peak)
}

/// The drive settings the fleet hands over reach the robot's runtime: a robot that
/// cannot tell what it carries drives as if it carried the strictest payload it
/// may, here one held to 0.3 m/s, unless the task names what is aboard. See
/// ADR-099.
#[test]
fn the_fleets_drive_settings_hold_a_robot_that_cannot_tell_its_load_to_its_strictest_payload() {
    let port = broker();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let robot_id = Uuid::new_v4();
    let on = layout(2.0);
    let files = runtime
        .block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
        .unwrap();
    let url = format!(
        "http://{}/files/v1/layout/{}",
        files.local_addr().unwrap(),
        on.0.hash
    );
    runtime.spawn(serve_bundle(files, on.1.clone()));
    let process = robot_on(&runtime, robot_id, None, port);
    let mut fleet =
        MqttConduitAdapter::connect("127.0.0.1".to_owned(), port, robot_id, Capabilities::new())
            .unwrap();
    let states = fleet.subscribe_state();
    let announced = fleet
        .subscribe_announce()
        .unwrap()
        .recv_timeout(Duration::from_secs(10))
        .expect("the robot's announcement");
    let settings = serde_json::from_value(serde_json::json!({ "drive": {
        "tuned": {},
        "loads": [{
            "payload": "glass",
            "weight_kg": 0.0,
            "pinned": { "limits": { "speed_mps": 0.3 } }
        }, {
            "payload": "tote",
            "weight_kg": 0.0,
            "pinned": { "limits": { "speed_mps": 1.0 } }
        }]
    }}))
    .unwrap();
    fleet
        .init(&InitRobot {
            robot_id,
            boot_id: announced.boot_id,
            fleet_epoch: "e1".into(),
            reclaim: Vec::new(),
            layout_current: Some(BundleNotice {
                url,
                ..on.0.clone()
            }),
            layout_next: None,
            emergency_stop: false,
            paused: false,
            fleet_clock_ms: 0,
            not_ready: Vec::new(),
            layout_generation: 0,
            robot_settings: Some(settings),
            robot_settings_generation: 1,
            robot_settings_hash: String::new(),
        })
        .unwrap();
    let planned = LayoutRef {
        map: on.0.map.clone(),
        hash: on.0.hash.clone(),
    };
    await_state(&states, "on the layout fetched", |s| {
        s.handover.layout_active
            == Some(LayoutSlot {
                layout: Some(planned.clone()),
            })
    });
    started(&runtime, &process);

    // Drives `to` with the fleet saying `load` is aboard; the top speed on the way.
    let mut drive_to = |(from, to): (&str, &str), load: LoadAboard, x: f64| {
        let mut task = TaskSpec::new(Uuid::new_v4(), "navigate")
            .with_route(vec![from.into(), to.into()], planned.clone());
        task.load = load;
        let (arrived, peak) = top_speed_during(&process.async_handle.motion_rx, || {
            assert_eq!(fleet.dispatch(&task).unwrap(), AdapterAck::Accepted);
            await_state(&states, "with the task done", |s| {
                s.completed_tasks.contains(&task.task_id)
            })
        });
        assert!((arrived.x - x).abs() < 0.2, "at node {to}: {}", arrived.x);
        peak
    };
    let strictest = drive_to(("A", "B"), LoadAboard::Unknown, 2.0);
    assert!(
        strictest > 0.2 && strictest <= 0.3 + 1e-9,
        "drove at up to {strictest} m/s"
    );
    // A load the fleet names is driven as that payload; a name the robot was not
    // told of is driven as the strictest.
    let laden = |name: &str| LoadAboard::Laden(vec![AboardPayload::named(name)]);
    let tote = drive_to(("B", "A"), laden("tote"), 0.0);
    assert!(
        tote > 0.35 && tote <= 1.0 + 1e-9,
        "a tote at up to {tote} m/s"
    );
    let unnamed = drive_to(("A", "B"), laden("crate"), 2.0);
    assert!(
        unnamed <= 0.3 + 1e-9,
        "an unnamed load at up to {unnamed} m/s"
    );
    runtime.block_on(process.shutdown()).unwrap();
}

/// The robot tells the fleet what it makes of its settings: as it connects, before any
/// were handed over, and once it took some, those it refuses among them.
#[test]
fn the_robot_reports_what_it_refuses_of_the_fleets_settings() {
    let port = broker();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let robot_id = Uuid::new_v4();
    let process = robot_on(&runtime, robot_id, None, port);
    let mut fleet =
        MqttConduitAdapter::connect("127.0.0.1".to_owned(), port, robot_id, Capabilities::new())
            .unwrap();
    let announced = fleet
        .subscribe_announce()
        .unwrap()
        .recv_timeout(Duration::from_secs(10))
        .expect("the robot's announcement");
    assert!(
        !announced.carries(probe_fleet_interface::handover::features::SETTINGS_MODEL),
        "it runs by no model file to lay the model's groups over"
    );
    let reports = fleet.subscribe_settings().unwrap();
    let next = || {
        reports
            .recv_timeout(Duration::from_secs(10))
            .expect("a settings report")
    };
    let first = next();
    assert_eq!(first.boot_id, announced.boot_id);
    assert_eq!((first.hash.as_str(), first.refused.len()), ("", 0));

    let settings = probe_fleet_interface::RobotSettings {
        model: serde_json::from_value(serde_json::json!({
            "fork": { "wait_ms": 30_000 },
        }))
        .unwrap(),
        ..Default::default()
    };
    fleet
        .init(&InitRobot {
            robot_id,
            boot_id: announced.boot_id,
            fleet_epoch: "e1".into(),
            reclaim: Vec::new(),
            layout_current: None,
            layout_next: None,
            emergency_stop: false,
            paused: false,
            fleet_clock_ms: 0,
            not_ready: Vec::new(),
            layout_generation: 0,
            robot_settings_hash: settings.hash(),
            robot_settings: Some(settings.clone()),
            robot_settings_generation: 1,
        })
        .unwrap();
    // What it said before may come twice: it tells it as it connects and again as it
    // introduces itself.
    let report = std::iter::repeat_with(next)
        .find(|report| *report != first)
        .expect("reports without end");
    assert_eq!(report.hash, settings.hash());
    assert_eq!(
        report.refused,
        [probe_fleet_interface::SettingRefused::new(
            "fork",
            "unsupported"
        )]
    );
    runtime.block_on(process.shutdown()).unwrap();
}

#[test]
fn a_handshake_counts_a_transfer_only_when_it_ends_well_with_a_payload_direction() {
    use probe_fleet_interface::equipment::TransferDirection;

    let book = CounterBook::default();
    let charge = probe_fleet_interface::equipment::EquipmentStep {
        slot: None,
        midway: false,
        already_docked: false,
        equipment_id: "charger-1".into(),
        port: "C1".into(),
        contact_node: "N1".into(),
        level: None,
        contact_offset: None,
        dock_tolerance: None,
        direction: None,
        protocol: None,
        comm_id: None,
        retries: 0,
    };
    let transfer = probe_fleet_interface::equipment::EquipmentStep {
        direction: Some(TransferDirection::Receive),
        ..charge.clone()
    };
    count_transfer(&book, &charge, &Ok(()));
    count_transfer(&book, &transfer, &Err(Ending::of("handshake failed")));
    count_transfer(&book, &transfer, &Ok(()));
    assert!((book.value(items::TRANSFERS) - 1.0).abs() < f64::EPSILON);
    assert!(book.value(items::TASKS_DONE).abs() < f64::EPSILON);
}

/// An alarm that stood a moment between two state frames still reaches the fleet,
/// once, and a later frame says it is down: a stage timeout settled at once, as at
/// the entry node, stands a single safety cycle.
#[test]
fn an_alarm_up_and_down_between_two_frames_reaches_the_fleet_once() {
    let port = broker();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let robot_id = Uuid::new_v4();
    let process = robot_on(&runtime, robot_id, None, port);
    let fleet =
        MqttConduitAdapter::connect("127.0.0.1".to_owned(), port, robot_id, Capabilities::new())
            .unwrap();
    let states = fleet.subscribe_state();
    fleet
        .subscribe_announce()
        .unwrap()
        .recv_timeout(Duration::from_secs(10))
        .expect("the robot's announcement");
    started(&runtime, &process);
    let code = "PIO_TIMEOUT_RECEIVE_03";
    let has = |state: &RobotStateUpdated| state.alarms.iter().any(|a| a.code == code);
    await_state(&states, "without the alarm", |s| !has(s));

    let control = process.async_handle.sender();
    control.report_stage_timeout(probe_robot::alarm::PioRun::Receive, 3);
    control.settle_at_entry_node();

    await_state(&states, "with the moment's alarm", has);
    await_state(&states, "with it down again", |s| !has(s));
}

/// A Danger the safety loop raises refuses work from the frame that reports it,
/// though the standing alarms reach the link through the control loop and the
/// bridge only cycles later: here the bridge polls slowly, holding them back long
/// enough for the fleet to dispatch in between.
#[test]
fn a_danger_refuses_work_from_the_frame_that_reports_it() {
    let port = broker();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let robot_id = Uuid::new_v4();
    let on = layout(2.0);
    let process = tuned_robot_starting(
        &runtime,
        robot_id,
        Some(&on),
        port,
        Keeps::default(),
        |config| config.async_bridge.poll_interval_ms = 1_000,
    );
    runtime
        .block_on(process.send_command(ControlCommand::Initialize))
        .unwrap();
    let mut fleet =
        MqttConduitAdapter::connect("127.0.0.1".to_owned(), port, robot_id, Capabilities::new())
            .unwrap();
    let states = fleet.subscribe_state();
    fleet
        .subscribe_announce()
        .unwrap()
        .recv_timeout(Duration::from_secs(10))
        .expect("the robot's announcement");
    started(&runtime, &process);
    let code = "HOST_MEMORY_DANGER";

    process
        .async_handle
        .sender()
        .set_host_memory(Some(probe_robot::AlarmGrade::Danger));
    await_state(&states, "with the Danger", |s| {
        s.alarms.iter().any(|a| a.code == code)
    });
    let near = TaskSpec::new(Uuid::new_v4(), "navigate").with_route(
        vec!["A".into(), "B".into()],
        LayoutRef {
            map: on.0.map.clone(),
            hash: on.0.hash.clone(),
        },
    );
    assert_eq!(
        fleet.dispatch(&near).unwrap(),
        AdapterAck::Rejected {
            reason: probe_fleet_interface::alarm_refusal(code)
        }
    );
    runtime.block_on(process.shutdown()).unwrap();
}

/// A Danger the safety loop holds is in every frame, though the standing alarms
/// reach the link through the control loop and the bridge only cycles later and
/// the frame before took the raised ones already. Two frames in a row with no
/// safety cycle between would otherwise carry it once: the second would tell the
/// fleet it was down, and a dispatch judged on it would be taken.
#[test]
fn every_frame_carries_a_danger_the_safety_loop_holds() {
    use probe_robot::alarm::{ActiveAlarms, codes};

    let runtime = tokio::runtime::Runtime::new().unwrap();
    let process = {
        let _inside = runtime.enter();
        let mut config =
            RobotProcessConfig::new(RobotRuntimeConfig::new(Uuid::new_v4(), Capabilities::new()));
        // The bridge passes nothing on after its first poll, at start.
        config.async_bridge.poll_interval_ms = 60_000;
        RobotProcess::spawn(
            config,
            Box::new(StubLocalization::new(probe_robot::types::Pose::ORIGIN)),
            Box::new(StubNavigation::new()),
            Box::new(StubPerception::new()),
        )
    };
    let handle = &process.async_handle;
    let feed = RobotFeed {
        motion: handle.motion_rx.clone(),
        duty: handle.duty_rx.clone(),
        alarms: handle.alarms_rx.clone(),
        self_check: handle.self_check_rx.clone(),
        events: handle.subscribe_events(),
        control: handle.sender(),
        judge: None,
        deck: crate::deck::Deck::default(),
        port: None,
        dock_marker: None,
        kept: None,
        kept_settings: None,
        counters: None,
        drive: Mutex::new(process.drive.clone()),
        drive_report: handle.drive_report_rx.clone(),
        field_sets: None,
        alarm_params: crate::alarm_params::AlarmParams::default(),
        work: tokio::sync::watch::Sender::new(None),
        link: None,
        ending_for_system_reset: Arc::default(),
    };
    let code = codes::HOST_MEMORY_DANGER;
    // The bridge's task has run its first poll by then.
    std::thread::sleep(Duration::from_millis(500));

    handle
        .sender()
        .set_host_memory(Some(probe_robot::AlarmGrade::Danger));
    // A frame going out with nothing left over from the one before.
    let frame = || {
        let mut unsent = ActiveAlarms::NONE;
        feed.reported_alarms(&mut unsent)
    };
    let deadline = Instant::now() + Duration::from_secs(10);
    while !frame().contains(code) {
        assert!(
            Instant::now() <= deadline,
            "the safety loop never raised it"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    for next in 0..3 {
        // No safety cycle since the frame before: what it raised meanwhile is taken.
        let _ = handle.sender().take_raised_since();
        assert!(frame().contains(code), "frame {next}");
    }
    assert!(
        !handle.alarms_rx.borrow().contains(code),
        "the bridge has not passed it on"
    );
    runtime.block_on(process.shutdown()).unwrap();
}

/// The state frame carries the start-up check: running while the robot starts up,
/// over once it has.
#[test]
fn the_state_frame_carries_the_start_up_check_until_and_after_start_up() {
    use probe_fleet_interface::self_check::CheckOccasion;
    let port = broker();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let robot_id = Uuid::new_v4();
    let process = robot_starting(&runtime, robot_id, None, port, Keeps::default());
    let fleet =
        MqttConduitAdapter::connect("127.0.0.1".to_owned(), port, robot_id, Capabilities::new())
            .unwrap();
    let states = fleet.subscribe_state();
    let checking = |finished: bool| {
        move |state: &RobotStateUpdated| {
            state
                .self_check
                .as_ref()
                .is_some_and(|c| c.occasion == CheckOccasion::Boot && c.finished == finished)
        }
    };
    await_state(&states, "with the check running", checking(false));

    runtime
        .block_on(process.send_command(ControlCommand::Initialize))
        .unwrap();
    started(&runtime, &process);
    await_state(&states, "with the check over", checking(true));
}

/// What the broker on `port` forwards on `topics`, topic and payload, as a client of
/// its own hears it. Returns once the broker took the subscriptions: what is sent from
/// then on is heard.
fn overhear(
    runtime: &tokio::runtime::Runtime,
    port: u16,
    topics: &[&str],
) -> mpsc::Receiver<(String, Vec<u8>)> {
    let (watcher, mut eventloop) = rumqttc::AsyncClient::new(
        rumqttc::MqttOptions::new(format!("watcher-{}", Uuid::new_v4()), "127.0.0.1", port),
        32,
    );
    let (heard, hearing) = mpsc::channel();
    let (took, taken) = mpsc::channel();
    runtime.spawn(async move {
        loop {
            match eventloop.poll().await {
                Ok(rumqttc::Event::Incoming(rumqttc::Packet::Publish(p))) => {
                    let _ = heard.send((p.topic, p.payload.to_vec()));
                }
                Ok(rumqttc::Event::Incoming(rumqttc::Packet::SubAck(_))) => {
                    let _ = took.send(());
                }
                Ok(_) => {}
                Err(_) => tokio::time::sleep(Duration::from_millis(50)).await,
            }
        }
    });
    for topic in topics {
        runtime
            .block_on(watcher.subscribe(*topic, rumqttc::QoS::AtLeastOnce))
            .unwrap();
    }
    for topic in topics {
        taken
            .recv_timeout(Duration::from_secs(10))
            .unwrap_or_else(|e| panic!("the broker took no subscription to {topic}: {e}"));
    }
    hearing
}

/// A robot that keeps lifetime counters publishes the newest row of its report
/// chain as it connects, retained, its hash over the body it carries, and its
/// state frames name that row; a row the writer adds later goes out too, linked to
/// the one before by the body alone, and the frames name it next. See ADR-091.
///
/// The robot sends a row before the frames that name it, but the broker keeps one
/// client's order within a topic only: a frame may reach a subscriber ahead of the
/// row it names. So the test waits for each row and then for a frame naming it,
/// and never reads which came first.
#[test]
fn the_robot_publishes_its_counters_report_chain_and_names_its_head_in_the_frame() {
    use prost::Message as _;
    use sha2::Digest as _;
    let port = broker();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let robot_id = Uuid::new_v4();
    let dir = std::env::temp_dir().join(format!("probe-counters-report-{robot_id}"));
    std::fs::create_dir_all(&dir).unwrap();
    let store = probe_maintenance_sqlite::SqliteStore::open(dir.join("robot.sqlite")).unwrap();
    let book = Arc::new(CounterBook::default());
    book.add(items::SERVER_STARTS, 1.0);
    let writer = reporting_writer(
        &runtime,
        Arc::new(store),
        &book,
        robot_id,
        "",
        Duration::from_millis(100),
    );
    let _process = keeping_robot_on(
        &runtime,
        robot_id,
        None,
        port,
        Keeps {
            counters: Some(Arc::clone(&book)),
            ..Keeps::default()
        },
    );

    let counters = probe_fleet_interface_conduit::counters_topic(robot_id);
    let state = probe_fleet_interface_conduit::state_topic(robot_id);
    let hearing = overhear(&runtime, port, &[&counters, &state]);
    // The head numbered `seq` once a state frame has named it too.
    let row_numbered = |seq: u64, ask: bool| {
        let deadline = Instant::now() + Duration::from_secs(20);
        let (mut row, mut named): (Option<pb::CounterChainRow>, Option<u64>) = (None, None);
        loop {
            assert!(
                Instant::now() <= deadline,
                "row {seq}: {} heard, frames last named {named:?}",
                if row.is_some() { "" } else { "not" }
            );
            if let (Some(row), Some(named)) = (&row, named)
                && named == seq
            {
                return row.clone();
            }
            if ask && row.is_none() {
                book.ask_report();
            }
            let Ok((topic, payload)) = hearing.recv_timeout(Duration::from_millis(200)) else {
                continue;
            };
            if topic == state {
                named = pb::RobotState::decode(payload.as_slice())
                    .unwrap()
                    .counters_revision;
            } else if topic == counters {
                let message = pb::RobotCounters::decode(payload.as_slice()).unwrap();
                assert_eq!(message.robot_id, robot_id.to_string());
                let head = message.head.unwrap();
                if head.seq == seq {
                    row = Some(head);
                }
            }
        }
    };

    let first = row_numbered(1, false);
    assert_eq!(first.kind(), pb::CounterRowKind::Report);
    assert_eq!(sha2::Sha256::digest(&first.body).as_slice(), first.hash);
    let body = pb::CountersBody::decode(first.body.as_slice()).unwrap();
    assert_eq!(
        (body.seq, body.prev_hash.as_slice()),
        (1, [0; 32].as_slice())
    );
    assert_eq!(body.robot_id, robot_id.to_string());
    let starts = |body: &pb::CountersBody| {
        body.robot
            .iter()
            .find(|v| v.item == items::SERVER_STARTS.name)
            .map(|v| v.value)
    };
    assert_eq!(starts(&body), Some(1.0));

    book.add(items::SERVER_STARTS, 1.0);
    let second = row_numbered(2, true);
    let body = pb::CountersBody::decode(second.body.as_slice()).unwrap();
    assert_eq!(body.prev_hash, first.hash, "linked to the row before");
    assert_eq!(starts(&body), Some(2.0));
    assert_eq!(sha2::Sha256::digest(&second.body).as_slice(), second.hash);
    runtime.block_on(writer.join());
    let _ = std::fs::remove_dir_all(&dir);
}

/// The fleet's cancel ends a task without failing it and is logged at info; every
/// ending that is a failure stays a warning.
#[test]
fn a_cancelled_task_is_logged_at_info_and_every_failure_as_a_warning() {
    use probe_fleet_interface::{
        CANCELLED, CHARGE_STOPPED, EMERGENCY_STOP, HANDSHAKE, PATH_DROPPED, PATH_FAILED,
        PATH_REFUSED,
    };
    assert_eq!(ending_level(CANCELLED), tracing::Level::INFO);
    for failure in [
        PATH_REFUSED,
        PATH_FAILED,
        PATH_DROPPED,
        EMERGENCY_STOP,
        HANDSHAKE,
        CHARGE_STOPPED,
    ] {
        assert_eq!(ending_level(failure), tracing::Level::WARN, "{failure}");
    }
}

/// The host hears the work the robot takes before the fleet hears it taken: the
/// fleet may stop asking the robot for work once it has its answer, and the host
/// must not take the robot down in between.
///
/// The answer waits on a request queue that is full and never drained, so the
/// work is read while the fleet has yet to hear anything. Nothing beats state
/// frames here, which report the work too.
#[test]
fn the_host_hears_a_task_taken_before_the_fleet_hears_its_answer() {
    use prost::Message as _;
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let robot_id = Uuid::new_v4();
    let on = layout(2.0);
    let (process, link) = {
        let _inside = runtime.enter();
        process_and_link(robot_id, Some(&on), |_| {})
    };
    runtime
        .block_on(process.send_command(ControlCommand::Initialize))
        .unwrap();
    started(&runtime, &process);

    let feed = feed_of(&process, Keeps::default());
    let mut work = feed.work.subscribe();
    // The event loop is kept, so a request waits on the queue rather than failing.
    let (client, _eventloop) =
        rumqttc::AsyncClient::new(rumqttc::MqttOptions::new("seat", "127.0.0.1", 1), 1);
    client
        .try_publish("queued", rumqttc::QoS::AtMostOnce, false, Vec::<u8>::new())
        .unwrap();
    let (_up, up_seen) = tokio::sync::watch::channel(true);
    let seat = Arc::new(Seat {
        boot_id: link.boot.id.to_string(),
        link: Mutex::new(link),
        client,
        feed,
        tls: None,
        alarms: Mutex::new(FrameAlarms::default()),
        counters_sent: Mutex::new(None),
        settings_sent: Mutex::new(None),
        announced_chain: Mutex::new(String::new()),
        announced_drive: Mutex::new(None),
        introduced: std::sync::atomic::AtomicBool::new(false),
        announcing: tokio::sync::Mutex::new(()),
        last_sent: Mutex::new(None),
        up: up_seen,
        closing: std::sync::atomic::AtomicBool::new(false),
        order: tokio::sync::Mutex::new(()),
    });

    let task = Uuid::new_v4().to_string();
    let dispatch = pb::DispatchRequest {
        task_id: task.clone(),
        task_type: "navigate".into(),
        mission_id: Uuid::new_v4().to_string(),
        attempt: 1,
        route: vec!["A".into(), "B".into()],
        layout: Some(pb::LayoutRef {
            map: on.0.map.clone(),
            hash: on.0.hash.clone(),
        }),
        ..pb::DispatchRequest::default()
    };
    let answering = runtime.spawn({
        let seat = Arc::clone(&seat);
        async move { seat.on_dispatch(&dispatch.encode_to_vec()).await }
    });

    let told = runtime.block_on(async {
        let seen = tokio::time::timeout(Duration::from_secs(10), work.wait_for(Option::is_some));
        seen.await
            .ok()
            .and_then(|seen| seen.ok().map(|work| work.clone()))
    });
    assert_eq!(
        told.flatten().as_deref(),
        Some(task.as_str()),
        "the host hears the task before the answer goes out"
    );
    assert!(
        !answering.is_finished(),
        "the answer still waits on the request queue"
    );
    answering.abort();
    runtime.block_on(process.shutdown()).unwrap();
}

/// A cancel taken once a door pass ended, before the worker drives on past the
/// door, ends the task where the robot stands: the worker starts no path for it.
#[test]
fn a_cancel_taken_after_a_door_keeps_the_robot_from_driving_on_past_it() {
    use crate::fleet_link::tests::{Offer as _, door, interrupt, ready, row, task, through_doors};
    use prost::Message as _;
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _inside = runtime.enter();
    let (process, _) = process_and_link(Uuid::new_v4(), None, |_| {});
    runtime
        .block_on(process.send_command(ControlCommand::Initialize))
        .unwrap();
    started(&runtime, &process);
    let on = row("f1");
    let mut link = ready(&on);
    let job = match link.offer(&through_doors(
        &["B", "C", "D"],
        &[door("door-1", "B", "C", "RF")],
        &on.0,
    )) {
        crate::fleet_link::Dispatch::Take(job) => *job,
        other => panic!("expected the task taken, got {other:?}"),
    };
    let leg = &job.doors[0];
    link.piece(job.run, Uuid::new_v4(), leg.through_route_of.clone());
    link.begin_door(job.run).unwrap();
    assert!(
        link.door_passed(job.run),
        "past the door, still on the task"
    );

    let seat = seat_of(link, &process);
    let cancel = interrupt(pb::InterruptKind::CancelTask, &task(1)).encode_to_vec();
    runtime.block_on(seat.on_interrupt(&cancel));
    assert!(!seat.link().on(job.run), "the cancel ended the task");

    let here = super::Place::at(probe_robot::types::Pose::ORIGIN);
    let drove_on = runtime.block_on(seat.drive_past_door(job.run, leg, here, &mut None));
    assert!(matches!(drove_on, Ok(false)), "no drive on past the door");
    let mut duty = process.async_handle.duty_rx.clone();
    let path = runtime.block_on(async {
        tokio::time::timeout(Duration::from_secs(2), duty.wait_for(|d| d.task.is_some()))
            .await
            .map(|seen| seen.map(|d| d.task))
    });
    assert!(path.is_err(), "no path starts past the door: {path:?}");
    runtime.block_on(process.shutdown()).unwrap();
}

/// Between two drives of its task, no path on its runtime, a robot a person moved from
/// where the last one left it says that it waits for a route, and is sent nowhere until
/// it stands there again or its task is withdrawn. Off automatic it is not judged.
#[test]
fn a_robot_moved_between_two_drives_waits_for_a_route() {
    use crate::fleet_link::tests::{Offer as _, door, interrupt, ready, row, task, through_doors};
    use prost::Message as _;
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _inside = runtime.enter();
    let (process, _) = process_and_link(Uuid::new_v4(), None, |_| {});
    runtime
        .block_on(process.send_command(ControlCommand::Initialize))
        .unwrap();
    started(&runtime, &process);
    let on = row("f1");
    let mut link = ready(&on);
    let job = match link.offer(&through_doors(
        &["B", "C", "D"],
        &[door("door-1", "B", "C", "RF")],
        &on.0,
    )) {
        crate::fleet_link::Dispatch::Take(job) => *job,
        other => panic!("expected the task taken, got {other:?}"),
    };
    let mut feed = feed_of(&process, Keeps::default());
    let motion = tokio::sync::watch::Sender::new(*feed.motion.borrow());
    let duty = tokio::sync::watch::Sender::new(*feed.duty.borrow());
    (feed.motion, feed.duty) = (motion.subscribe(), duty.subscribe());
    let seat = seat_on(link, feed);
    let place = super::Place::end_of(&job.doors[0].through[..1]).expect("in front of the door");
    let node = job.doors[0].through[0].clone();
    let stand = |x: f64, y: f64| {
        motion.send_modify(|m| m.pose = probe_robot::types::Pose::new(x, y, 0.0));
    };
    let turn = |mode| duty.send_modify(|d| d.mode = mode);
    let waits = || seat.frame().awaits_route;
    let settle = || std::thread::sleep(Duration::from_millis(200));

    turn(probe_robot::RobotModeState::Manual);
    stand(node.x, node.y + 1.0);
    let waiting = runtime.spawn({
        let seat = Arc::clone(&seat);
        async move { seat.wait_to_go_on(job.run, None, place).await }
    });
    settle();
    assert_eq!(waits(), Some(false), "a person has it");
    turn(probe_robot::RobotModeState::Automatic);
    settle();
    assert_eq!(waits(), Some(true));
    assert!(!waiting.is_finished());
    turn(probe_robot::RobotModeState::Manual);
    assert_eq!(waits(), Some(false), "a person has it again");
    turn(probe_robot::RobotModeState::Automatic);
    settle();
    assert_eq!(waits(), Some(true), "left where it was");

    turn(probe_robot::RobotModeState::Manual);
    stand(node.x, node.y + 0.1);
    turn(probe_robot::RobotModeState::Automatic);
    let went_on = runtime.block_on(waiting).unwrap();
    assert!(matches!(went_on, Ok(true)), "put back, it goes on");
    assert_eq!(waits(), Some(false));

    stand(node.x + 5.0, node.y);
    let waiting = runtime.spawn({
        let seat = Arc::clone(&seat);
        async move { seat.wait_to_go_on(job.run, None, place).await }
    });
    settle();
    assert_eq!(waits(), Some(true));
    let cancel = interrupt(pb::InterruptKind::CancelTask, &task(1)).encode_to_vec();
    runtime.block_on(seat.on_interrupt(&cancel));
    let went_on = runtime.block_on(waiting).unwrap();
    assert!(matches!(went_on, Ok(false)), "its task withdrawn");
    assert_eq!(waits(), Some(false));
    runtime.block_on(process.shutdown()).unwrap();
}

/// Moved from in front of a door before it drove through, the robot has no path on its
/// runtime for the piece through it: a cancel ends its task at once, whether it comes as
/// the pass ends or as the robot waits for a route.
#[test]
fn a_cancel_of_a_robot_moved_from_in_front_of_a_door_ends_its_task() {
    use crate::fleet_link::tests::{Offer as _, door, interrupt, ready, row, task, through_doors};
    use prost::Message as _;
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _inside = runtime.enter();
    let (process, _) = process_and_link(Uuid::new_v4(), None, |_| {});
    runtime
        .block_on(process.send_command(ControlCommand::Initialize))
        .unwrap();
    started(&runtime, &process);
    let cancel = interrupt(pb::InterruptKind::CancelTask, &task(1)).encode_to_vec();
    for as_the_pass_ends in [true, false] {
        let on = row("f1");
        let mut link = ready(&on);
        let job = match link.offer(&through_doors(
            &["B", "C", "D"],
            &[door("door-1", "B", "C", "RF")],
            &on.0,
        )) {
            crate::fleet_link::Dispatch::Take(job) => *job,
            other => panic!("expected the task taken, got {other:?}"),
        };
        // As the pass leaves it: begun, and ended with the path through never sent.
        let leg = &job.doors[0];
        link.piece(job.run, Uuid::new_v4(), leg.through_route_of.clone());
        link.begin_door(job.run).unwrap();
        link.end_door(job.run);
        let mut feed = feed_of(&process, Keeps::default());
        let motion = tokio::sync::watch::Sender::new(*feed.motion.borrow());
        feed.motion = motion.subscribe();
        let seat = seat_on(link, feed);
        let place = super::Place::end_of(&leg.through[..1]).expect("in front of the door");
        let (x, y) = (leg.through[0].x, leg.through[0].y);
        motion.send_modify(|m| m.pose = probe_robot::types::Pose::new(x, y + 1.0, 0.0));

        if as_the_pass_ends {
            runtime.block_on(seat.on_interrupt(&cancel));
        }
        let waiting = runtime.spawn({
            let seat = Arc::clone(&seat);
            async move { seat.wait_to_go_on(job.run, None, place).await }
        });
        if !as_the_pass_ends {
            std::thread::sleep(Duration::from_millis(200));
            assert_eq!(seat.frame().awaits_route, Some(true));
            runtime.block_on(seat.on_interrupt(&cancel));
        }
        let ended = runtime
            .block_on(async { tokio::time::timeout(Duration::from_secs(2), waiting).await })
            .unwrap_or_else(|_| panic!("as the pass ends: {as_the_pass_ends}: it still waits"));
        let ended = ended.unwrap().map_err(|e| e.error);
        if as_the_pass_ends {
            assert_eq!(ended, Err(CANCELLED.to_owned()));
        } else {
            assert_eq!(ended, Ok(false));
            assert!(!seat.link().on(job.run), "ended by the cancel itself");
        }
    }
    runtime.block_on(process.shutdown()).unwrap();
}

/// Past a door the robot drives on only on automatic: off it, it waits on its task and
/// sends the runtime no path, and a path the runtime refused as the switch turned is
/// sent again. The link reads the switch and the runtime's events through the test, which
/// shows it the switch turned only as the refusal comes.
#[test]
fn past_a_door_the_robot_waits_for_automatic_and_drives_on() {
    use crate::fleet_link::tests::{Offer as _, door, ready, row, through_doors};
    use probe_device::SwitchPosition::{Automatic, Manual};
    use probe_robot::{RobotModeState, RuntimeEvent};
    use probe_runtime::control_thread::DutySample;
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _inside = runtime.enter();
    let (process, _) = process_and_link(Uuid::new_v4(), None, |_| {});
    runtime
        .block_on(process.send_command(ControlCommand::Initialize))
        .unwrap();
    started(&runtime, &process);
    let on = row("f1");
    let mut link = ready(&on);
    let job = match link.offer(&through_doors(
        &["B", "C", "D"],
        &[door("door-1", "B", "C", "RF")],
        &on.0,
    )) {
        crate::fleet_link::Dispatch::Take(job) => *job,
        other => panic!("expected the task taken, got {other:?}"),
    };
    let leg = &job.doors[0];
    link.piece(job.run, Uuid::new_v4(), leg.through_route_of.clone());
    link.begin_door(job.run).unwrap();
    assert!(link.door_passed(job.run));

    let mut feed = feed_of(&process, Keeps::default());
    let mut actual = process.async_handle.duty_rx.clone();
    let read = tokio::sync::watch::Sender::new(*actual.borrow());
    feed.duty = read.subscribe();
    let (relay, relayed) = tokio::sync::broadcast::channel(64);
    feed.events = relayed;
    let seat = seat_on(link, feed);
    let mut events = process.async_handle.subscribe_events();
    let turn = |position| process.async_handle.set_operating_switch(position).unwrap();

    let task = runtime.block_on(async {
        // The runtime is off automatic before the link reads it: it refuses the path.
        turn(Manual);
        let off = |d: &DutySample| !d.mode.is_automatic();
        actual.wait_for(off).await.unwrap();
        let mut unsettled = None;
        let here = super::Place::at(probe_robot::types::Pose::ORIGIN);
        let drive = seat.drive_past_door(job.run, leg, here, &mut unsettled);
        let refusals = std::cell::Cell::new(0);
        let relaying = async {
            loop {
                let event = events.recv().await.unwrap();
                if matches!(event, RuntimeEvent::NavigationRefused { .. }) {
                    refusals.set(refusals.get() + 1);
                    read.send_modify(|d| d.mode = RobotModeState::Manual);
                }
                let _ = relay.send(event);
            }
        };
        let turning = async {
            read.subscribe().wait_for(off).await.unwrap();
            tokio::time::sleep(Duration::from_millis(500)).await;
            turn(Automatic);
            actual.wait_for(|d| d.mode.is_automatic()).await.unwrap();
            read.send_modify(|d| d.mode = RobotModeState::Automatic);
            actual.wait_for(|d| d.task.is_some()).await.unwrap().task
        };
        let task = async {
            tokio::select! {
                ended = drive => panic!("ended on the way: {:?}", ended.map_err(|e| e.error)),
                () = relaying => unreachable!(),
                task = turning => task,
            }
        };
        let task = tokio::time::timeout(Duration::from_secs(20), task).await;
        assert_eq!(refusals.get(), 1, "no path is sent off automatic");
        task
    });
    assert!(task.expect("the robot drives on").is_some());
    runtime.block_on(process.shutdown()).unwrap();
}

/// A cancel of a task whose path past a door the runtime refused for the switch ends it
/// there, however close to the refusal it comes: the robot, back on automatic, does not
/// drive a task the fleet has cancelled.
#[test]
fn a_cancel_after_a_path_past_a_door_was_refused_ends_the_task() {
    use crate::fleet_link::tests::{Offer as _, door, interrupt, ready, row, task, through_doors};
    use probe_device::SwitchPosition::{Automatic, Manual};
    use probe_robot::{RobotModeState, RuntimeEvent};
    use prost::Message as _;
    for with_the_refusal in [true, false] {
        let told = format!("with the refusal: {with_the_refusal}");
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let _inside = runtime.enter();
        let (process, _) = process_and_link(Uuid::new_v4(), None, |_| {});
        runtime
            .block_on(process.send_command(ControlCommand::Initialize))
            .unwrap();
        started(&runtime, &process);
        let on = row("f1");
        let mut link = ready(&on);
        let job = match link.offer(&through_doors(
            &["B", "C", "D"],
            &[door("door-1", "B", "C", "RF")],
            &on.0,
        )) {
            crate::fleet_link::Dispatch::Take(job) => *job,
            other => panic!("expected the task taken, got {other:?}"),
        };
        let leg = &job.doors[0];
        link.piece(job.run, Uuid::new_v4(), leg.through_route_of.clone());
        link.begin_door(job.run).unwrap();
        assert!(link.door_passed(job.run));

        let mut feed = feed_of(&process, Keeps::default());
        let mut actual = process.async_handle.duty_rx.clone();
        let read = tokio::sync::watch::Sender::new(*actual.borrow());
        feed.duty = read.subscribe();
        let (relay, relayed) = tokio::sync::broadcast::channel(64);
        feed.events = relayed;
        let seat = seat_on(link, feed);
        let mut events = process.async_handle.subscribe_events();
        let turn = |position| process.async_handle.set_operating_switch(position).unwrap();
        let cancel = interrupt(pb::InterruptKind::CancelTask, &task(1)).encode_to_vec();

        let ended = runtime.block_on(async {
            turn(Manual);
            actual.wait_for(|d| !d.mode.is_automatic()).await.unwrap();
            let mut unsettled = None;
            let here = super::Place::at(probe_robot::types::Pose::ORIGIN);
            let drive = seat.drive_past_door(job.run, leg, here, &mut unsettled);
            let relaying = async {
                loop {
                    let event = events.recv().await.unwrap();
                    let refused = matches!(event, RuntimeEvent::NavigationRefused { .. });
                    if refused {
                        read.send_modify(|d| d.mode = RobotModeState::Manual);
                        if with_the_refusal {
                            seat.on_interrupt(&cancel).await;
                        }
                    }
                    let _ = relay.send(event);
                    if refused && !with_the_refusal {
                        // The link has read the refusal and waits by now.
                        tokio::time::sleep(Duration::from_millis(200)).await;
                        seat.on_interrupt(&cancel).await;
                    }
                }
            };
            let ended = async {
                tokio::select! {
                    ended = drive => ended.map_err(|e| e.error),
                    () = relaying => unreachable!(),
                }
            };
            tokio::time::timeout(Duration::from_secs(3), ended).await
        });
        let ended = ended.unwrap_or_else(|_| panic!("{told}: the cancelled task still waits"));
        if with_the_refusal {
            assert_eq!(ended, Err(CANCELLED.to_owned()), "{told}");
        } else {
            assert_eq!(ended, Ok(false), "{told}: the cancel ended it");
        }
        turn(Automatic);
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(process.async_handle.duty_rx.borrow().task, None, "{told}");
        runtime.block_on(process.shutdown()).unwrap();
    }
}

/// A path the robot's own emergency stop ended says so: named as dropped, the
/// fleet would count it as the robot failing its work when it hears of it late.
#[test]
fn a_path_ended_by_the_robots_own_emergency_stop_names_it() {
    use crate::fleet_link::tests::{Offer as _, ready, row, through_doors};
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _inside = runtime.enter();
    let (process, _) = process_and_link(Uuid::new_v4(), None, |_| {});
    runtime
        .block_on(process.send_command(ControlCommand::Initialize))
        .unwrap();
    started(&runtime, &process);
    let on = row("f1");
    let mut link = ready(&on);
    let run = match link.offer(&through_doors(&["B", "C"], &[], &on.0)) {
        crate::fleet_link::Dispatch::Take(job) => job.run,
        other => panic!("expected the task taken, got {other:?}"),
    };
    let link = Mutex::new(link);
    let feed = feed_of(&process, Keeps::default());
    let events = feed.events.resubscribe();
    let path = Uuid::new_v4();
    let mut duty = process.async_handle.duty_rx.clone();

    let ended = runtime.block_on(async {
        process
            .send_command(ControlCommand::StartNavigation {
                task_id: path,
                waypoints: vec![probe_robot::types::Waypoint::new(100.0, 0.0)],
                released: None,
            })
            .await
            .unwrap();
        let mut unsettled = None;
        let watched = super::watch_path(&link, &feed.duty, events, run, path, None, &mut unsettled);
        let stop = async {
            duty.wait_for(|d| d.task == Some(path)).await.unwrap();
            // The watcher sees the path taken up before it goes.
            tokio::time::sleep(Duration::from_millis(100)).await;
            process
                .send_command(ControlCommand::EmergencyStop)
                .await
                .unwrap();
        };
        let both = async { tokio::join!(watched, stop).0 };
        tokio::time::timeout(Duration::from_secs(10), both).await
    });
    match ended.expect("the path ends") {
        Err(error) => assert_eq!(error, probe_fleet_interface::EMERGENCY_STOP),
        Ok(_) => panic!("a stopped path did not complete"),
    }
    runtime.block_on(process.shutdown()).unwrap();
}

/// What a robot model sets of how the robot is judged reaches the loops of the running
/// robot, from the link by the look it takes for changes.
#[test]
fn the_robots_loops_judge_it_by_what_its_model_sets() {
    use probe_runtime::config::ModelConfig;
    use probe_runtime::model_settings::Fitted;

    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _inside = runtime.enter();
    let (mut process, _) = process_and_link(Uuid::new_v4(), None, |_| {});
    let file = ModelConfig::from_toml_str(
        "[robot]\nname = \"r\"\n[self_test]\nbrake = \"none\"\nbrake_release_test = false\n\
         main_contactor = \"none\"\nlocalization_motion = \"none\"\n",
    )
    .unwrap();
    let looks = Duration::from_mins(3);
    let model = crate::fleet_link::ModelInForce::new(
        file,
        Fitted { charge_aux: false },
        crate::fleet_link::FirstPose {
            now: looks,
            algorithm: looks,
        },
    );
    let mut link =
        crate::fleet_link::tests::ready(&crate::fleet_link::tests::row("f1")).with_model(model);
    let settings = probe_fleet_interface::RobotSettings {
        model: serde_json::from_value(serde_json::json!({
            "braking": { "without_regen": true },
            "alarms": { "codes": [{ "code": "IMU_COMM_LOSS", "grade": "Danger" }] },
        }))
        .unwrap(),
        ..Default::default()
    };
    link.restore_settings(&crate::kept_settings::KeptSettings {
        settings: Some(probe_fleet_interface_conduit::settings_to_pb(&settings)),
        ..Default::default()
    });
    let mut feed = feed_of(&process, Keeps::default());
    feed.judge = process.take_judge().map(Mutex::new);
    let seat = seat_on(link, feed);
    let judged = process.async_handle.sender().judged();
    let code = probe_robot::alarm::codes::IMU_COMM_LOSS;
    assert_eq!(judged.now(), probe_runtime::JudgedBy::default());
    runtime.block_on(seat.look());
    let by = judged.now();
    assert!(by.brakes_without_regen);
    assert_eq!(by.alarm_table.grade(code), probe_robot::AlarmGrade::Danger);
    runtime.block_on(process.shutdown()).unwrap();
}

/// A payload taken aboard, and one set down, reach the disk by the look the link takes for
/// changes, with no word from the fleet in between: a robot whose power goes then docks by
/// what it took the payload in by.
#[test]
fn a_payload_taken_aboard_or_set_down_is_kept_with_the_settings() {
    use crate::fleet_link::{FirstPose, ModelInForce};
    use crate::kept_settings::{KeptSettings, SettingsFile, SettingsKeeper};
    use probe_runtime::config::ModelConfig;
    use probe_runtime::model_settings::Fitted;

    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _inside = runtime.enter();
    let (process, _) = process_and_link(Uuid::new_v4(), None, |_| {});
    let on_a_model = || {
        let file = ModelConfig::from_toml_str(
            "[robot]\nname = \"r\"\n[self_test]\nbrake = \"none\"\nbrake_release_test = false\n\
             main_contactor = \"none\"\nlocalization_motion = \"none\"\n",
        )
        .unwrap();
        let looks = Duration::from_mins(3);
        let first_pose = FirstPose {
            now: looks,
            algorithm: looks,
        };
        crate::fleet_link::tests::ready(&crate::fleet_link::tests::row("f1")).with_model(
            ModelInForce::new(file, Fitted { charge_aux: false }, first_pose),
        )
    };
    let creeps = |mmps: u32| KeptSettings {
        model: "r".to_owned(),
        settings: Some(probe_fleet_interface_conduit::settings_to_pb(
            &probe_fleet_interface::RobotSettings {
                model: serde_json::from_value(serde_json::json!({
                    "precise_drive": { "creep_mmps": mmps },
                }))
                .unwrap(),
                ..Default::default()
            },
        )),
        ..Default::default()
    };
    let dir = std::env::temp_dir().join(format!("probe-kept-load-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = SettingsFile::in_dir(&dir);
    let mut link = on_a_model();
    link.restore_settings(&creeps(60));
    let mut feed = feed_of(&process, Keeps::default());
    let keeper = Arc::new(SettingsKeeper::start(file.clone(), None, |_| {}));
    feed.kept_settings = Some(Arc::clone(&keeper));
    let seat = seat_on(link, feed);

    // How a robot started from the disk now creeps, mm/s, once it is set to 70.
    let restarted_creeps = || {
        runtime.block_on(seat.look());
        assert!(runtime.block_on(keeper.flush(Duration::from_secs(10))));
        let mut again = on_a_model();
        again.restore_settings(&file.load("r").unwrap().expect("kept"));
        let faster = creeps(70).settings.unwrap();
        again.take_settings(&faster, "", &mut crate::fleet_link::Orders::default());
        (again.docking_of(None).tuning.creep_mps * 1e3).round()
    };
    let is = |a: f64, b: f64| (a - b).abs() < 1e-9;
    assert!(is(restarted_creeps(), 70.0), "nothing aboard");
    seat.link().transfer_begins(None);
    assert!(is(restarted_creeps(), 60.0), "one may be aboard");
    seat.link()
        .transferred(None, crate::fleet_link::TransferDirection::Deliver);
    assert!(is(restarted_creeps(), 70.0), "set down");
    std::fs::remove_dir_all(&dir).unwrap();
    runtime.block_on(process.shutdown()).unwrap();
}

/// The alarms of a transfer name the slot it is for, and those of the next on a robot that
/// carries one payload no slot of before.
#[test]
fn the_alarms_of_a_transfer_name_its_slot() {
    use probe_robot::alarm::codes;
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _inside = runtime.enter();
    let (process, link) = process_and_link(Uuid::new_v4(), None, |_| {});
    let seat = seat_of(link, &process);
    let named = |code| seat.feed.alarm_params.of(code).get("slot").cloned();
    for slot in [Some("left"), Some("right"), None] {
        seat.alarms_name(slot);
        for code in [
            codes::TRANSFER_LOAD_MISMATCH,
            codes::PIO_HALTED_IN_DOCK,
            codes::LIFT_HEIGHT_NOT_REACHED,
        ] {
            assert_eq!(named(code).as_deref(), slot);
        }
    }
    runtime.block_on(process.shutdown()).unwrap();
}

/// A seat on `link` and `process`, its client never connected.
fn seat_of(link: Link, process: &RobotProcess) -> Arc<Seat> {
    seat_on(link, feed_of(process, Keeps::default()))
}

/// A seat on `link` and `feed`, its client never connected.
fn seat_on(link: Link, feed: RobotFeed) -> Arc<Seat> {
    let (client, _eventloop) =
        rumqttc::AsyncClient::new(rumqttc::MqttOptions::new("seat", "127.0.0.1", 1), 32);
    let (_up, up_seen) = tokio::sync::watch::channel(false);
    Arc::new(Seat {
        boot_id: link.boot.id.to_string(),
        link: Mutex::new(link),
        client,
        feed,
        tls: None,
        alarms: Mutex::new(FrameAlarms::default()),
        counters_sent: Mutex::new(None),
        settings_sent: Mutex::new(None),
        announced_chain: Mutex::new(String::new()),
        announced_drive: Mutex::new(None),
        introduced: std::sync::atomic::AtomicBool::new(false),
        announcing: tokio::sync::Mutex::new(()),
        last_sent: Mutex::new(None),
        up: up_seen,
        closing: std::sync::atomic::AtomicBool::new(false),
        order: tokio::sync::Mutex::new(()),
    })
}

/// Waits, at most `within`, until the safety loop holds the robot in an
/// emergency stop. Returns whether it did.
fn braked_within(
    runtime: &tokio::runtime::Runtime,
    process: &RobotProcess,
    within: Duration,
) -> bool {
    let mut duty = process.async_handle.duty_rx.clone();
    runtime.block_on(async {
        tokio::time::timeout(
            within,
            duty.wait_for(|d| d.fault == probe_robot::RobotFaultState::EmergencyStop),
        )
        .await
        .is_ok_and(|seen| seen.is_ok())
    })
}

/// The fleet's emergency stop brakes the robot as the link receives it, though
/// its handler waits on the order lock, as it does behind a path past a door
/// whose start waits for room in the command queue.
#[test]
fn the_fleets_emergency_stop_brakes_as_received_while_its_handler_waits_its_turn() {
    use crate::fleet_link::tests::{interrupt, ready, row, task};
    use prost::Message as _;
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _inside = runtime.enter();
    let (process, _) = process_and_link(Uuid::new_v4(), None, |_| {});
    runtime
        .block_on(process.send_command(ControlCommand::Initialize))
        .unwrap();
    started(&runtime, &process);
    let link = ready(&row("f1"));
    let robot = link.robot_id();
    let seat = seat_of(link, &process);

    let held = runtime.block_on(seat.order.lock());
    let stop = interrupt(pb::InterruptKind::EmergencyStop, &task(1)).encode_to_vec();
    seat.stop_on_receipt(&Topics::of(robot), &interrupt_topic(robot), &stop);
    let handling = runtime.spawn({
        let seat = Arc::clone(&seat);
        async move { seat.on_interrupt(&stop).await }
    });
    assert!(
        braked_within(&runtime, &process, Duration::from_secs(2)),
        "the stop brakes the robot as received"
    );
    assert!(!handling.is_finished(), "its handler still waits its turn");
    drop(held);
    runtime.block_on(handling).unwrap();
    runtime.block_on(process.shutdown()).unwrap();
}

/// A handover's emergency stop brakes the robot as the link receives it when
/// the handover is for this boot, and one for another boot does not.
#[test]
fn a_handovers_emergency_stop_brakes_as_received_for_this_boot_only() {
    use crate::fleet_link::tests::{ready, row};
    use prost::Message as _;
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _inside = runtime.enter();
    let (process, _) = process_and_link(Uuid::new_v4(), None, |_| {});
    runtime
        .block_on(process.send_command(ControlCommand::Initialize))
        .unwrap();
    started(&runtime, &process);
    let link = ready(&row("f1"));
    let robot = link.robot_id();
    let this_boot = link.boot.id;
    let seat = seat_of(link, &process);
    let handover = |boot: Uuid| {
        pb::InitRobot {
            robot_id: robot.to_string(),
            boot_id: boot.to_string(),
            fleet_epoch: "e2".into(),
            emergency_stop: true,
            ..pb::InitRobot::default()
        }
        .encode_to_vec()
    };
    let topics = Topics::of(robot);

    seat.stop_on_receipt(&topics, &init_topic(robot), &handover(Uuid::new_v4()));
    assert!(
        !braked_within(&runtime, &process, Duration::from_millis(500)),
        "a handover for another boot stops nothing"
    );
    seat.stop_on_receipt(&topics, &init_topic(robot), &handover(this_boot));
    assert!(
        braked_within(&runtime, &process, Duration::from_secs(2)),
        "a handover for this boot brakes the robot as received"
    );
    runtime.block_on(process.shutdown()).unwrap();
}

/// A handover's emergency stop for this boot brakes the robot as received though
/// the link is held meanwhile, as it is while a layout fetched is kept: what
/// tells this boot's handover from another's is read without waiting on it.
#[test]
fn a_handovers_emergency_stop_brakes_while_the_link_is_held() {
    use crate::fleet_link::tests::{ready, row};
    use prost::Message as _;
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _inside = runtime.enter();
    let (process, _) = process_and_link(Uuid::new_v4(), None, |_| {});
    runtime
        .block_on(process.send_command(ControlCommand::Initialize))
        .unwrap();
    started(&runtime, &process);
    let link = ready(&row("f1"));
    let robot = link.robot_id();
    let handover = pb::InitRobot {
        robot_id: robot.to_string(),
        boot_id: link.boot.id.to_string(),
        fleet_epoch: "e2".into(),
        emergency_stop: true,
        ..pb::InitRobot::default()
    }
    .encode_to_vec();
    let seat = seat_of(link, &process);
    let topics = Topics::of(robot);

    let held = seat.link();
    let receiving = std::thread::spawn({
        let seat = Arc::clone(&seat);
        move || seat.stop_on_receipt(&topics, &init_topic(robot), &handover)
    });
    let braked = braked_within(&runtime, &process, Duration::from_secs(2));
    drop(held);
    receiving.join().unwrap();
    assert!(braked, "the stop brakes the robot while the link is held");
    runtime.block_on(process.shutdown()).unwrap();
}

/// A stop asked for just after the runtime finished a task's path, before the
/// task's worker read that end, waits until the worker has kept the task as done:
/// the next start reports it done, not lost.
#[test]
fn a_stop_waits_for_the_end_of_a_path_the_worker_has_yet_to_read_and_keeps_it() {
    use crate::kept_frontier::{FrontierFile, take_back};
    use prost::Message as _;
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _inside = runtime.enter();
    let on = layout(2.0);
    let dir = std::env::temp_dir().join(format!("probe-kept-work-unread-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = FrontierFile::in_dir(&dir);
    let (process, mut link) = process_and_link(Uuid::new_v4(), Some(&on), |_| {});
    let mut feed = feed_of(&process, Keeps::default());
    let keeper = Arc::new(take_back(file.clone(), &mut link, |_| {}));
    feed.kept = Some(Arc::clone(&keeper));
    let seat = seat_on(link, feed);
    runtime
        .block_on(process.send_command(ControlCommand::Initialize))
        .unwrap();
    started(&runtime, &process);

    let task = Uuid::new_v4();
    let dispatch = pb::DispatchRequest {
        task_id: task.to_string(),
        task_type: "navigate".into(),
        mission_id: Uuid::new_v4().to_string(),
        attempt: 1,
        route: vec!["A".into(), "B".into()],
        layout: Some(pb::LayoutRef {
            map: on.0.map.clone(),
            hash: on.0.hash.clone(),
        }),
        ..pb::DispatchRequest::default()
    }
    .encode_to_vec();
    let mut events = process.async_handle.subscribe_events();
    // The task's worker is spawned on a runtime of its own, which runs only while
    // the test drives it: until then the worker reads nothing.
    let worker = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    worker.block_on(seat.on_dispatch(&dispatch));
    runtime
        .block_on(async {
            tokio::time::timeout(Duration::from_secs(30), async {
                loop {
                    if let Ok(probe_robot::runtime::RuntimeEvent::NavigationCompleted { .. }) =
                        events.recv().await
                    {
                        return;
                    }
                }
            })
            .await
        })
        .expect("the runtime finishes the path");

    let stopping = runtime.spawn({
        let keeper = Arc::clone(&keeper);
        async move {
            process.shutdown().await.unwrap();
            keeper.flush(Duration::from_secs(20)).await
        }
    });
    std::thread::sleep(Duration::from_millis(500));
    assert!(
        !stopping.is_finished(),
        "the stop waits for the worker to read the path's end"
    );
    worker
        .block_on(tokio::time::timeout(Duration::from_secs(30), async {
            while !stopping.is_finished() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        }))
        .expect("the stop ends once the worker runs");
    assert!(
        runtime.block_on(stopping).unwrap(),
        "the newest record is on disk"
    );
    let kept = file.load().unwrap().expect("a record kept");
    assert_eq!(
        kept.completed_tasks,
        vec![task.to_string()],
        "the task is kept as done"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A task the robot finished reaches the fleet from the first frame of its next
/// start, a new boot on a broker that holds nothing of the first: the robot keeps
/// it on its disk.
#[test]
fn a_task_finished_before_a_stop_is_reported_from_the_first_frame_of_the_next_start() {
    use crate::kept_frontier::{FrontierFile, take_back};
    let robot_id = Uuid::new_v4();
    let on = layout(2.0);
    let dir = std::env::temp_dir().join(format!("probe-kept-work-restart-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = FrontierFile::in_dir(&dir);
    let start = |runtime: &tokio::runtime::Runtime, port: u16| {
        let inside = runtime.enter();
        let (process, mut link) = process_and_link(robot_id, Some(&on), |_| {});
        let mut feed = feed_of(&process, Keeps::default());
        feed.kept = Some(Arc::new(take_back(file.clone(), &mut link, |_| {})));
        spawn(
            link,
            feed,
            Brokers {
                addrs: vec![("127.0.0.1".to_owned(), port)],
                tls: None,
            },
        )
        .unwrap();
        drop(inside);
        runtime
            .block_on(process.send_command(ControlCommand::Initialize))
            .unwrap();
        process
    };
    let task = Uuid::new_v4();

    let before = tokio::runtime::Runtime::new().unwrap();
    let port = broker();
    let process = start(&before, port);
    let mut fleet =
        MqttConduitAdapter::connect("127.0.0.1".to_owned(), port, robot_id, Capabilities::new())
            .unwrap();
    let states = fleet.subscribe_state();
    fleet
        .subscribe_announce()
        .unwrap()
        .recv_timeout(Duration::from_secs(10))
        .expect("the robot's announcement");
    started(&before, &process);
    let planned = LayoutRef {
        map: on.0.map.clone(),
        hash: on.0.hash.clone(),
    };
    let near = TaskSpec::new(task, "navigate").with_route(vec!["A".into(), "B".into()], planned);
    assert_eq!(fleet.dispatch(&near).unwrap(), AdapterAck::Accepted);
    await_state(&states, "with the task done", |s| {
        s.completed_tasks.contains(&task)
    });
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while !file
        .load()
        .unwrap()
        .is_some_and(|kept| kept.completed_tasks.contains(&task.to_string()))
    {
        assert!(
            std::time::Instant::now() < deadline,
            "the finished task is kept"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    before.block_on(process.shutdown()).unwrap();
    drop(fleet);
    drop(before);

    let after = tokio::runtime::Runtime::new().unwrap();
    let port = broker();
    let process = start(&after, port);
    let fleet =
        MqttConduitAdapter::connect("127.0.0.1".to_owned(), port, robot_id, Capabilities::new())
            .unwrap();
    let first = fleet
        .subscribe_state()
        .recv_timeout(Duration::from_secs(10))
        .expect("a frame of the next start");
    assert_eq!(
        (first.executing_task, first.completed_tasks),
        (None, vec![task]),
        "the finished task, and no task the robot is on"
    );
    after.block_on(process.shutdown()).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A change goes out on the next look for one, not with the next heartbeat, as
/// long as the fleet has not heard it: a frame that found the request queue full;
/// the first frame after the link was found off its broker, though nothing in it
/// changed, as the broker it is back on has heard nothing yet; an alarm lowered
/// after it stood across a frame, whose cycles standing are no raise; and an alarm
/// a frame sent at once reported, as the look compares with the last frame that
/// went out, not with the one it sent itself.
#[test]
fn a_change_the_fleet_has_not_heard_goes_out_on_the_next_look() {
    let (runtime, robot_id, process, seat, mut eventloop) = queued_robot(1);
    let mut published = || published_frames(&mut eventloop, robot_id);
    let has = |frame: &pb::RobotState| frame.alarms.iter().any(|a| a.code == "HOST_MEMORY_DANGER");
    let control = process.async_handle.sender();
    let standing = |wanted: bool| memory_alarm_standing(&process, wanted);
    let fill = || {
        seat.client
            .try_publish("filler", rumqttc::QoS::AtMostOnce, false, Vec::<u8>::new())
            .unwrap();
    };

    fill();
    seat.report_change();
    assert!(published().is_empty(), "the queue was full");
    seat.report_change();
    assert_eq!(published().len(), 1, "the next look, with room, sends it");

    seat.link_dropped(Instant::now());
    fill();
    seat.report();
    assert!(
        published().is_empty(),
        "the first frame after the drop found it full"
    );
    seat.report_change();
    assert_eq!(
        published().len(),
        1,
        "the next look sends what the broker has not heard"
    );

    control.set_host_memory(Some(probe_robot::AlarmGrade::Danger));
    standing(true);
    seat.report_change();
    assert!(
        published().iter().any(has),
        "the frame that reports it raised"
    );
    // Safety cycles go by with it standing, and a look finds nothing new.
    std::thread::sleep(Duration::from_millis(200));
    seat.report_change();
    assert!(published().is_empty(), "nothing new while it stands");
    control.set_host_memory(None);
    standing(false);
    seat.report_change();
    let down = published();
    assert!(
        !down.is_empty() && !down.iter().any(has),
        "reported down, frames: {}",
        down.len()
    );

    control.set_host_memory(Some(probe_robot::AlarmGrade::Danger));
    standing(true);
    seat.report();
    assert!(
        published().iter().any(has),
        "the frame sent at once, with it"
    );
    control.set_host_memory(None);
    standing(false);
    seat.report_change();
    let down = published();
    assert!(
        !down.is_empty() && !down.iter().any(has),
        "reported down, frames: {}",
        down.len()
    );
    runtime.block_on(process.shutdown()).unwrap();
}

/// A robot of its own, started up, and a seat on it whose queue holds `room`
/// requests (see [`queued_seat`]), with the runtime they run in.
fn queued_robot(
    room: usize,
) -> (
    tokio::runtime::Runtime,
    Uuid,
    RobotProcess,
    Arc<Seat>,
    rumqttc::EventLoop,
) {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let robot_id = Uuid::new_v4();
    let (process, link) = {
        let _inside = runtime.enter();
        process_and_link(robot_id, None, |_| {})
    };
    runtime
        .block_on(process.send_command(ControlCommand::Initialize))
        .unwrap();
    started(&runtime, &process);
    let (seat, eventloop) = queued_seat(link, &process, room);
    (runtime, robot_id, process, seat, eventloop)
}

/// Waits until the safety loop, the control loop and the bridge all have the host
/// memory alarm standing as `wanted`.
fn memory_alarm_standing(process: &RobotProcess, wanted: bool) {
    use probe_robot::alarm::codes::HOST_MEMORY_DANGER;
    let control = process.async_handle.sender();
    let deadline = Instant::now() + Duration::from_secs(10);
    while process
        .async_handle
        .alarms_rx
        .borrow()
        .contains(HOST_MEMORY_DANGER)
        != wanted
        || control.standing_now().contains(HOST_MEMORY_DANGER) != wanted
    {
        assert!(Instant::now() <= deadline, "the alarm never stood {wanted}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A seat on `link` and `process` that takes itself to be on the broker, whose
/// client never connects: its queue holds `room` requests and is drained only by
/// [`published_frames`].
fn queued_seat(link: Link, process: &RobotProcess, room: usize) -> (Arc<Seat>, rumqttc::EventLoop) {
    queued_seat_on(link, feed_of(process, Keeps::default()), room)
}

/// As [`queued_seat`], on `feed`.
fn queued_seat_on(link: Link, feed: RobotFeed, room: usize) -> (Arc<Seat>, rumqttc::EventLoop) {
    let (client, eventloop) =
        rumqttc::AsyncClient::new(rumqttc::MqttOptions::new("seat", "127.0.0.1", 1), room);
    let (_up, up_seen) = tokio::sync::watch::channel(true);
    let seat = Arc::new(Seat {
        boot_id: link.boot.id.to_string(),
        link: Mutex::new(link),
        client,
        feed,
        tls: None,
        alarms: Mutex::new(FrameAlarms::default()),
        counters_sent: Mutex::new(None),
        settings_sent: Mutex::new(None),
        announced_chain: Mutex::new(String::new()),
        announced_drive: Mutex::new(None),
        introduced: std::sync::atomic::AtomicBool::new(false),
        announcing: tokio::sync::Mutex::new(()),
        last_sent: Mutex::new(None),
        up: up_seen,
        closing: std::sync::atomic::AtomicBool::new(false),
        order: tokio::sync::Mutex::new(()),
    });
    (seat, eventloop)
}

/// Takes what waits on `eventloop`'s queue off it, leaving room, and returns the
/// state frames of `robot` among it.
fn published_frames(eventloop: &mut rumqttc::EventLoop, robot: Uuid) -> Vec<pb::RobotState> {
    use prost::Message as _;
    let topic = super::state_topic(robot);
    eventloop.clean();
    eventloop
        .pending
        .drain(..)
        .filter_map(|request| match request {
            rumqttc::Request::Publish(p) if p.topic == topic => {
                Some(pb::RobotState::decode(p.payload.as_ref()).unwrap())
            }
            _ => None,
        })
        .collect()
}

/// A system reset the robot refuses reaches the fleet on the next frame and on no
/// frame after, a drop of the link included; from a reset it takes, every frame
/// says the robot is ending for it.
#[test]
fn a_refused_system_reset_goes_out_once_and_a_taken_one_on_every_frame() {
    use probe_robot::runtime::RuntimeEvent;
    use probe_robot::system_reset::SystemResetRefusal;
    let (runtime, robot_id, process, seat, mut eventloop) = queued_robot(64);
    let mut published = || published_frames(&mut eventloop, robot_id);
    let refusals = |frames: &[pb::RobotState]| -> Vec<(u32, pb::SystemResetRefusalReason)> {
        frames
            .iter()
            .flat_map(|frame| &frame.system_reset_refusals)
            .map(|refusal| (refusal.seq, refusal.reason()))
            .collect()
    };
    let refused = [(
        1,
        pb::SystemResetRefusalReason::AutomaticWithNothingToRecover,
    )];

    seat.heard(&RuntimeEvent::SystemResetRefused {
        reason: SystemResetRefusal::AutomaticWithNothingToRecover,
    });
    seat.report_change();
    assert_eq!(refusals(&published()), refused, "the next look sends it");
    seat.report();
    assert!(refusals(&published()).is_empty(), "on no frame after");

    seat.link_dropped(Instant::now());
    seat.report();
    assert!(refusals(&published()).is_empty(), "nor after a drop");

    seat.feed
        .ending_for_system_reset
        .store(true, std::sync::atomic::Ordering::Release);
    seat.report_change();
    seat.report();
    let ending = published();
    assert_eq!(
        ending.len(),
        2,
        "the look sends the change, the beat one more"
    );
    assert!(ending.iter().all(|frame| frame.ending_for_system_reset));
    runtime.block_on(process.shutdown()).unwrap();
}

/// On a broker, a robot ending for a system reset says so on its frames, and the
/// fleet hears it.
#[test]
fn a_robot_ending_for_a_system_reset_says_so_to_the_fleet() {
    let port = broker();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let robot_id = Uuid::new_v4();
    let (process, link) = {
        let _inside = runtime.enter();
        process_and_link(robot_id, None, |_| {})
    };
    let feed = feed_of(&process, Keeps::default());
    let ending = Arc::clone(&feed.ending_for_system_reset);
    {
        let _inside = runtime.enter();
        spawn(
            link,
            feed,
            Brokers {
                addrs: vec![("127.0.0.1".to_owned(), port)],
                tls: None,
            },
        )
        .unwrap();
    }
    let fleet =
        MqttConduitAdapter::connect("127.0.0.1".to_owned(), port, robot_id, Capabilities::new())
            .unwrap();
    let states = fleet.subscribe_state();
    fleet
        .subscribe_announce()
        .unwrap()
        .recv_timeout(Duration::from_secs(10))
        .expect("the robot's announcement");
    runtime
        .block_on(process.send_command(ControlCommand::Initialize))
        .unwrap();
    started(&runtime, &process);

    ending.store(true, std::sync::atomic::Ordering::Release);
    await_state(&states, "saying the robot ends", |s| {
        s.ending_for_system_reset
    });
    runtime.block_on(process.shutdown()).unwrap();
}

/// A client of the broker on `port` that publishes as the fleet would.
fn fleet_client(runtime: &tokio::runtime::Runtime, port: u16) -> rumqttc::AsyncClient {
    let (client, mut eventloop) = rumqttc::AsyncClient::new(
        rumqttc::MqttOptions::new(format!("fleet-{}", Uuid::new_v4()), "127.0.0.1", port),
        32,
    );
    runtime.spawn(async move {
        loop {
            if eventloop.poll().await.is_err() {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
    });
    client
}

/// A writer that commits `book` every `commit` and reports it to `store` as
/// `robot_id` on the computer of hardware value `host_id`, started on `runtime`.
fn reporting_writer(
    runtime: &tokio::runtime::Runtime,
    store: Arc<dyn probe_recording::MaintenanceStore>,
    book: &Arc<CounterBook>,
    robot_id: Uuid,
    host_id: &str,
    commit: Duration,
) -> crate::counters::CounterWriterHandle {
    let _inside = runtime.enter();
    crate::counters::spawn_reporting(
        store,
        Arc::clone(book),
        (
            commit,
            Some(crate::counters::Reporting {
                robot_id,
                host_id: host_id.to_owned(),
                every: Duration::from_hours(1),
            }),
        ),
        |_| {},
        || {},
    )
}

/// Sends the robot `command` as the fleet does and waits for the reply to it on
/// what `hearing` hears.
fn ask_counters(
    runtime: &tokio::runtime::Runtime,
    fleet: &rumqttc::AsyncClient,
    hearing: &mpsc::Receiver<(String, Vec<u8>)>,
    robot_id: Uuid,
    command: Option<pb::counters_command::Command>,
) -> pb::CountersReply {
    let request_id = send_counters(runtime, fleet, robot_id, command);
    counters_reply(hearing, robot_id, &request_id)
}

/// Sends the robot `command` for the controller `to` announced itself as, as the
/// fleet does, and waits for the reply to it on what `hearing` hears.
fn ask_counters_to(
    runtime: &tokio::runtime::Runtime,
    fleet: &rumqttc::AsyncClient,
    hearing: &mpsc::Receiver<(String, Vec<u8>)>,
    to: &pb::RobotAnnounce,
    command: Option<pb::counters_command::Command>,
) -> pb::CountersReply {
    use prost::Message as _;
    let robot_id = Uuid::parse_str(&to.robot_id).unwrap();
    let request_id = Uuid::new_v4().to_string();
    let msg = pb::CountersCommand {
        request_id: request_id.clone(),
        command,
        for_chain_id: to.counters_chain_id.clone(),
        for_host_id: to.host_id.clone(),
    };
    runtime
        .block_on(fleet.publish(
            probe_fleet_interface_conduit::counters_cmd_topic(robot_id),
            rumqttc::QoS::AtLeastOnce,
            false,
            msg.encode_to_vec(),
        ))
        .unwrap();
    counters_reply(hearing, robot_id, &request_id)
}

/// Sends the robot `command` as the fleet does and returns its request id.
fn send_counters(
    runtime: &tokio::runtime::Runtime,
    fleet: &rumqttc::AsyncClient,
    robot_id: Uuid,
    command: Option<pb::counters_command::Command>,
) -> String {
    let request_id = Uuid::new_v4().to_string();
    send_counters_as(runtime, fleet, robot_id, &request_id, command);
    request_id
}

/// Sends the robot `command` as the fleet does, as `request_id`.
fn send_counters_as(
    runtime: &tokio::runtime::Runtime,
    fleet: &rumqttc::AsyncClient,
    robot_id: Uuid,
    request_id: &str,
    command: Option<pb::counters_command::Command>,
) {
    use prost::Message as _;
    let msg = pb::CountersCommand {
        request_id: request_id.to_owned(),
        command,
        ..Default::default()
    };
    runtime
        .block_on(fleet.publish(
            probe_fleet_interface_conduit::counters_cmd_topic(robot_id),
            rumqttc::QoS::AtLeastOnce,
            false,
            msg.encode_to_vec(),
        ))
        .unwrap();
}

/// The reply to the counters command `request_id`, as `hearing` hears it.
fn counters_reply(
    hearing: &mpsc::Receiver<(String, Vec<u8>)>,
    robot_id: Uuid,
    request_id: &str,
) -> pb::CountersReply {
    use prost::Message as _;
    let reply_topic = probe_fleet_interface_conduit::counters_reply_topic(robot_id);
    // The reply is a message the broker delivers, which no robot time measures:
    // a wall clock bounds a reply that never comes.
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let (topic, payload) = hearing
            .recv_timeout(left)
            .unwrap_or_else(|_| panic!("no reply to counters command {request_id}"));
        if topic != reply_topic {
            continue;
        }
        let reply = pb::CountersReply::decode(payload.as_slice()).unwrap();
        if reply.request_id == request_id {
            return reply;
        }
    }
}

fn chain_after(seq: u64, limit: u32) -> pb::counters_command::Command {
    pb::counters_command::Command::ChainAfter(pb::ChainAfter { seq, limit })
}

/// The software features the robot's retained announcement names.
fn announced_features(hearing: &mpsc::Receiver<(String, Vec<u8>)>, robot_id: Uuid) -> Vec<String> {
    announced(hearing, robot_id).software_features
}

/// The next announcement of the robot `hearing` hears.
fn announced(hearing: &mpsc::Receiver<(String, Vec<u8>)>, robot_id: Uuid) -> pb::RobotAnnounce {
    use prost::Message as _;
    let announce = probe_fleet_interface_conduit::announce_topic(robot_id);
    // A wall clock bound on an announcement that never comes, as for a reply.
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let (topic, payload) = hearing
            .recv_timeout(left)
            .expect("the robot announced itself");
        if topic == announce {
            return pb::RobotAnnounce::decode(payload.as_slice()).unwrap();
        }
    }
}

/// A robot that keeps its counters' report chain says so in its announcement and
/// hands the rows after a number it is asked for, oldest first and as stored,
/// holding back past the asked limit; a command it does not know it answers as
/// unsupported. It carries out a part replacement and a baseline over the link,
/// answering with the rows they made, and refuses a part it does not count.
/// See ADR-091.
#[test]
fn a_robot_keeping_a_report_chain_answers_for_a_gap_in_it() {
    let port = broker();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let robot_id = Uuid::new_v4();
    let dir = std::env::temp_dir().join(format!("probe-counters-gap-{robot_id}"));
    std::fs::create_dir_all(&dir).unwrap();
    let store = probe_maintenance_sqlite::SqliteStore::open(dir.join("robot.sqlite")).unwrap();
    let book = Arc::new(CounterBook::default());
    let writer = reporting_writer(
        &runtime,
        Arc::new(store.clone()),
        &book,
        robot_id,
        LINK_HOST,
        Duration::from_millis(100),
    );
    for n in 1..=3 {
        book.add(items::SERVER_STARTS, 1.0);
        // The writer commits on a timer of its own, apart from the control loop:
        // a wall clock bounds a row that is never written.
        let deadline = Instant::now() + Duration::from_secs(20);
        while runtime
            .block_on(store.chain_after(0, usize::MAX))
            .unwrap()
            .len()
            < n
        {
            assert!(Instant::now() < deadline, "row {n} was not written");
            book.ask_report();
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    let stored = runtime.block_on(store.chain_after(0, usize::MAX)).unwrap();

    let hearing = overhear(
        &runtime,
        port,
        &[
            &probe_fleet_interface_conduit::announce_topic(robot_id),
            &probe_fleet_interface_conduit::counters_reply_topic(robot_id),
        ],
    );
    let _process = keeping_robot_on(
        &runtime,
        robot_id,
        None,
        port,
        Keeps {
            counters: Some(Arc::clone(&book)),
            ..Keeps::default()
        },
    );
    let announce = announced_keeper(&runtime, &hearing, robot_id, &book);

    let fleet = fleet_client(&runtime, port);
    let reply = ask_counters(
        &runtime,
        &fleet,
        &hearing,
        robot_id,
        Some(chain_after(1, 0)),
    );
    assert_eq!(reply.outcome(), pb::CountersOutcome::Done);
    assert_eq!(reply.rows.iter().map(|r| r.seq).collect::<Vec<_>>(), [2, 3]);
    assert!(!reply.more);
    for (sent, kept) in reply.rows.iter().zip(&stored[1..]) {
        assert_eq!(sent.body, kept.body, "the body as stored");
        assert_eq!(sent.hash, kept.hash.to_vec());
        assert_eq!(sent.kind(), pb::CounterRowKind::Report);
    }

    let reply = ask_counters(
        &runtime,
        &fleet,
        &hearing,
        robot_id,
        Some(chain_after(0, 2)),
    );
    assert_eq!(reply.rows.iter().map(|r| r.seq).collect::<Vec<_>>(), [1, 2]);
    assert!(reply.more, "row 3 held back");

    let reply = ask_counters(&runtime, &fleet, &hearing, robot_id, None);
    assert_eq!(reply.outcome(), pb::CountersOutcome::Unsupported);
    assert!(reply.rows.is_empty());

    writes_over_the_link(&runtime, &fleet, &hearing, &announce, &book);

    runtime.block_on(writer.join());
    let _ = std::fs::remove_dir_all(&dir);
}

/// The hardware value of the computer the robots of these tests report from.
const LINK_HOST: &str = "4c4c4544-0042-3510-8051-b4c04f4e3332";

/// The next announcement of the robot `hearing` hears, found to name the counters
/// commands it carries and the controller that keeps `book`: its chain and the
/// computer it reports from.
fn announced_keeper(
    runtime: &tokio::runtime::Runtime,
    hearing: &mpsc::Receiver<(String, Vec<u8>)>,
    robot_id: Uuid,
    book: &CounterBook,
) -> pb::RobotAnnounce {
    use probe_fleet_interface::handover::features;
    let announce = announced(hearing, robot_id);
    assert_eq!(
        announce.software_features,
        [
            features::COUNTERS_CHAIN_AFTER,
            features::COUNTERS_REPLACE_PART,
            features::COUNTERS_SET_BASELINE,
            features::COUNTERS_RESTORE_TARGET,
        ]
    );
    let own_chain = runtime.block_on(book.chain_id()).unwrap();
    assert_eq!(announce.counters_chain_id, own_chain);
    assert_eq!(announce.host_id, LINK_HOST);
    announce
}

/// Has the robot replace a part it counts, refuse one it does not, and set a
/// baseline, each over the link for the controller it announced itself as `to`:
/// the replacement and the baseline are answered with the one row each made
/// after the chain's first three. A replacement for the same chain on another
/// computer is refused as for another controller, naming this one.
fn writes_over_the_link(
    runtime: &tokio::runtime::Runtime,
    fleet: &rumqttc::AsyncClient,
    hearing: &mpsc::Receiver<(String, Vec<u8>)>,
    to: &pb::RobotAnnounce,
    book: &CounterBook,
) {
    book.count_parts(["brake".to_owned()]);
    let replace = |name: &str| {
        Some(pb::counters_command::Command::ReplacePart(
            pb::ReplacePart {
                name: name.to_owned(),
                serial: Some("B2".into()),
            },
        ))
    };
    let elsewhere = pb::RobotAnnounce {
        host_id: "0f0e0d0c-0b0a-0908-0706-050403020100".to_owned(),
        slots: Vec::new(),
        ..to.clone()
    };
    let reply = ask_counters_to(runtime, fleet, hearing, &elsewhere, replace("brake"));
    assert_eq!(
        reply.outcome(),
        pb::CountersOutcome::WrongController,
        "{}",
        reply.reason
    );
    assert_eq!(
        (reply.chain_id.as_str(), reply.host_id.as_str()),
        (to.counters_chain_id.as_str(), LINK_HOST)
    );
    assert!(reply.rows.is_empty());

    let reply = ask_counters_to(runtime, fleet, hearing, to, replace("brake"));
    assert_eq!(
        reply.outcome(),
        pb::CountersOutcome::Done,
        "{}",
        reply.reason
    );
    let kinds: Vec<_> = reply.rows.iter().map(pb::CounterChainRow::kind).collect();
    assert_eq!(kinds, [pb::CounterRowKind::PartReplaced]);
    assert_eq!(reply.rows[0].seq, 4);

    let reply = ask_counters_to(runtime, fleet, hearing, to, replace("wheel"));
    assert_eq!(reply.outcome(), pb::CountersOutcome::Refused);
    assert!(reply.reason.contains("wheel"), "{}", reply.reason);

    let baseline = Some(pb::counters_command::Command::SetBaseline(
        pb::SetBaseline {},
    ));
    let reply = ask_counters_to(runtime, fleet, hearing, to, baseline);
    assert_eq!(
        reply.outcome(),
        pb::CountersOutcome::Done,
        "{}",
        reply.reason
    );
    let kinds: Vec<_> = reply.rows.iter().map(pb::CounterChainRow::kind).collect();
    assert_eq!(kinds, [pb::CounterRowKind::Baseline]);

    // A copy of its own chain's last row, into a chain that took commands.
    let restore = Some(pb::counters_command::Command::RestoreTo(
        pb::RestoreCountersTo {
            head: Some(reply.rows[0].clone()),
            first_hash: None,
            continue_chain_id: Uuid::new_v4().to_string(),
            copy_chain_id: String::new(),
        },
    ));
    let reply = ask_counters_to(runtime, fleet, hearing, to, restore);
    assert_eq!(
        reply.outcome(),
        pb::CountersOutcome::Refused,
        "{}",
        reply.reason
    );
}

/// A robot that keeps no counters announces no counters feature, and a command
/// that reaches it anyway is answered as unsupported, not left unanswered as if
/// the robot were gone.
#[test]
fn a_robot_keeping_no_counters_says_it_does_not_carry_their_commands() {
    let port = broker();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let robot_id = Uuid::new_v4();
    let hearing = overhear(
        &runtime,
        port,
        &[
            &probe_fleet_interface_conduit::announce_topic(robot_id),
            &probe_fleet_interface_conduit::counters_reply_topic(robot_id),
        ],
    );
    let _process = robot_on(&runtime, robot_id, None, port);
    assert!(announced_features(&hearing, robot_id).is_empty());

    let fleet = fleet_client(&runtime, port);
    let reply = ask_counters(
        &runtime,
        &fleet,
        &hearing,
        robot_id,
        Some(chain_after(0, 0)),
    );
    assert_eq!(reply.outcome(), pb::CountersOutcome::Unsupported);
}

/// A store whose chain reads wait until the test lets them go, as a slow disk would.
#[derive(Debug, Default)]
struct SlowChain {
    go: tokio::sync::Notify,
}

#[async_trait::async_trait]
impl probe_recording::MaintenanceStore for SlowChain {
    async fn upsert(
        &self,
        _: &[probe_recording::MaintenanceRecord],
    ) -> Result<(), probe_recording::MaintenanceError> {
        Ok(())
    }

    async fn chain_after(
        &self,
        _: u64,
        _: usize,
    ) -> Result<Vec<probe_recording::ChainRow>, probe_recording::MaintenanceError> {
        self.go.notified().await;
        Ok(Vec::new())
    }
}

/// A counters command waiting on a slow store holds back none of the fleet's
/// other commands: they go on being answered meanwhile, and it is answered once
/// the store reads.
#[test]
fn a_counters_command_waiting_on_the_store_holds_back_no_other_command() {
    use prost::Message as _;
    let port = broker();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let robot_id = Uuid::new_v4();
    let store = Arc::new(SlowChain::default());
    let book = Arc::new(CounterBook::default());
    let _writer = reporting_writer(
        &runtime,
        Arc::clone(&store) as Arc<dyn probe_recording::MaintenanceStore>,
        &book,
        robot_id,
        "",
        Duration::from_hours(1),
    );
    let interrupt_ack = probe_fleet_interface_conduit::interrupt_ack_topic(robot_id);
    let hearing = overhear(
        &runtime,
        port,
        &[
            &probe_fleet_interface_conduit::announce_topic(robot_id),
            &probe_fleet_interface_conduit::counters_reply_topic(robot_id),
            &interrupt_ack,
        ],
    );
    let _process = keeping_robot_on(
        &runtime,
        robot_id,
        None,
        port,
        Keeps {
            counters: Some(Arc::clone(&book)),
            ..Keeps::default()
        },
    );
    let fleet = fleet_client(&runtime, port);
    // The robot announces itself once it has subscribed: a command sent before
    // would be lost, and the next one would wait on the store for ever.
    announced_features(&hearing, robot_id);

    let slow = send_counters(&runtime, &fleet, robot_id, Some(chain_after(0, 0)));
    // The command reaches the store before the interrupt is sent.
    std::thread::sleep(Duration::from_millis(300));

    let pause = pb::InterruptRequest {
        request_id: Uuid::new_v4().to_string(),
        kind: pb::InterruptKind::Pause.into(),
        ..Default::default()
    };
    runtime
        .block_on(fleet.publish(
            probe_fleet_interface_conduit::interrupt_topic(robot_id),
            rumqttc::QoS::AtLeastOnce,
            false,
            pause.encode_to_vec(),
        ))
        .unwrap();
    // As for a counters reply, a wall clock bounds an answer that never comes.
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let (topic, payload) = hearing
            .recv_timeout(left)
            .expect("the interrupt was answered while the counters command waited");
        if topic == interrupt_ack
            && pb::InterruptAck::decode(payload.as_slice())
                .unwrap()
                .request_id
                == pause.request_id
        {
            break;
        }
    }

    store.go.notify_one();
    let done = counters_reply(&hearing, robot_id, &slow);
    assert_eq!(done.outcome(), pb::CountersOutcome::Done);
}

/// A restore of `robot_id`'s row 40 of another chain, kept elsewhere, going on as
/// `go_on`.
fn restore_from_elsewhere(robot_id: Uuid, go_on: &str) -> pb::counters_command::Command {
    use prost::Message as _;
    use sha2::Digest as _;
    let body = pb::CountersBody {
        seq: 40,
        prev_hash: vec![7; 32],
        robot_id: robot_id.to_string(),
        taken_ms: 1,
        robot: vec![pb::CounterValue {
            item: items::SERVER_STARTS.name.to_owned(),
            value: 5.0,
            unit: "count".to_owned(),
            source: "elsewhere".to_owned(),
        }],
        ..Default::default()
    }
    .encode_to_vec();
    let hash = sha2::Sha256::digest(&body).to_vec();
    pb::counters_command::Command::RestoreTo(pb::RestoreCountersTo {
        head: Some(pb::CounterChainRow {
            seq: 40,
            kind: pb::CounterRowKind::Report.into(),
            body,
            hash,
        }),
        first_hash: Some(vec![1; 32]),
        continue_chain_id: go_on.to_owned(),
        copy_chain_id: String::new(),
    })
}

/// A restore carried out over the link moves the counters store onto the chain
/// the restore named, and the robot announces itself again with it: the fleet
/// holds the controller connected now by the announcement, and a command after
/// the restore names the new chain. See ADR-091.
#[test]
fn a_restore_over_the_link_announces_the_chain_it_goes_on() {
    let port = broker();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let robot_id = Uuid::new_v4();
    let dir = std::env::temp_dir().join(format!("probe-counters-restore-{robot_id}"));
    std::fs::create_dir_all(&dir).unwrap();
    let store = probe_maintenance_sqlite::SqliteStore::open(dir.join("robot.sqlite")).unwrap();
    let book = Arc::new(CounterBook::default());
    book.add(items::SERVER_STARTS, 1.0);
    let writer = reporting_writer(
        &runtime,
        Arc::new(store.clone()),
        &book,
        robot_id,
        LINK_HOST,
        Duration::from_millis(100),
    );
    // The writer commits on a timer of its own: a wall clock bounds a row that
    // is never written.
    let deadline = Instant::now() + Duration::from_secs(20);
    while runtime
        .block_on(store.chain_after(0, usize::MAX))
        .unwrap()
        .is_empty()
    {
        assert!(Instant::now() < deadline, "the first row was not written");
        book.ask_report();
        std::thread::sleep(Duration::from_millis(50));
    }

    let announce_topic = probe_fleet_interface_conduit::announce_topic(robot_id);
    let hearing = overhear(
        &runtime,
        port,
        &[
            &announce_topic,
            &probe_fleet_interface_conduit::counters_reply_topic(robot_id),
        ],
    );
    let _process = keeping_robot_on(
        &runtime,
        robot_id,
        None,
        port,
        Keeps {
            counters: Some(Arc::clone(&book)),
            ..Keeps::default()
        },
    );
    let first = announced_keeper(&runtime, &hearing, robot_id, &book);
    let go_on = Uuid::new_v4().to_string();
    let fleet = fleet_client(&runtime, port);
    let reply = ask_counters_to(
        &runtime,
        &fleet,
        &hearing,
        &first,
        Some(restore_from_elsewhere(robot_id, &go_on)),
    );
    assert_eq!(
        reply.outcome(),
        pb::CountersOutcome::Done,
        "{}",
        reply.reason
    );

    // A watcher that comes now gets the retained announcement, then any after it.
    let watching = overhear(&runtime, port, &[&announce_topic]);
    let deadline = Instant::now() + Duration::from_secs(20);
    let again = loop {
        let heard = announced(&watching, robot_id);
        if heard.counters_chain_id == go_on {
            break heard;
        }
        assert!(Instant::now() < deadline, "no announcement of {go_on}");
    };
    assert_eq!(again.host_id, LINK_HOST);
    assert_eq!(again.boot_id, first.boot_id, "the same boot");

    let baseline = Some(pb::counters_command::Command::SetBaseline(
        pb::SetBaseline {},
    ));
    let late = ask_counters_to(&runtime, &fleet, &hearing, &first, baseline.clone());
    assert_eq!(late.outcome(), pb::CountersOutcome::WrongController);
    let reply = ask_counters_to(&runtime, &fleet, &hearing, &again, baseline);
    assert_eq!(
        reply.outcome(),
        pb::CountersOutcome::Done,
        "{}",
        reply.reason
    );

    runtime.block_on(writer.join());
    let _ = std::fs::remove_dir_all(&dir);
}
