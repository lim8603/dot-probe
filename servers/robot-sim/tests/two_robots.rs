//! The real `robot-sim-serve` binary runs two robots from one roster, each linked to
//! the fleet as the robot server's own robot is: each starts where the roster puts
//! it, keeps its data in its own folder, and carries out the fleet's work at
//! equipment that behaves as its own model says — one transfer goes through, the
//! other's equipment raises its error before anything moves. Each works its port
//! through a dock the layout the fleet hands over draws.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]` functions but
// not the fixture helpers they call, and a panic in setup is this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use probe_fleet_interface::equipment::{
    EquipmentStep, HandshakeCause, PayloadHolder, TransferDirection, TransferPhase,
};
use probe_fleet_interface::handover::{BundleNotice, LayoutRef, LayoutSlot};
use probe_fleet_interface::types::{AdapterAck, Capabilities, TaskSpec};
use probe_fleet_interface::{
    FleetInterfacePort, HANDSHAKE, INITIALIZING, InitRobot, RobotStateUpdated, RobotTaskEvent,
};
use probe_fleet_interface_conduit::MqttConduitAdapter;
use probe_world::protocol::{PinnedProtocol, ProtocolBody};
use probe_world::{
    BUNDLE_KIND_LAYOUT, LAYOUT_FORMAT, LAYOUT_FRAME, LayoutBundle, LayoutLink, LayoutNode,
    LinkDrive, node_constraint,
};
use uuid::Uuid;

const MODEL: &str = include_str!("../../../deploy/robot-sim/dev-amr.toml");
const SEED: &str = include_str!("../../solution/migrations/0099_standard_protocols_v2.sql");

/// The standard transfer protocol, as seeded.
fn transfer_body() -> ProtocolBody {
    let json = SEED.split("$j$").nth(1).expect("the seeded transfer body");
    serde_json::from_str(json).expect("a protocol body")
}

/// A pick at a port worked from the dock at `contact`.
fn pick_at(contact: &str) -> EquipmentStep {
    EquipmentStep {
        equipment_id: "stocker-1".into(),
        port: "A1".into(),
        contact_node: contact.into(),
        level: None,
        contact_offset: None,
        dock_tolerance: None,
        direction: Some(TransferDirection::Receive),
        protocol: Some(PinnedProtocol::new(
            "p-1".into(),
            2,
            "RF".into(),
            false,
            transfer_body(),
        )),
        comm_id: Some("STK02A".into()),
        retries: 0,
    }
}

/// The layout the fleet hands over: a dock 0.6 m ahead of each robot's start, `N1`
/// entered from `N0` at the origin and `M1` from `M0` 5 m along y, each driven into
/// forward and backed out of; its notice, without the address to fetch it at, and
/// bytes.
fn layout() -> (BundleNotice, Vec<u8>) {
    let node = |id: &str, x: f64, y: f64, constraints: Vec<String>| LayoutNode {
        id: id.into(),
        x,
        y,
        theta: 0.0,
        z: None,
        constraints,
        service_point: false,
        enabled: true,
        arrival_radius: None,
    };
    let dock = || {
        vec![
            node_constraint::DOCK.to_owned(),
            node_constraint::NO_ROTATION.to_owned(),
        ]
    };
    let link = |from: &str, to: &str, orientation: f64| LayoutLink {
        trajectory: None,
        id: format!("{from}-{to}"),
        from: from.into(),
        to: to.into(),
        speed_limit: None,
        cost: None,
        drive: Some(LinkDrive {
            orientation,
            precise: true,
            ..LinkDrive::default()
        }),
        enabled: true,
    };
    let back = std::f64::consts::PI;
    let bundle = LayoutBundle {
        format: LAYOUT_FORMAT.into(),
        map: "f1".into(),
        frame: LAYOUT_FRAME.into(),
        nodes: vec![
            node("N0", 0.0, 0.0, Vec::new()),
            node("N1", 0.6, 0.0, dock()),
            node("M0", 0.0, 5.0, Vec::new()),
            node("M1", 0.6, 5.0, dock()),
        ],
        links: vec![
            link("N0", "N1", 0.0),
            link("N1", "N0", back),
            link("M0", "M1", 0.0),
            link("M1", "M0", back),
        ],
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

/// Answers every fetch with `bytes` over plaintext HTTP, as a fleet's listener does
/// in a test build; the address it listens on.
fn serve_layout(bytes: Vec<u8>) -> std::net::SocketAddr {
    use std::io::{Read, Write};

    let files = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = files.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in files.incoming() {
            let Ok(mut stream) = stream else {
                return;
            };
            let mut head = Vec::new();
            let mut byte = [0u8; 1];
            while !head.ends_with(b"\r\n\r\n") {
                if stream.read(&mut byte).unwrap_or(0) == 0 {
                    break;
                }
                head.push(byte[0]);
            }
            let mut reply = format!(
                "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                bytes.len()
            )
            .into_bytes();
            reply.extend_from_slice(&bytes);
            let _ = stream.write_all(&reply);
        }
    });
    addr
}

/// Starts a plaintext MQTT broker on a free loopback port and returns the port.
fn broker() -> u16 {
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

/// The simulator's process and its files; killed and removed if a failed assertion
/// leaves them.
struct Simulator {
    child: Child,
    dir: PathBuf,
}

impl Drop for Simulator {
    fn drop(&mut self) {
        let _ = self.child.kill();
        // Windows keeps the files of a killed process open until it has exited.
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// One robot as the fleet sees it: its adapter, handed over for this boot.
struct Seat {
    id: Uuid,
    fleet: MqttConduitAdapter,
    states: mpsc::Receiver<RobotStateUpdated>,
    events: mpsc::Receiver<RobotTaskEvent>,
    /// The layout handed over, which every task names.
    layout: LayoutRef,
}

impl Seat {
    /// Connects the fleet's adapter to robot `id` and hands the robot over, with
    /// the layout `on` to fetch from `files`.
    fn hand_over(
        port: u16,
        id: Uuid,
        on: &BundleNotice,
        files: std::net::SocketAddr,
        simulator: &mut Simulator,
    ) -> Self {
        let mut fleet =
            MqttConduitAdapter::connect("127.0.0.1".to_owned(), port, id, Capabilities::new())
                .unwrap();
        let states = fleet.subscribe_state();
        let events = fleet.subscribe_events();
        let announced = fleet
            .subscribe_announce()
            .expect("a conduit robot announces itself")
            .recv_timeout(Duration::from_secs(30))
            .expect("the robot's announcement");
        let boot = announced.boot_id;
        let _ = fleet.init(&InitRobot {
            robot_id: id,
            boot_id: boot.clone(),
            fleet_epoch: "epoch-1".into(),
            reclaim: Vec::new(),
            layout_current: Some(BundleNotice {
                url: format!("http://{files}/files/v1/layout/{}", on.hash),
                ..on.clone()
            }),
            layout_next: None,
            emergency_stop: false,
            paused: false,
            fleet_clock_ms: 0,
            not_ready: Vec::new(),
            layout_generation: 0,
            robot_settings: None,
            robot_settings_generation: 0,
        });
        let mut seat = Self {
            id,
            fleet,
            states,
            events,
            layout: LayoutRef {
                map: on.map.clone(),
                hash: on.hash.clone(),
            },
        };
        seat.await_state(simulator, "with this boot handed over", |s| {
            s.handover.handover_boot_id.as_deref() == Some(boot.as_str())
        });
        let planned = seat.layout.clone();
        seat.await_state(simulator, "on the layout handed over", |s| {
            s.handover.layout_active
                == Some(LayoutSlot {
                    layout: Some(planned.clone()),
                })
        });
        seat
    }

    fn await_state(
        &mut self,
        simulator: &mut Simulator,
        what: &str,
        wanted: impl Fn(&RobotStateUpdated) -> bool,
    ) -> RobotStateUpdated {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            assert!(
                simulator.child.try_wait().expect("child").is_none(),
                "robot-sim-serve exited"
            );
            assert!(
                Instant::now() <= deadline,
                "robot {}: no state {what} arrived",
                self.id
            );
            if let Ok(state) = self.states.recv_timeout(Duration::from_millis(200))
                && wanted(&state)
            {
                return state;
            }
        }
    }

    /// Dispatches a pick at `step` until the robot takes it: a robot still starting
    /// up refuses work as `initializing`.
    fn work(&mut self, step: EquipmentStep) -> Uuid {
        let task = TaskSpec::new(Uuid::new_v4(), "pick")
            .with_equipment(step)
            .with_route(Vec::new(), self.layout.clone());
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            match self.fleet.dispatch(&task).unwrap() {
                AdapterAck::Accepted => return task.task_id,
                AdapterAck::Rejected { reason } if reason == INITIALIZING => {
                    assert!(Instant::now() <= deadline, "the robot never started up");
                    std::thread::sleep(Duration::from_millis(100));
                }
                other => panic!("robot {} refused the work: {other:?}", self.id),
            }
        }
    }

    /// Waits for task `task` to end and returns how: `Ok` with the state the robot
    /// reports done, or the failure event.
    fn ended(
        &mut self,
        simulator: &mut Simulator,
        task: Uuid,
    ) -> Result<RobotStateUpdated, RobotTaskEvent> {
        let deadline = Instant::now() + Duration::from_mins(1);
        loop {
            assert!(Instant::now() <= deadline, "task {task} did not end");
            while let Ok(event) = self.events.try_recv() {
                if matches!(&event, RobotTaskEvent::TaskFailed { task_id, .. } if *task_id == task)
                {
                    return Err(event);
                }
            }
            let state = self.await_state(simulator, "of the task", |_| true);
            if state.completed_tasks.contains(&task) && state.executing_task.is_none() {
                return Ok(state);
            }
        }
    }
}

#[test]
fn one_simulator_runs_each_robot_of_its_roster_as_the_roster_says() {
    let port = broker();
    let dir = std::env::temp_dir().join(format!("robot-sim-two-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());

    std::fs::write(dir.join("normal.toml"), MODEL).unwrap();
    let failing = MODEL.replace("scenario = \"normal\"", "scenario = \"error:4\"");
    assert_ne!(failing, MODEL, "the model's equipment scenario");
    std::fs::write(dir.join("error4.toml"), failing).unwrap();
    // A dock marker from an earlier run, which the simulator does not believe.
    std::fs::create_dir_all(dir.join("data").join(a.to_string())).unwrap();
    std::fs::write(dir.join("data").join(a.to_string()).join("docked"), b"").unwrap();
    std::fs::write(
        dir.join("roster.toml"),
        format!(
            r#"
data_dir = "data"
[fleet]
brokers = ["127.0.0.1:{port}"]
[[robots]]
id = "{a}"
model = "normal.toml"
start = {{ x = 0.0, y = 0.0 }}
[[robots]]
id = "{b}"
model = "error4.toml"
start = {{ x = 0.0, y = 5.0 }}
"#
        ),
    )
    .unwrap();
    let child = Command::new(env!("CARGO_BIN_EXE_robot-sim-serve"))
        .arg("--roster")
        .arg(dir.join("roster.toml"))
        // No entrance for causes: this test has none to put.
        .env("ROBOT_SIM_HTTP_ADDR", "off")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("start robot-sim-serve");
    let mut simulator = Simulator {
        child,
        dir: dir.clone(),
    };

    let (on, bytes) = layout();
    let files = serve_layout(bytes);
    let mut seat_a = Seat::hand_over(port, a, &on, files, &mut simulator);
    let mut seat_b = Seat::hand_over(port, b, &on, files, &mut simulator);
    seat_b.await_state(&mut simulator, "at its roster's start", |s| {
        s.x.abs() < 1e-6 && (s.y - 5.0).abs() < 1e-6
    });
    for id in [a, b] {
        assert!(
            dir.join("data").join(id.to_string()).is_dir(),
            "robot {id} keeps its data in its own folder"
        );
    }
    assert!(
        !dir.join("data").join(a.to_string()).join("docked").exists(),
        "the last run's dock marker is forgotten"
    );

    // Both robots work at once, each at its own equipment.
    let pick_a = seat_a.work(pick_at("N1"));
    let pick_b = seat_b.work(pick_at("M1"));

    let picked = seat_a
        .ended(&mut simulator, pick_a)
        .expect("robot a's pick is done");
    assert_eq!(picked.load, Some(true), "the payload is on robot a");

    let Err(RobotTaskEvent::TaskFailed {
        error, handshake, ..
    }) = seat_b.ended(&mut simulator, pick_b)
    else {
        panic!("robot b's equipment raises its error, so the pick fails");
    };
    assert_eq!(error, HANDSHAKE);
    let failure = handshake.expect("the handshake's failure rides with the ending");
    assert_eq!(
        (failure.phase, failure.cause, failure.payload),
        (
            TransferPhase::Before,
            Some(HandshakeCause::Interlock),
            PayloadHolder::Equipment
        ),
        "nothing moved"
    );
}
