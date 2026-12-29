//! The real `robot-serve` binary, given a robot id and a broker, links to its
//! fleet: the fleet's own conduit adapter hears it announce this boot, reads its
//! state as it is, sees the handover of this boot taken, gives it work, holds it
//! and stops it.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]` functions but
// not the fixture helpers they call, and a panic in setup is this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use probe_fleet_interface::types::{AdapterAck, Capabilities, Interrupt, TaskSpec};
use probe_fleet_interface::{
    FleetInterfacePort, INITIALIZING, InitRobot, NO_HANDOVER, RobotFaultState, RobotSettings,
    RobotSettingsReport, RobotStateUpdated, handover,
};
use probe_fleet_interface_conduit::MqttConduitAdapter;
use uuid::Uuid;

/// Kills the child if a failed assertion leaves it running, and removes its data
/// directory.
struct Robot(Child, std::path::PathBuf);

impl Drop for Robot {
    fn drop(&mut self) {
        let _ = self.0.kill();
        // Windows keeps the files of a killed process open until it has exited.
        let _ = self.0.wait();
        let _ = std::fs::remove_dir_all(&self.1);
    }
}

fn free_port() -> u16 {
    probe_fleet_interface_conduit::test_port::loopback_test_port()
}

#[path = "support/broker.rs"]
mod test_broker;

use test_broker::broker;

#[path = "support/relay.rs"]
mod relay;

use relay::Relay;

fn link_lost(state: &RobotStateUpdated) -> bool {
    state.alarms.iter().any(|a| a.code == "FLEET_LINK_LOST")
}

fn await_state(
    states: &mpsc::Receiver<RobotStateUpdated>,
    robot: &mut Robot,
    what: &str,
    wanted: impl Fn(&RobotStateUpdated) -> bool,
) -> RobotStateUpdated {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        assert!(
            robot.0.try_wait().expect("child").is_none(),
            "robot-serve exited"
        );
        assert!(Instant::now() <= deadline, "no state {what} arrived");
        if let Ok(state) = states.recv_timeout(Duration::from_millis(200))
            && wanted(&state)
        {
            return state;
        }
    }
}

/// Dispatches `task` until the robot takes it, as the fleet offers refused work
/// again: a robot still starting up refuses work as `initializing`.
fn dispatch_once_started(fleet: &mut MqttConduitAdapter, task: &TaskSpec) {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        match fleet.dispatch(task).unwrap() {
            AdapterAck::Accepted => return,
            AdapterAck::Rejected { reason } if reason == INITIALIZING => {
                assert!(Instant::now() <= deadline, "the robot never started up");
                std::thread::sleep(Duration::from_millis(100));
            }
            other => panic!("the robot refused the work: {other:?}"),
        }
    }
}

/// Starts `robot-serve` as robot `robot_id`, linked to the broker at `port`.
fn robot_serve(robot_id: Uuid, port: u16) -> Robot {
    let data = std::env::temp_dir().join(format!("robot-serve-data-{robot_id}"));
    robot_serve_in(robot_id, port, data)
}

/// As [`robot_serve`], keeping its data in `data`.
fn robot_serve_in(robot_id: Uuid, port: u16, data: std::path::PathBuf) -> Robot {
    Robot(
        Command::new(env!("CARGO_BIN_EXE_robot-serve"))
            .env("ROBOT_PEER_ADDR", format!("127.0.0.1:{}", free_port()))
            .env("ROBOT_ID", robot_id.to_string())
            .env("ROBOT_DATA_DIR", &data)
            .env("CONDUIT_BROKER_HOST", "127.0.0.1")
            .env("CONDUIT_BROKER_PORT", port.to_string())
            .env_remove("CONDUIT_BROKER_ADDRS")
            .env_remove("PROBE_TLS_CA")
            .env_remove("PROBE_TLS_CLIENT_CERT")
            .env_remove("PROBE_TLS_CLIENT_KEY")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("start robot-serve"),
        data,
    )
}

/// Hands the robot's announced boot over with nothing to reclaim.
fn hand_over(fleet: &mut MqttConduitAdapter, robot_id: Uuid, boot: &str) {
    hand_over_with(fleet, robot_id, boot, None);
}

/// As [`hand_over`], with the `settings` the fleet sets.
fn hand_over_with(
    fleet: &mut MqttConduitAdapter,
    robot_id: Uuid,
    boot: &str,
    settings: Option<RobotSettings>,
) {
    let _ = fleet.init(&InitRobot {
        robot_id,
        boot_id: boot.to_owned(),
        fleet_epoch: "epoch-1".into(),
        reclaim: Vec::new(),
        layout_current: None,
        layout_next: None,
        emergency_stop: false,
        paused: false,
        fleet_clock_ms: 0,
        not_ready: Vec::new(),
        layout_generation: 0,
        robot_settings_generation: u64::from(settings.is_some()),
        robot_settings_hash: settings
            .as_ref()
            .map(RobotSettings::hash)
            .unwrap_or_default(),
        robot_settings: settings,
    });
}

#[test]
fn a_robot_off_its_broker_for_a_while_raises_its_link_alarm_and_lowers_it_once_back() {
    let port = broker();
    let relay = Relay::to(port);
    let robot_id = Uuid::new_v4();
    let mut robot = robot_serve(robot_id, relay.port);

    let mut fleet =
        MqttConduitAdapter::connect("127.0.0.1".to_owned(), port, robot_id, Capabilities::new())
            .unwrap();
    let states = fleet.subscribe_state();
    let boot = fleet
        .subscribe_announce()
        .expect("a conduit robot announces itself")
        .recv_timeout(Duration::from_secs(30))
        .expect("robot-serve's announcement")
        .boot_id;
    hand_over(&mut fleet, robot_id, &boot);
    await_state(&states, &mut robot, "linked, with no link alarm", |s| {
        s.handover.handover_boot_id.as_deref() == Some(boot.as_str()) && !link_lost(s)
    });

    relay.cut();
    std::thread::sleep(Duration::from_secs(6));
    let _ = states.try_iter().count();
    let mended_ms = chrono::Utc::now().timestamp_millis();
    relay.mend();
    let back = await_state(&states, &mut robot, "showing the link was lost", link_lost);
    // No frame made while the link was down reaches the fleet after it: the
    // first it hears again says what holds then. The robot's clock and this one
    // are the host's.
    assert!(
        back.handover.wall_clock_ms.unwrap() >= mended_ms,
        "a frame from the outage came first: {:?} < {mended_ms}",
        back.handover.wall_clock_ms
    );
    await_state(&states, &mut robot, "with the link alarm lowered", |s| {
        assert!(
            s.handover.wall_clock_ms.unwrap() >= mended_ms,
            "a stale frame"
        );
        !link_lost(s)
    });

    // Back on the link, the robot works again.
    let here = TaskSpec::new(Uuid::new_v4(), "navigate");
    dispatch_once_started(&mut fleet, &here);
    await_state(&states, &mut robot, "with the task done", |s| {
        s.completed_tasks.contains(&here.task_id)
    });
}

/// A link that fades again just after it came back loses the first frames of that
/// connection, and with them the link alarm, though the robot lowered it on that
/// connection and is back before raising it again: the frames of the next connection
/// still show the fleet the link was lost.
#[test]
fn a_link_lost_again_as_it_comes_back_still_shows_the_fleet_its_link_was_lost() {
    let port = broker();
    let relay = Relay::to(port);
    let robot_id = Uuid::new_v4();
    let mut robot = robot_serve(robot_id, relay.port);

    let mut fleet =
        MqttConduitAdapter::connect("127.0.0.1".to_owned(), port, robot_id, Capabilities::new())
            .unwrap();
    let states = fleet.subscribe_state();
    let boot = fleet
        .subscribe_announce()
        .expect("a conduit robot announces itself")
        .recv_timeout(Duration::from_secs(30))
        .expect("robot-serve's announcement")
        .boot_id;
    hand_over(&mut fleet, robot_id, &boot);
    await_state(&states, &mut robot, "linked, with no link alarm", |s| {
        s.handover.handover_boot_id.as_deref() == Some(boot.as_str()) && !link_lost(s)
    });

    relay.cut();
    std::thread::sleep(Duration::from_secs(6));
    let _ = states.try_iter().count();
    relay.mend_losing_the_first_connection();
    await_state(&states, &mut robot, "showing the link was lost", link_lost);
    await_state(&states, &mut robot, "with the link alarm lowered", |s| {
        !link_lost(s)
    });
}

#[test]
#[allow(clippy::too_many_lines)]
fn robot_serve_announces_reports_takes_its_handover_and_works_for_its_fleet() {
    let port = broker();
    let robot_id = Uuid::new_v4();
    let mut robot = robot_serve(robot_id, port);

    let mut fleet =
        MqttConduitAdapter::connect("127.0.0.1".to_owned(), port, robot_id, Capabilities::new())
            .unwrap();
    let states = fleet.subscribe_state();
    let announced = fleet
        .subscribe_announce()
        .expect("a conduit robot announces itself")
        .recv_timeout(Duration::from_secs(30))
        .expect("robot-serve's announcement");
    assert_eq!(announced.robot_id, robot_id);
    assert_eq!(announced.contract_version, handover::CONTRACT_VERSION);
    assert!(announced.capabilities.iter().any(|c| c == "navigation"));
    let boot = announced.boot_id;

    let state = await_state(&states, &mut robot, "naming this boot", |s| {
        s.handover.boot_id.as_deref() == Some(boot.as_str())
    });
    assert!(state.handover.wall_clock_ms.is_some());
    assert!(state.handover.utc_offset_s.is_some());
    assert!(state.handover.layout_active.is_some(), "reported, if empty");
    assert_eq!(
        state.load, None,
        "a lift senses no load, so none is reported"
    );

    let first = TaskSpec::new(Uuid::new_v4(), "navigate");
    assert_eq!(
        fleet.dispatch(&first).unwrap(),
        AdapterAck::Rejected {
            reason: NO_HANDOVER.into()
        },
        "no work before the handover"
    );

    hand_over(&mut fleet, robot_id, &boot);
    await_state(&states, &mut robot, "with this boot handed over", |s| {
        s.handover.handover_boot_id.as_deref() == Some(boot.as_str())
    });

    // A task that starts where the robot stands is done at once, once the robot
    // has started up.
    let here = TaskSpec::new(Uuid::new_v4(), "navigate");
    dispatch_once_started(&mut fleet, &here);
    let done = await_state(&states, &mut robot, "with the task done", |s| {
        s.completed_tasks.contains(&here.task_id)
    });
    assert_eq!(done.executing_task, None);

    assert_eq!(
        fleet.interrupt(&Interrupt::Pause).unwrap(),
        AdapterAck::Accepted
    );
    await_state(&states, &mut robot, "held", |s| s.paused);
    assert_eq!(
        fleet.interrupt(&Interrupt::Resume).unwrap(),
        AdapterAck::Accepted
    );
    await_state(&states, &mut robot, "let go", |s| !s.paused);
    assert_eq!(
        fleet
            .interrupt(&Interrupt::CancelTask {
                task_id: Uuid::new_v4()
            })
            .unwrap(),
        AdapterAck::Accepted,
        "a task the robot is not on is gone already"
    );
    assert_eq!(
        fleet.interrupt(&Interrupt::EmergencyStop).unwrap(),
        AdapterAck::Accepted
    );
    await_state(&states, &mut robot, "stopped", |s| {
        s.fault == RobotFaultState::EmergencyStop
    });
}

/// A robot killed, with no shutdown, after it finished a task reports the task
/// finished from the first frame of its next boot, to a fleet on a broker that
/// holds nothing of the boot before: the robot keeps the work it reported in its
/// data directory.
#[test]
fn a_robot_killed_after_a_task_reports_it_finished_from_its_next_boot() {
    let port = broker();
    let robot_id = Uuid::new_v4();
    let mut robot = robot_serve(robot_id, port);
    let mut fleet =
        MqttConduitAdapter::connect("127.0.0.1".to_owned(), port, robot_id, Capabilities::new())
            .unwrap();
    let states = fleet.subscribe_state();
    let boot = fleet
        .subscribe_announce()
        .expect("a conduit robot announces itself")
        .recv_timeout(Duration::from_secs(30))
        .expect("robot-serve's announcement")
        .boot_id;
    hand_over(&mut fleet, robot_id, &boot);
    await_state(&states, &mut robot, "with this boot handed over", |s| {
        s.handover.handover_boot_id.as_deref() == Some(boot.as_str())
    });
    let here = TaskSpec::new(Uuid::new_v4(), "navigate");
    dispatch_once_started(&mut fleet, &here);
    await_state(&states, &mut robot, "with the task done", |s| {
        s.completed_tasks.contains(&here.task_id)
    });
    let kept = robot.1.join("frontier.pb");
    let task = here.task_id.to_string();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !std::fs::read(&kept)
        .is_ok_and(|bytes| bytes.windows(task.len()).any(|w| w == task.as_bytes()))
    {
        assert!(Instant::now() <= deadline, "the finished task is kept");
        std::thread::sleep(Duration::from_millis(10));
    }

    robot.0.kill().unwrap();
    robot.0.wait().unwrap();
    let data = std::mem::take(&mut robot.1);
    drop(robot);
    drop(fleet);

    let port = broker();
    let mut robot = robot_serve_in(robot_id, port, data);
    let fleet =
        MqttConduitAdapter::connect("127.0.0.1".to_owned(), port, robot_id, Capabilities::new())
            .unwrap();
    let states = fleet.subscribe_state();
    let first = await_state(&states, &mut robot, "from the next boot", |s| {
        s.handover.boot_id.as_deref().is_some_and(|b| b != boot)
    });
    assert_eq!(
        (first.executing_task, first.completed_tasks),
        (None, vec![here.task_id]),
        "the finished task, and no task the robot is on"
    );
}

/// Settings that reach the robot each in its own way: read as it starts, set on its
/// runtime, or read by the link as it works.
fn settings_of_each_kind() -> RobotSettings {
    RobotSettings {
        model: serde_json::from_value(serde_json::json!({
            "start_warning": { "warning_ms": 4_000 },
            "start_up": { "first_pose_timeout_ms": 45_500 },
            "docking": { "position_um": 8_000, "heading_urad": 9_000 },
            "panel": { "long_press_ms": 6_000 },
        }))
        .unwrap(),
        drive: Some(
            serde_json::from_value(serde_json::json!({
                "tuned": {},
                "loads": [{
                    "payload": "glass",
                    "weight_kg": 0.0,
                    "pinned": { "limits": { "speed_mps": 0.3 } }
                }]
            }))
            .unwrap(),
        ),
        deviation: Some(probe_fleet_interface::DeviationLimits {
            path_mm: 500,
            heading_mrad: 785,
        }),
        ..RobotSettings::default()
    }
}

/// The settings a fleet sets on the robot from its model are what the robot runs by,
/// and what it runs by after it was killed and started where no fleet answers: it keeps
/// them in its data directory. The one it reads only as it starts waits until then.
#[test]
fn a_robot_killed_runs_by_its_fleets_settings_again_with_the_fleet_down() {
    let report_of = |fleet: &MqttConduitAdapter| {
        let reports = fleet.subscribe_settings().expect("a conduit robot reports");
        move |wanted: &dyn Fn(&RobotSettingsReport) -> bool| {
            let deadline = Instant::now() + Duration::from_secs(30);
            loop {
                assert!(Instant::now() <= deadline, "no such settings report");
                if let Ok(report) = reports.recv_timeout(Duration::from_millis(200))
                    && wanted(&report)
                {
                    return report;
                }
            }
        }
    };
    let connect = |port, robot_id| {
        MqttConduitAdapter::connect("127.0.0.1".to_owned(), port, robot_id, Capabilities::new())
            .unwrap()
    };
    let port = broker();
    let robot_id = Uuid::new_v4();
    let mut robot = robot_serve(robot_id, port);
    let mut fleet = connect(port, robot_id);
    let report = report_of(&fleet);
    let announced = fleet
        .subscribe_announce()
        .expect("a conduit robot announces itself")
        .recv_timeout(Duration::from_secs(30))
        .expect("robot-serve's announcement");
    assert!(announced.carries(handover::features::SETTINGS_MODEL));

    let settings = settings_of_each_kind();
    let hash = settings.hash();
    hand_over_with(
        &mut fleet,
        robot_id,
        &announced.boot_id,
        Some(settings.clone()),
    );
    let answered = report(&|r| r.hash == hash);
    assert_eq!(answered.refused, []);
    let waits: Vec<&str> = answered.waiting.iter().map(|w| w.path.as_str()).collect();
    assert_eq!(waits, ["start_up.first_pose_timeout_ms"]);

    let kept = robot.1.join("settings.pb");
    let deadline = Instant::now() + Duration::from_secs(10);
    while !std::fs::read(&kept)
        .is_ok_and(|bytes| bytes.windows(hash.len()).any(|w| w == hash.as_bytes()))
    {
        assert!(Instant::now() <= deadline, "the settings are kept");
        std::thread::sleep(Duration::from_millis(10));
    }
    robot.0.kill().unwrap();
    robot.0.wait().unwrap();
    let data = std::mem::take(&mut robot.1);
    drop(robot);
    drop(fleet);

    let port = broker();
    let mut robot = robot_serve_in(robot_id, port, data);
    let fleet = connect(port, robot_id);
    let states = fleet.subscribe_state();
    let first = report_of(&fleet)(&|r| r.boot_id != announced.boot_id);
    assert_eq!(first.hash, hash, "with no handover of this boot");
    assert_eq!((first.refused, first.waiting), (vec![], vec![]));
    let runs = first.in_force.expect("the values it runs by");
    assert_eq!(runs.start_warning.unwrap().warning_ms, Some(4_000));
    assert_eq!(runs.start_up.unwrap().first_pose_timeout_ms, Some(45_500));
    assert_eq!(
        (runs.docking, runs.panel),
        (settings.model.docking, settings.model.panel)
    );
    // Its lift senses no load, so it drives as if it carried the payload it may.
    await_state(
        &states,
        &mut robot,
        "driving by the payload's limits",
        |s| {
            s.handover.handover_boot_id.is_none()
                && s.drive_limits
                    .as_ref()
                    .and_then(|d| d.axes.speed_mps.as_ref())
                    .is_some_and(|limit| {
                        limit.source != probe_fleet_interface::LimitSource::Hardware
                    })
        },
    );
}
