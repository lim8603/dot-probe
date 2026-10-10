//! The real `robot-serve` binary, fitted with a virtual PIO module and conveyor,
//! carries out the fleet's picks and drops: it announces what it carries, runs
//! each handshake against simulated equipment at the task's port, reports the
//! payload where its load sensor reads it, refuses a cancel while a handshake
//! runs, and reports a failed handshake with where it failed.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]` functions but
// not the fixture helpers they call, and a panic in setup is this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "virtual")]

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use probe_fleet_interface::equipment::{
    DockPose, EquipmentStep, HandshakeCause, PayloadHolder, TransferDirection, TransferPhase,
};
use probe_fleet_interface::types::{AdapterAck, Capabilities, Interrupt, TaskSpec, capability};
use probe_fleet_interface::{
    FleetInterfacePort, HANDSHAKE, INITIALIZING, InitRobot, RobotStateUpdated, RobotTaskEvent,
};
use probe_fleet_interface_conduit::MqttConduitAdapter;
use probe_world::protocol::{PinnedProtocol, ProtocolBody};
use uuid::Uuid;

const MODEL: &str = include_str!("../models/virtual_default.toml");
const SEED: &str = include_str!("../../solution/migrations/0099_standard_protocols_v2.sql");

/// Kills the child, and removes its model, if a failed assertion leaves it
/// running.
struct Robot {
    child: Child,
    model: PathBuf,
}

impl Drop for Robot {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = std::fs::remove_file(&self.model);
    }
}

/// Transfer, load and bidirectional, as seeded.
fn seeded_bodies() -> [ProtocolBody; 3] {
    let bodies: Vec<ProtocolBody> = SEED
        .split("$j$")
        .skip(1)
        .step_by(2)
        .map(|json| serde_json::from_str(json).unwrap())
        .collect();
    bodies.try_into().unwrap()
}

/// The default model with a conveyor that moves a payload in `transfer_ms`, in
/// place of its lift, and a virtual PIO module whose equipment behaves as
/// `scenario` says.
fn model(transfer_ms: u64, scenario: &str) -> String {
    let (head, _) = MODEL
        .split_once("[attachment]")
        .expect("the default model's attachment");
    format!(
        "{head}[[devices]]
id = \"pio\"
type = \"virtual_pio\"
scenario = \"{scenario}\"

[attachment]
id = \"conveyor-1\"
type = \"virtual_conveyor\"
transfer_ms = {transfer_ms}

[[transfer_sides]]
angle_rad = 0.0
reach_m = 0.4

[docking]
tolerance_m = 0.005
tolerance_rad = 0.01
"
    )
}

fn step(body: ProtocolBody, direction: TransferDirection) -> EquipmentStep {
    EquipmentStep {
        equipment_id: "stocker-1".into(),
        port: "A1".into(),
        contact_node: "N1".into(),
        level: None,
        // The port faces back toward the robot at the origin.
        dock_pose: DockPose {
            x: 1.0,
            y: 0.0,
            theta: std::f64::consts::PI,
        },
        dock_tolerance: None,
        direction: Some(direction),
        protocol: Some(PinnedProtocol::new(
            "p-1".into(),
            2,
            "RF".into(),
            false,
            body,
        )),
        comm_id: Some("STK02A".into()),
        retries: 0,
        height_mm: None,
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

/// A robot linked to its fleet and handed over for this boot.
struct Linked {
    robot: Robot,
    fleet: MqttConduitAdapter,
    states: mpsc::Receiver<RobotStateUpdated>,
    events: mpsc::Receiver<RobotTaskEvent>,
    capabilities: Vec<String>,
}

impl Linked {
    /// Starts `robot-serve` on `model`, named `name`, and hands it over.
    fn start(name: &str, model: &str) -> Self {
        let port = broker();
        let robot_id = Uuid::new_v4();
        let model_path =
            std::env::temp_dir().join(format!("robot-serve-{name}-{}.toml", std::process::id()));
        std::fs::write(&model_path, model).expect("write model");
        let child = Command::new(env!("CARGO_BIN_EXE_robot-serve"))
            .arg(&model_path)
            .env("ROBOT_PEER_ADDR", format!("127.0.0.1:{}", free_port()))
            .env("ROBOT_ID", robot_id.to_string())
            .env("CONDUIT_BROKER_HOST", "127.0.0.1")
            .env("CONDUIT_BROKER_PORT", port.to_string())
            .env_remove("CONDUIT_BROKER_ADDRS")
            .env_remove("PROBE_TLS_CA")
            .env_remove("PROBE_TLS_CLIENT_CERT")
            .env_remove("PROBE_TLS_CLIENT_KEY")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("start robot-serve");
        let robot = Robot {
            child,
            model: model_path,
        };

        let mut fleet = MqttConduitAdapter::connect(
            "127.0.0.1".to_owned(),
            port,
            robot_id,
            Capabilities::new(),
        )
        .unwrap();
        let states = fleet.subscribe_state();
        let events = fleet.subscribe_events();
        let announced = fleet
            .subscribe_announce()
            .expect("a conduit robot announces itself")
            .recv_timeout(Duration::from_secs(30))
            .expect("robot-serve's announcement");
        let boot = announced.boot_id;
        let _ = fleet.init(&InitRobot {
            robot_id,
            boot_id: boot.clone(),
            fleet_epoch: "epoch-1".into(),
            reclaim: Vec::new(),
            layout_current: None,
            layout_next: None,
            emergency_stop: false,
            paused: false,
            fleet_clock_ms: 0,
            not_ready: Vec::new(),
            layout_generation: 0,
        });
        let mut linked = Self {
            robot,
            fleet,
            states,
            events,
            capabilities: announced.capabilities,
        };
        linked.await_state("with this boot handed over", |s| {
            s.handover.handover_boot_id.as_deref() == Some(boot.as_str())
        });
        linked
    }

    fn await_state(
        &mut self,
        what: &str,
        wanted: impl Fn(&RobotStateUpdated) -> bool,
    ) -> RobotStateUpdated {
        let deadline = Instant::now() + Duration::from_secs(30);
        let mut frames = 0;
        let mut last = None;
        loop {
            assert!(
                self.robot.child.try_wait().expect("child").is_none(),
                "robot-serve exited"
            );
            assert!(
                Instant::now() <= deadline,
                "no state {what} arrived; {frames} frames, the last {last:?}"
            );
            if let Ok(state) = self.states.recv_timeout(Duration::from_millis(200)) {
                if wanted(&state) {
                    return state;
                }
                frames += 1;
                last = Some((
                    state.handover.handover_boot_id.clone(),
                    state.x,
                    state.load,
                    state.executing_task,
                    state.completed_tasks.clone(),
                ));
            }
        }
    }

    /// Dispatches a `kind` task working at `step` until the robot takes it, as the
    /// fleet offers refused work again: a robot still starting up refuses work as
    /// `initializing`.
    fn work(&mut self, kind: &str, step: EquipmentStep) -> Uuid {
        let task = TaskSpec::new(Uuid::new_v4(), kind).with_equipment(step);
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            match self.fleet.dispatch(&task).unwrap() {
                AdapterAck::Accepted => return task.task_id,
                AdapterAck::Rejected { reason } if reason == INITIALIZING => {
                    assert!(Instant::now() <= deadline, "the robot never started up");
                    std::thread::sleep(Duration::from_millis(100));
                }
                other => panic!("the robot refused the work: {other:?}"),
            }
        }
    }

    /// Waits for task `task` to be done, and returns what the robot then reports.
    fn done(&mut self, task: Uuid) -> RobotStateUpdated {
        let deadline = Instant::now() + Duration::from_mins(1);
        loop {
            assert!(Instant::now() <= deadline, "task {task} was not done");
            if let Ok(RobotTaskEvent::TaskFailed { task_id, error, .. }) = self.events.try_recv() {
                panic!("task {task_id} failed: {error}");
            }
            let state = self.await_state("of the task", |_| true);
            if state.completed_tasks.contains(&task) && state.executing_task.is_none() {
                return state;
            }
        }
    }
}

#[test]
fn a_robot_with_a_pio_module_picks_a_payload_up_and_drops_it_off() {
    let [transfer, load, _] = seeded_bodies();
    let mut linked = Linked::start("pick-drop", &model(400, "normal"));
    for fitted in [
        capability::PIO_RF,
        capability::PIO_IR,
        capability::LOAD_HANDLING,
        capability::PAYLOAD_PRESENCE_DETECTION,
    ] {
        assert!(
            linked.capabilities.iter().any(|c| c == fitted),
            "announces {fitted}: {:?}",
            linked.capabilities
        );
    }
    let empty = linked.await_state("with the load sensor read", |s| s.load.is_some());
    assert_eq!(empty.load, Some(false));

    let pick = linked.work("pick", step(transfer, TransferDirection::Receive));
    let picked = linked.done(pick);
    assert_eq!(picked.load, Some(true), "the payload is on the robot");
    assert!(
        picked.x.abs() < 0.05,
        "back at the contact node: {}",
        picked.x
    );

    let drop = linked.work("drop", step(load, TransferDirection::Deliver));
    let dropped = linked.done(drop);
    assert_eq!(dropped.load, Some(false), "the payload is handed over");
}

#[test]
fn a_cancel_while_the_robot_is_in_a_handshake_is_refused_and_the_handshake_ends() {
    let [transfer, _, _] = seeded_bodies();
    // A conveyor slow enough to cancel in the middle of the transfer.
    let mut linked = Linked::start("cancel", &model(3_000, "normal"));

    let pick = linked.work("pick", step(transfer, TransferDirection::Receive));
    linked.await_state("on the pick", |s| s.executing_task == Some(pick));
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(
        linked
            .fleet
            .interrupt(&Interrupt::CancelTask { task_id: pick })
            .unwrap(),
        AdapterAck::Rejected {
            reason: "in a handshake with equipment, which ends on its own".into()
        }
    );

    let picked = linked.done(pick);
    assert_eq!(picked.load, Some(true), "the pick went through");
}

#[test]
fn a_failed_handshake_ends_the_task_with_where_it_failed() {
    let [transfer, _, _] = seeded_bodies();
    let mut linked = Linked::start("error", &model(400, "error:4"));

    let pick = linked.work("pick", step(transfer, TransferDirection::Receive));
    let deadline = Instant::now() + Duration::from_mins(1);
    let (error, handshake) = loop {
        assert!(Instant::now() <= deadline, "the failure was not reported");
        match linked.events.recv_timeout(Duration::from_millis(200)) {
            Ok(RobotTaskEvent::TaskFailed {
                task_id,
                error,
                handshake,
                ..
            }) if task_id == pick => break (error, handshake),
            _ => {}
        }
    };
    assert_eq!(error, HANDSHAKE);
    let failure = handshake.expect("the handshake's failure rides with the ending");
    // Stage 4 waits for the same equipment lines as stage 3, so with the module's
    // one-cycle lag the robot may pass it and meet the error in stage 5. Either way
    // nothing has moved.
    assert!([4, 5].contains(&failure.stage), "{failure:?}");
    assert_eq!(
        (failure.phase, failure.cause, failure.payload),
        (
            TransferPhase::Before,
            Some(HandshakeCause::Interlock),
            PayloadHolder::Equipment
        )
    );
    let idle = linked.await_state("idle again", |s| s.executing_task.is_none());
    assert_eq!(idle.load, Some(false));
}

#[test]
fn a_simulated_robot_starts_where_its_model_says() {
    let plain = model(100, "normal");
    let placed = plain.replace(
        "level = \"localization\"\n",
        "level = \"localization\"\nstart = { x = 14.0, y = 30.0, theta = 1.5 }\n",
    );
    assert_ne!(placed, plain, "the model's simulation section");
    let mut linked = Linked::start("start", &placed);
    let at = linked.await_state("at its start pose", |s| {
        (s.x - 14.0).abs() < 1e-6 && (s.y - 30.0).abs() < 1e-6
    });
    assert!((at.theta - 1.5).abs() < 1e-6, "heading {}", at.theta);
}
