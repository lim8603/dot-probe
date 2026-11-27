//! The real `robot-serve` binary, given a robot id and a broker, links to its
//! fleet: the fleet's own conduit adapter hears it announce this boot, reads its
//! state as it is, sees the handover of this boot taken, gives it work, holds it
//! and stops it.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]` functions but
// not the fixture helpers they call, and a panic in setup is this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::collections::HashMap;
use std::net::{Shutdown, TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use probe_fleet_interface::types::{AdapterAck, Capabilities, Interrupt, TaskSpec};
use probe_fleet_interface::{
    FleetInterfacePort, INITIALIZING, InitRobot, NO_HANDOVER, RobotFaultState, RobotStateUpdated,
    handover::LINK_CONTRACT,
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

/// Starts a plaintext MQTT broker on a free loopback port and returns the port.
fn broker() -> u16 {
    let port = free_port();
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
    std::thread::spawn(move || {
        let _ = broker.start();
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    while std::net::TcpStream::connect(("127.0.0.1", port)).is_err() {
        assert!(Instant::now() <= deadline, "the broker did not come up");
        std::thread::sleep(Duration::from_millis(20));
    }
    port
}

/// A TCP relay from a loopback port to a broker, which a test cuts as a wireless
/// link drops: cutting closes every connection through it and refuses new ones
/// until it is mended.
struct Relay {
    port: u16,
    cut: Arc<AtomicBool>,
    /// Whether the next connection is lost just after the broker accepted it.
    lose_next: Arc<AtomicBool>,
    through: Arc<Mutex<Vec<TcpStream>>>,
}

/// How long a connection the relay loses stays open after the broker accepted it.
const LOST_AFTER: Duration = Duration::from_millis(500);

impl Relay {
    fn to(broker: u16) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let cut = Arc::new(AtomicBool::new(false));
        let lose_next = Arc::new(AtomicBool::new(false));
        let through = Arc::new(Mutex::new(Vec::new()));
        let (cutting, losing, holding) = (
            Arc::clone(&cut),
            Arc::clone(&lose_next),
            Arc::clone(&through),
        );
        std::thread::spawn(move || {
            for robot in listener.incoming().flatten() {
                if cutting.load(Ordering::Acquire) {
                    continue;
                }
                let Ok(broker) = TcpStream::connect(("127.0.0.1", broker)) else {
                    continue;
                };
                if losing.swap(false, Ordering::AcqRel) {
                    lose(robot, broker);
                    continue;
                }
                let pipe = |mut from: TcpStream, mut to: TcpStream| {
                    std::thread::spawn(move || {
                        let _ = std::io::copy(&mut from, &mut to);
                        let _ = to.shutdown(Shutdown::Both);
                    });
                };
                pipe(robot.try_clone().unwrap(), broker.try_clone().unwrap());
                pipe(broker.try_clone().unwrap(), robot.try_clone().unwrap());
                holding.lock().unwrap().extend([robot, broker]);
            }
        });
        Self {
            port,
            cut,
            lose_next,
            through,
        }
    }

    fn cut(&self) {
        self.cut.store(true, Ordering::Release);
        for stream in self.through.lock().unwrap().drain(..) {
            let _ = stream.shutdown(Shutdown::Both);
        }
    }

    fn mend(&self) {
        self.cut.store(false, Ordering::Release);
    }

    /// Mends the relay with the first connection through it lost as a fading link
    /// loses one: see [`lose`].
    fn mend_losing_the_first_connection(&self) {
        self.lose_next.store(true, Ordering::Release);
        self.mend();
    }
}

/// Relays one connection as a link that fades again just after it came back: the
/// robot's connect reaches the broker and the broker's answer reaches the robot,
/// but nothing the robot sends after that answer arrives, and the connection
/// closes [`LOST_AFTER`] the answer.
fn lose(robot: TcpStream, broker: TcpStream) {
    use std::io::{Read, Write};

    let answered = Arc::new(AtomicBool::new(false));
    let (mut from_broker, mut to_robot) = (broker.try_clone().unwrap(), robot.try_clone().unwrap());
    let answering = Arc::clone(&answered);
    std::thread::spawn(move || {
        let mut buf = [0; 4096];
        while let Ok(n @ 1..) = from_broker.read(&mut buf) {
            // Set before the robot can read the answer, so all it sends after is lost.
            answering.store(true, Ordering::Release);
            if to_robot.write_all(&buf[..n]).is_err() {
                break;
            }
        }
    });
    let (mut from_robot, mut to_broker) = (robot.try_clone().unwrap(), broker.try_clone().unwrap());
    let swallowing = Arc::clone(&answered);
    std::thread::spawn(move || {
        let mut buf = [0; 4096];
        while let Ok(n @ 1..) = from_robot.read(&mut buf) {
            if !swallowing.load(Ordering::Acquire) && to_broker.write_all(&buf[..n]).is_err() {
                break;
            }
        }
    });
    std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !answered.load(Ordering::Acquire) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        std::thread::sleep(LOST_AFTER);
        let _ = robot.shutdown(Shutdown::Both);
        let _ = broker.shutdown(Shutdown::Both);
    });
}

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
        robot_settings: None,
        robot_settings_generation: 0,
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
    assert_eq!(announced.contract_version, LINK_CONTRACT);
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
