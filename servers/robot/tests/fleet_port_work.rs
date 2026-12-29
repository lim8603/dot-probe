//! The real `robot-serve` binary, fitted with a virtual PIO module and conveyor,
//! carries out the fleet's picks and drops: it announces what it carries, runs
//! each handshake against simulated equipment at the task's port, reports the
//! payload where its load sensor reads it, refuses a cancel while a handshake
//! runs, and reports a failed handshake with where it failed. Fitted with a
//! virtual contactor bank too, it charges at a simulated charger until its
//! battery is full, records the charge and its contactor's closing in its data
//! directory, and winds a charge the fleet cancels down the usual way out. Every
//! port is worked through a dock the layout the fleet hands over draws.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]` functions but
// not the fixture helpers they call, and a panic in setup is this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "virtual")]

use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use probe_fleet_interface::equipment::{
    DoorPass, EquipmentStep, HandshakeCause, HandshakeFailure, PayloadHolder, TransferDirection,
    TransferPhase,
};
use probe_fleet_interface::handover::{BundleNotice, LayoutRef, LayoutSlot, features};
use probe_fleet_interface::self_check::{CheckItem, CheckOccasion, CheckStepState};
use probe_fleet_interface::types::{
    AboardPayload, AdapterAck, Capabilities, Interrupt, LoadAboard, TaskSpec, capability,
};
use probe_fleet_interface::{
    AlarmCategory, CANCELLED, FleetInterfacePort, HANDSHAKE, INITIALIZING, InitRobot,
    RobotAnnounce, RobotRunState, RobotSettings, RobotStateUpdated, RobotTaskEvent, SyncRobot,
    SyncScope, alarm_refusal,
};
use probe_fleet_interface_conduit::MqttConduitAdapter;
use probe_world::protocol::{PinnedProtocol, ProtocolBody};
use probe_world::{
    BUNDLE_KIND_LAYOUT, LAYOUT_FORMAT, LAYOUT_FRAME, LayoutBundle, LayoutLink, LayoutNode,
    LinkDrive, node_constraint,
};
use uuid::Uuid;

const MODEL: &str = include_str!("../models/virtual_default.toml");
const SEED: &str = probe_world::seeded::SOLUTION_MIGRATIONS;

/// How long a test waits for its robot to finish a piece of work before it counts
/// the robot as stuck. Every test here runs a robot of its own at once, and a
/// shared runner that starves their threads took 325 s over this file against 35 s
/// on a workstation, so the bound only tells a stuck robot from a slow one.
const WORK_BOUND: Duration = Duration::from_mins(10);

/// Kills the child, and removes its model and data directory, if a failed assertion
/// leaves it running.
struct Robot {
    child: Child,
    model: PathBuf,
    data: PathBuf,
    /// Where the robot writes its log.
    log: PathBuf,
}

impl Drop for Robot {
    fn drop(&mut self) {
        // Told before the log goes: why it ended by itself, or what it was at.
        if std::thread::panicking() {
            let log = std::fs::read_to_string(&self.log).unwrap_or_default();
            let lines: Vec<&str> = log.lines().collect();
            let last = &lines[lines.len().saturating_sub(25)..];
            eprintln!(
                "robot-serve {:?}\n{}",
                self.child.try_wait(),
                last.join("\n")
            );
        }
        let _ = self.child.kill();
        // Windows keeps the files of a killed process open until it has exited.
        let _ = self.child.wait();
        let _ = std::fs::remove_file(&self.model);
        let _ = std::fs::remove_dir_all(&self.data);
        let _ = std::fs::remove_file(&self.log);
        let _ = std::fs::remove_file(&self.data);
    }
}

/// Transfer, load and bidirectional, as seeded.
fn seeded_bodies() -> [ProtocolBody; 3] {
    [
        "Probe standard transfer IR",
        "Probe standard load IR",
        "Probe standard bidirectional IR",
    ]
    .map(|name| probe_world::protocol::seeded_body(SEED, name).unwrap())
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

[docking]
tolerance_m = 0.005
tolerance_rad = 0.01
"
    )
}

/// The standard charger, as seeded.
fn charger_body() -> ProtocolBody {
    probe_world::protocol::seeded_body(SEED, "Probe standard charger").unwrap()
}

/// [`model`] with a contactor bank, whose charge contactor lets the battery charge
/// at a charger, and a battery at `initial_soc` that gains `charge_per_cycle` a
/// device cycle while it charges.
fn charging_model(scenario: &str, initial_soc: f64, charge_per_cycle: f64) -> String {
    let base = model(400, scenario);
    let charging = base.replace(
        "drain_per_cycle = 0.00001
",
        &format!(
            "drain_per_cycle = 0.00001
charge_per_cycle = {charge_per_cycle}

[[devices]]
id = \"mc\"
type = \"virtual_contactor\"
"
        ),
    );
    assert_ne!(charging, base, "the default model's battery");
    charging.replace(
        "initial_soc = 0.85
",
        &format!(
            "initial_soc = {initial_soc}
"
        ),
    )
}

/// As [`charging_model`], checking its charge contactor after a charge, with `bank`
/// added to the contactor bank's settings.
fn checking_model(bank: &str) -> String {
    let base = charging_model("normal", 0.9, 0.0005);
    let checking = base.replace(
        "type = \"virtual_contactor\"
",
        &format!(
            "type = \"virtual_contactor\"
{bank}
"
        ),
    );
    assert_ne!(checking, base, "the charging model's contactor bank");
    format!(
        "{checking}
[behavior_check]
after_charge = [\"contactor\"]
"
    )
}

/// The charge at the standard charger before the robot at the origin.
fn charge_step() -> EquipmentStep {
    EquipmentStep {
        port: "C1".into(),
        direction: None,
        comm_id: Some("CHG01A".into()),
        ..step(charger_body(), TransferDirection::Receive)
    }
}

fn step(body: ProtocolBody, direction: TransferDirection) -> EquipmentStep {
    EquipmentStep {
        slot: None,
        midway: false,
        already_docked: false,
        equipment_id: "stocker-1".into(),
        port: "A1".into(),
        contact_node: "N1".into(),
        level: None,
        contact_offset: None,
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
    }
}

/// The layout the fleet hands over: the entry node `N0` where the robot starts, at
/// the origin, and the dock `N1` 0.6 m ahead of it, driven into forward and backed
/// out of; its notice, without the address to fetch it at, and bytes. The way out
/// fits the standard charger's 10 s to undock, start warning and precise stop
/// included.
fn layout() -> (BundleNotice, Vec<u8>) {
    let node = |id: &str, x: f64, constraints: Vec<String>| LayoutNode {
        id: id.into(),
        x,
        y: 0.0,
        theta: 0.0,
        z: None,
        constraints,
        service_point: false,
        enabled: true,
        arrival_radius: None,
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
    let bundle = LayoutBundle {
        format: LAYOUT_FORMAT.into(),
        map: "f1".into(),
        frame: LAYOUT_FRAME.into(),
        nodes: vec![
            node("N0", 0.0, Vec::new()),
            node(
                "N1",
                0.6,
                vec![
                    node_constraint::DOCK.to_owned(),
                    node_constraint::NO_ROTATION.to_owned(),
                ],
            ),
        ],
        links: vec![
            link("N0", "N1", 0.0),
            link("N1", "N0", std::f64::consts::PI),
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

fn free_port() -> u16 {
    probe_fleet_interface_conduit::test_port::loopback_test_port()
}

#[path = "support/broker.rs"]
mod test_broker;

use test_broker::broker;

/// A robot linked to its fleet and handed over for this boot.
struct Linked {
    robot: Robot,
    fleet: MqttConduitAdapter,
    states: mpsc::Receiver<RobotStateUpdated>,
    events: mpsc::Receiver<RobotTaskEvent>,
    /// What the robot announces, its first word of this boot taken off already: see
    /// [`Linked::told_anew`].
    introductions: mpsc::Receiver<RobotAnnounce>,
    /// When it announced that first word, by its own clock.
    first_told_ms: i64,
    /// The handover it took.
    init: InitRobot,
    /// Its first word of this boot.
    announced: RobotAnnounce,
    /// The agent's lower axis.
    peer: u16,
    /// The layout handed over, which every task names.
    layout: LayoutRef,
}

impl Linked {
    /// What the robot announces within `wait` beyond its first word of this boot. The broker
    /// may bring that word twice: a subscription made as it is published is handed both the
    /// message retained and the one published.
    fn told_anew(&self, wait: Duration) -> Option<RobotAnnounce> {
        let until = Instant::now() + wait;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            let told = self.introductions.recv_timeout(left).ok()?;
            if told.announced_at_ms != self.first_told_ms {
                return Some(told);
            }
        }
    }

    /// The robot's dock marker stands in its data directory.
    fn stands_docked(&self) -> bool {
        self.robot.data.join("docked").exists()
    }

    /// Whether the robot named the software feature `feature`.
    fn names(&self, feature: &str) -> bool {
        self.announced
            .software_features
            .iter()
            .any(|named| named == feature)
    }

    /// Starts `robot-serve` on `model`, named `name`, and hands it over.
    fn start(name: &str, model: &str) -> Self {
        Self::start_with(name, model, false)
    }

    /// [`start`](Self::start), with a file standing where its data directory goes
    /// when `data_blocked`, so the robot cannot keep its data.
    fn start_with(name: &str, model: &str, data_blocked: bool) -> Self {
        Self::start_on(name, model, data_blocked, layout())
    }

    /// [`start_with`](Self::start_with), handing over `handed` instead of
    /// [`layout`].
    fn start_on(
        name: &str,
        model: &str,
        data_blocked: bool,
        handed: (BundleNotice, Vec<u8>),
    ) -> Self {
        Self::start_full(name, model, data_blocked, handed, None)
    }

    /// [`start_on`](Self::start_on), handing over `settings` as well.
    fn start_full(
        name: &str,
        model: &str,
        data_blocked: bool,
        handed: (BundleNotice, Vec<u8>),
        settings: Option<probe_fleet_interface::RobotSettings>,
    ) -> Self {
        let port = broker();
        let robot_id = Uuid::new_v4();
        let model_path =
            std::env::temp_dir().join(format!("robot-serve-{name}-{}.toml", std::process::id()));
        std::fs::write(&model_path, model).expect("write model");
        let peer = free_port();
        let data = std::env::temp_dir().join(format!("robot-serve-data-{robot_id}"));
        let log = std::env::temp_dir().join(format!("robot-serve-{robot_id}.log"));
        if data_blocked {
            std::fs::write(&data, b"not a directory").expect("block the data directory");
        }
        let said = std::fs::File::create(&log).expect("the robot's log");
        let child = Command::new(env!("CARGO_BIN_EXE_robot-serve"))
            .arg(&model_path)
            .env("ROBOT_PEER_ADDR", format!("127.0.0.1:{peer}"))
            .env("ROBOT_ID", robot_id.to_string())
            .env("ROBOT_DATA_DIR", &data)
            .env("CONDUIT_BROKER_HOST", "127.0.0.1")
            .env("CONDUIT_BROKER_PORT", port.to_string())
            .env_remove("CONDUIT_BROKER_ADDRS")
            .env_remove("PROBE_TLS_CA")
            .env_remove("PROBE_TLS_CLIENT_CERT")
            .env_remove("PROBE_TLS_CLIENT_KEY")
            .stderr(said.try_clone().expect("the robot's log"))
            .stdout(said)
            .spawn()
            .expect("start robot-serve");
        let robot = Robot {
            child,
            model: model_path,
            data,
            log,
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
        let introductions = fleet
            .subscribe_announce()
            .expect("a conduit robot announces itself");
        let announced = introductions
            .recv_timeout(Duration::from_secs(30))
            .expect("robot-serve's announcement");
        let boot = announced.boot_id.clone();
        let (notice, bytes) = handed;
        let files = serve_layout(bytes);
        let layout = LayoutRef {
            map: notice.map.clone(),
            hash: notice.hash.clone(),
        };
        let init = InitRobot {
            robot_id,
            boot_id: boot.clone(),
            fleet_epoch: "epoch-1".into(),
            reclaim: Vec::new(),
            layout_current: Some(BundleNotice {
                url: format!("http://{files}/files/v1/layout/{}", notice.hash),
                ..notice
            }),
            layout_next: None,
            emergency_stop: false,
            paused: false,
            fleet_clock_ms: 0,
            not_ready: Vec::new(),
            layout_generation: 0,
            robot_settings_generation: u64::from(settings.is_some()),
            robot_settings_hash: String::new(),
            robot_settings: settings,
        };
        let _ = fleet.init(&init);
        let mut linked = Self {
            robot,
            fleet,
            states,
            events,
            introductions,
            first_told_ms: announced.announced_at_ms,
            init,
            announced,
            peer,
            layout,
        };
        linked.await_state("with this boot handed over", |s| {
            s.handover.handover_boot_id.as_deref() == Some(boot.as_str())
        });
        let planned = linked.layout.clone();
        linked.await_state("on the layout handed over", |s| {
            s.handover.layout_active
                == Some(LayoutSlot {
                    layout: Some(planned.clone()),
                })
        });
        linked
    }

    /// Pushes the host's memory down the lower axis, as the agent does: `used` of
    /// `total` bytes in use.
    fn push_host(&self, used: u64, total: u64) {
        use probe_proto::managedsw as pb;
        use probe_proto::managedsw::managed_software_service_client::ManagedSoftwareServiceClient;

        let runtime = tokio::runtime::Runtime::new().unwrap();
        let ack = runtime.block_on(async {
            let mut client =
                ManagedSoftwareServiceClient::connect(format!("http://127.0.0.1:{}", self.peer))
                    .await
                    .expect("the lower axis");
            client
                .push_host_health(pb::HostHealth {
                    request_id: "h".to_owned(),
                    memory_total_bytes: total,
                    memory_used_bytes: used,
                    ..pb::HostHealth::default()
                })
                .await
                .expect("pushed")
                .into_inner()
        });
        assert!(ack.accepted);
    }

    /// Asks the robot to stop down the lower axis, as the agent does, and waits for it
    /// to end its own sequence, its last commit included.
    fn stop(&mut self) {
        use probe_proto::managedsw as pb;
        use probe_proto::managedsw::managed_software_service_client::ManagedSoftwareServiceClient;

        let runtime = tokio::runtime::Runtime::new().unwrap();
        let ack = runtime.block_on(async {
            let mut client =
                ManagedSoftwareServiceClient::connect(format!("http://127.0.0.1:{}", self.peer))
                    .await
                    .expect("the lower axis");
            client
                .request_stop(pb::StopRequest {
                    request_id: "s".to_owned(),
                    package_name: "probe-robot".to_owned(),
                    intent: pb::Intent::Update as i32,
                    grace_secs: 15,
                })
                .await
                .expect("stop asked")
                .into_inner()
        });
        assert!(ack.accepted);
        let asked = Instant::now();
        while self.robot.child.try_wait().expect("child").is_none() {
            assert!(asked.elapsed() < Duration::from_secs(15), "still running");
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// `item` of the part named `part` as the robot's store committed it, zero when
    /// never counted.
    fn part_counter(&self, part: &str, item: &str) -> f64 {
        use probe_recording::MaintenanceStore;

        let store =
            probe_maintenance_sqlite::SqliteStore::open(self.robot.data.join("robot.sqlite"))
                .expect("the robot's store");
        let stored = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(store.load_counters())
            .expect("the counters");
        stored
            .counters
            .parts
            .iter()
            .find(|p| p.part.name == part)
            .and_then(|p| p.values.iter().find(|v| v.item == item))
            .map_or(0.0, |v| v.value)
    }

    /// The charges the robot's store holds, the newest first.
    fn charges(&self) -> Vec<probe_recording::ChargeRecord> {
        use probe_recording::MaintenanceStore;

        let store =
            probe_maintenance_sqlite::SqliteStore::open(self.robot.data.join("robot.sqlite"))
                .expect("the robot's store");
        tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(store.charges(10))
            .expect("the charges")
    }

    fn await_state(
        &mut self,
        what: &str,
        wanted: impl Fn(&RobotStateUpdated) -> bool,
    ) -> RobotStateUpdated {
        let deadline = Instant::now() + WORK_BOUND;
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
        let task = TaskSpec::new(Uuid::new_v4(), kind)
            .with_equipment(step)
            .with_route(Vec::new(), self.layout.clone());
        self.work_on(&task)
    }

    /// Sends `task` until the robot, once started up, takes it.
    fn work_on(&mut self, task: &TaskSpec) -> Uuid {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            match self.fleet.dispatch(task).unwrap() {
                AdapterAck::Accepted => return task.task_id,
                AdapterAck::Rejected { reason } if reason == INITIALIZING => {
                    assert!(Instant::now() <= deadline, "the robot never started up");
                    std::thread::sleep(Duration::from_millis(100));
                }
                other => panic!("the robot refused the work: {other:?}"),
            }
        }
    }

    /// Sets the model's settings `json` on the robot as the fleet's update of
    /// `generation`.
    fn set(&mut self, json: serde_json::Value, generation: u64) {
        let settings = model_settings(json);
        let _ = self.fleet.sync(&SyncRobot {
            robot_id: self.init.robot_id,
            hash: settings.hash(),
            scope: SyncScope::RobotSettings { settings },
            fleet_epoch: self.init.fleet_epoch.clone(),
            generation,
        });
    }

    /// Waits for task `task` to fail, and returns its error and the handshake's
    /// failure.
    fn failed(&mut self, task: Uuid) -> (String, Option<HandshakeFailure>) {
        let deadline = Instant::now() + WORK_BOUND;
        loop {
            assert!(Instant::now() <= deadline, "task {task} did not fail");
            match self.events.recv_timeout(Duration::from_millis(200)) {
                Ok(RobotTaskEvent::TaskFailed {
                    task_id,
                    error,
                    handshake,
                    ..
                }) if task_id == task => return (error, handshake),
                Ok(RobotTaskEvent::TaskCompleted { task_id, .. }) if task_id == task => {
                    panic!("task {task} was done")
                }
                _ => {}
            }
        }
    }

    /// Waits for task `task` to be done, and returns what the robot then reports.
    fn done(&mut self, task: Uuid) -> RobotStateUpdated {
        let deadline = Instant::now() + WORK_BOUND;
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

/// The robot settings that set the model's `json` alone.
fn model_settings(json: serde_json::Value) -> RobotSettings {
    RobotSettings {
        model: serde_json::from_value(json).expect("settings"),
        ..RobotSettings::default()
    }
}

/// The name the fleet gives the route `task` dispatches, which every release
/// of it carries.
fn route_hash_of(task: &TaskSpec) -> String {
    probe_fleet_interface::route_hash(
        task.layout.as_ref(),
        task.starts_on_link,
        task.rejoin,
        &task.route,
    )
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
            linked.announced.capabilities.iter().any(|c| c == fitted),
            "announces {fitted}: {:?}",
            linked.announced.capabilities
        );
    }
    assert!(linked.names(features::TRANSFER_STAY_DOCKED));
    assert!(!linked.names(features::PAYLOAD_SLOTS) && linked.announced.slots.is_empty());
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

/// A robot of two slots moves each payload in and out of the slot its task names, and says
/// of each what its own sensor reads. It takes both on without leaving the dock between.
#[test]
fn a_robot_of_two_slots_works_the_one_each_task_names() {
    let [transfer, load, _] = seeded_bodies();
    let one = model(400, "normal");
    let conveyor = |side: &str| {
        format!(
            "[[deck]]
slot = \"{side}\"
id = \"conveyor-{side}\"
type = \"virtual_conveyor\"
transfer_ms = 400

"
        )
    };
    let (head, rest) = one.split_once("[attachment]").expect("an attachment");
    let (_, tail) = rest.split_once("[[transfer_sides]]").expect("its faces");
    let deck = conveyor("left") + &conveyor("right");
    let model = format!("{head}{deck}[[transfer_sides]]{tail}");
    let mut linked = Linked::start("two-slots", &model);
    assert!(linked.names(features::TRANSFER_STAY_DOCKED));
    assert!(linked.names(features::PAYLOAD_SLOTS));
    assert_eq!(linked.announced.slots, ["left", "right"]);
    let loads = |state: &RobotStateUpdated| -> Vec<(String, Option<bool>)> {
        let slots = state.slot_loads.iter();
        slots.map(|s| (s.slot.clone(), s.load)).collect()
    };
    let both = |left, right| {
        let slots = [("left", left), ("right", right)];
        slots
            .map(|(slot, load): (&str, bool)| (slot.to_owned(), Some(load)))
            .to_vec()
    };
    linked.await_state("with both read", |s| loads(s) == both(false, false));
    let of = |body: &ProtocolBody, direction, slot: &str| EquipmentStep {
        slot: Some(slot.into()),
        ..step(body.clone(), direction)
    };
    let (receive, deliver) = (TransferDirection::Receive, TransferDirection::Deliver);
    // The second follows on in the dock the first is told to stay in.
    for (kind, body, direction, slot, stays, left, right) in [
        ("pick", &transfer, receive, "right", true, false, true),
        ("pick", &transfer, receive, "left", false, true, true),
        ("drop", &load, deliver, "right", false, true, false),
    ] {
        let mut step = of(body, direction, slot);
        step.protocol.as_mut().expect("a protocol").body.follow_on = true;
        step.already_docked = slot == "left";
        let route = step.already_docked.then(|| "N1".to_owned());
        let mut task = TaskSpec::new(Uuid::new_v4(), kind)
            .with_equipment(step)
            .with_route(route.into_iter().collect(), linked.layout.clone());
        task.stay_docked = stays;
        linked.work_on(&task);
        let ended = linked.done(task.task_id);
        assert_eq!(loads(&ended), both(left, right), "{kind} {slot}");
        assert_eq!(ended.load, Some(left || right), "{kind} {slot}");
        let docked = (ended.x - 0.6).abs() < 0.05;
        assert_eq!(docked, stays, "{kind} {slot} ended at {}", ended.x);
    }
}

/// How a precise leg is driven, as the fleet set it, is what the robot drives a dock by:
/// creeping the whole way in, it never goes faster than the creep speed set.
#[test]
fn a_robot_drives_a_dock_by_the_precise_drive_set_on_it() {
    let [transfer, _, _] = seeded_bodies();
    let settings = model_settings(serde_json::json!({
        "precise_drive": { "approach_zone_mm": 2_000, "creep_mmps": 100 },
    }));
    let mut linked = Linked::start_full(
        "precise",
        &model(400, "normal"),
        false,
        layout(),
        Some(settings),
    );
    let pick = linked.work("pick", step(transfer, TransferDirection::Receive));
    let fastest = std::cell::Cell::new(0.0_f64);
    linked.await_state("with the payload aboard", |s| {
        fastest.set(fastest.get().max(s.velocity.abs()));
        s.completed_tasks.contains(&pick)
    });
    let fastest = fastest.get();
    assert!((0.05..=0.105).contains(&fastest), "{fastest} m/s");
}

/// The faces set anew on a robot at work wait for the work to end and the payload it
/// took in to be set down, both by the faces the work was judged by. Then the robot tells
/// its fleet of them.
#[test]
fn a_robot_at_work_changes_its_faces_and_tells_them_once_it_stands_empty() {
    let [transfer, load, _] = seeded_bodies();
    let mut linked = Linked::start("faces", &model(1_500, "normal"));
    let pick = linked.work("pick", step(transfer, TransferDirection::Receive));
    linked.set(
        serde_json::json!({ "faces": { "transfer_mrad": [0, 1_571] } }),
        1,
    );
    linked.await_state("docked", |s| s.x > 0.55);
    let told = linked.told_anew(Duration::ZERO);
    assert_eq!(told, None, "told of nothing while at work");
    linked.done(pick);
    let told = linked.told_anew(Duration::from_millis(500));
    assert_eq!(told, None, "nor with the payload aboard");
    let drop = linked.work("drop", step(load, TransferDirection::Deliver));
    assert_eq!(linked.done(drop).load, Some(false), "set down");
    assert_eq!(told_faces(&linked), [0, 1_571]);
}

/// The faces the robot tells its fleet of as it announces itself anew.
fn told_faces(linked: &Linked) -> Vec<i32> {
    let told = linked
        .told_anew(Duration::from_secs(30))
        .expect("announced again");
    assert_eq!(told.boot_id, linked.init.boot_id, "the same boot");
    told.drive.expect("how it drives").transfer_sides_mrad
}

/// A robot refuses a dock no face set on it turns into. The handover its fleet answers
/// the faces with leaves the task the robot has taken meanwhile as it is.
#[test]
fn a_robot_docks_by_the_faces_set_and_works_on_as_its_fleet_answers_them() {
    use probe_fleet_interface::equipment::dock_refusal::TRANSFER_SIDE_AWAY;

    let [transfer, _, _] = seeded_bodies();
    let mut linked = Linked::start("faces-set", &model(1_500, "normal"));
    linked.set(
        serde_json::json!({ "faces": { "transfer_mrad": [3_142] } }),
        1,
    );
    assert_eq!(told_faces(&linked), [3_142]);
    let away = TaskSpec::new(Uuid::new_v4(), "pick")
        .with_equipment(step(transfer.clone(), TransferDirection::Receive))
        .with_route(Vec::new(), linked.layout.clone());
    assert_eq!(
        linked.fleet.dispatch(&away).unwrap(),
        AdapterAck::Rejected {
            reason: TRANSFER_SIDE_AWAY.into()
        }
    );

    linked.set(
        serde_json::json!({ "faces": { "transfer_mrad": [0, 1_571] } }),
        2,
    );
    assert_eq!(told_faces(&linked), [0, 1_571]);
    let pick = linked.work("pick", step(transfer, TransferDirection::Receive));
    let answer = InitRobot {
        robot_settings: None,
        ..linked.init.clone()
    };
    linked.fleet.init(&answer).unwrap();
    assert_eq!(linked.done(pick).load, Some(true), "worked through");
}

/// A drop starts on the fleet's word on the load and ends on the robot's own: once
/// the handshake begins the payload may move, so the limits the robot reports
/// follow its sensor, empty after the drop, not the payload the task named.
#[test]
fn a_drop_hands_the_load_back_to_the_robots_own_sensor() {
    use probe_fleet_interface::LimitSource;

    let [transfer, load, _] = seeded_bodies();
    let drive: probe_fleet_interface::DriveSettings = serde_json::from_value(serde_json::json!({
        "tuned": {},
        "loads": [
            { "payload": "glass", "weight_kg": 0.0, "pinned": { "limits": { "speed_mps": 0.3 } } },
            { "payload": "tote", "weight_kg": 0.0, "pinned": { "limits": { "speed_mps": 1.0 } } }
        ]
    }))
    .unwrap();
    let settings = probe_fleet_interface::RobotSettings {
        drive: Some(Box::new(drive)),
        ..Default::default()
    };
    let mut linked = Linked::start_full(
        "aboard",
        &model(400, "normal"),
        false,
        layout(),
        Some(settings),
    );
    let speed_source = |s: &RobotStateUpdated| {
        s.drive_limits
            .as_ref()
            .and_then(|d| d.axes.speed_mps.as_ref())
            .map(|limit| limit.source.clone())
    };
    let pick = linked.work("pick", step(transfer, TransferDirection::Receive));
    assert_eq!(
        linked.done(pick).load,
        Some(true),
        "the payload is on the robot"
    );

    let mut drop = TaskSpec::new(Uuid::new_v4(), "drop")
        .with_equipment(step(load, TransferDirection::Deliver))
        .with_route(Vec::new(), linked.layout.clone());
    drop.load = LoadAboard::Laden(vec![AboardPayload::named("tote")]);
    let drop = linked.work_on(&drop);
    assert_eq!(
        linked.done(drop).load,
        Some(false),
        "the payload is handed over"
    );
    linked.await_state("driving by its own empty sensor", |s| {
        speed_source(s) == Some(LimitSource::Hardware)
    });
}

/// After a pick, which leaves the robot driving by the strictest of the payloads
/// it may carry, a drop that names the payload picked docks from the node the
/// robot stands at by that payload's limits: the payload moves only once the
/// transfer begins, not as the robot drives into the dock.
#[test]
fn a_drop_naming_the_payload_picked_drives_by_its_limits() {
    use probe_fleet_interface::LimitSource;

    let [transfer, load, _] = seeded_bodies();
    let drive: probe_fleet_interface::DriveSettings = serde_json::from_value(serde_json::json!({
        "tuned": {},
        "loads": [
            { "payload": "glass", "weight_kg": 0.0, "pinned": { "limits": { "speed_mps": 0.3 } } },
            { "payload": "tote", "weight_kg": 0.0, "pinned": { "limits": { "speed_mps": 1.0 } } }
        ]
    }))
    .unwrap();
    let settings = probe_fleet_interface::RobotSettings {
        drive: Some(Box::new(drive)),
        ..Default::default()
    };
    let mut linked = Linked::start_full(
        "named-drop",
        &model(400, "normal"),
        false,
        layout(),
        Some(settings),
    );
    let speed_source = |s: &RobotStateUpdated| {
        s.drive_limits
            .as_ref()
            .and_then(|d| d.axes.speed_mps.as_ref())
            .map(|limit| limit.source.clone())
    };
    let pick = linked.work("pick", step(transfer, TransferDirection::Receive));
    assert_eq!(linked.done(pick).load, Some(true));
    linked.await_state("driving by the strictest payload once picked", |s| {
        speed_source(s)
            == Some(LimitSource::Pinned {
                payload: "glass".into(),
            })
    });

    let mut drop = TaskSpec::new(Uuid::new_v4(), "drop")
        .with_equipment(step(load, TransferDirection::Deliver))
        .with_route(Vec::new(), linked.layout.clone());
    drop.load = LoadAboard::Laden(vec![AboardPayload::named("tote")]);
    let drop = linked.work_on(&drop);
    let driving = linked.await_state("driving into the dock", |s| {
        s.executing_task == Some(drop) && s.velocity > 0.0
    });
    assert_eq!(
        speed_source(&driving),
        Some(LimitSource::Pinned {
            payload: "tote".into()
        })
    );
    assert_eq!(linked.done(drop).load, Some(false));
}

/// Runs a pick that names `tote` aboard on a robot whose equipment behaves as
/// `scenario` says, until the handshake fails, and returns the phase it failed
/// in and the source of the speed limit the robot drives by once idle again.
fn named_pick_failing(
    scenario: &str,
) -> (TransferPhase, Option<probe_fleet_interface::LimitSource>) {
    let [transfer, _, _] = seeded_bodies();
    let drive: probe_fleet_interface::DriveSettings = serde_json::from_value(serde_json::json!({
        "tuned": {},
        "loads": [
            { "payload": "glass", "weight_kg": 0.0, "pinned": { "limits": { "speed_mps": 0.3 } } },
            { "payload": "tote", "weight_kg": 0.0, "pinned": { "limits": { "speed_mps": 1.0 } } }
        ]
    }))
    .unwrap();
    let settings = probe_fleet_interface::RobotSettings {
        drive: Some(Box::new(drive)),
        ..Default::default()
    };
    // Named apart by scenario: a model file each, the tests running side by side.
    let mut linked = Linked::start_full(
        &format!("named-failing-{}", scenario.replace(':', "-")),
        &model(400, scenario),
        false,
        layout(),
        Some(settings),
    );
    let mut pick = TaskSpec::new(Uuid::new_v4(), "pick")
        .with_equipment(step(transfer, TransferDirection::Receive))
        .with_route(Vec::new(), linked.layout.clone());
    pick.load = LoadAboard::Laden(vec![AboardPayload::named("tote")]);
    let pick = linked.work_on(&pick);
    let failure = linked
        .failed(pick)
        .1
        .expect("the handshake's failure rides with the ending");
    // The frames queued meanwhile go back to before the pick, when the robot stood
    // idle with no load named: only those sent from here on report after it.
    while linked.states.try_recv().is_ok() {}
    linked.await_state("idle again", |s| s.executing_task.is_none());
    let source = |s: &RobotStateUpdated| {
        s.drive_limits
            .as_ref()
            .and_then(|d| d.axes.speed_mps.as_ref())
            .map(|limit| limit.source.clone())
    };
    // A frame sent after that one, not one queued from before the pick began, and
    // one no alarm holds slower: the report names only the lowest limit, and an
    // alarm a slow host raises beside the load, such as a device answering late,
    // would hide the load's.
    let idle = linked.await_state("a frame on, no alarm lowering the speed", |s| {
        s.executing_task.is_none()
            && source(s) != Some(probe_fleet_interface::LimitSource::AlarmGrade)
    });
    let source = source(&idle);
    (failure.phase, source)
}

/// A handshake that fails before its transfer begins moved no payload: the
/// robot goes on driving by the load its task named.
#[test]
fn a_handshake_failing_before_the_payload_moves_keeps_the_load_named() {
    use probe_fleet_interface::LimitSource;

    let (phase, source) = named_pick_failing("error:4");
    assert_eq!(phase, TransferPhase::Before);
    assert_eq!(
        source,
        Some(LimitSource::Pinned {
            payload: "tote".into()
        })
    );
}

/// A handshake that fails once its transfer has moved the payload, wherever it
/// left it: the load its task named no longer holds, and the robot drives by
/// what it may be carrying, its sensor first.
#[test]
fn a_handshake_failing_once_the_payload_moved_drops_the_load_named() {
    use probe_fleet_interface::LimitSource;

    // Back at the entry node: in the dock it would stop for a person, the stop's own limit
    // hiding the load's.
    let (phase, source) = named_pick_failing("stall:9");
    assert_eq!(phase, TransferPhase::After);
    assert_ne!(
        source,
        Some(LimitSource::Pinned {
            payload: "tote".into()
        })
    );
}

/// A route that ends in a dock is reported node by node into it: the entry node
/// once the path there is driven, and the contact node once the handshake's
/// docking has driven in.
#[test]
fn a_route_into_a_dock_is_reported_up_to_its_contact_node() {
    let [transfer, _, _] = seeded_bodies();
    let mut linked = Linked::start("route-dock", &model(1_000, "normal"));
    let route = ["N0", "N1"].map(String::from).to_vec();
    let task = TaskSpec::new(Uuid::new_v4(), "pick")
        .with_equipment(step(transfer, TransferDirection::Receive))
        .with_route(route, linked.layout.clone());
    let pick = linked.work_on(&task);
    let docked = linked.await_state("docked on the contact node", |s| {
        s.executing_task == Some(pick) && s.route_next == Some(2)
    });
    assert!(docked.x > 0.3, "in the dock: {}", docked.x);
    let picked = linked.done(pick);
    assert_eq!(picked.load, Some(true), "the pick went through");
}

/// Released only up to a dock's entry node, the robot stands there on its task,
/// on its way and not working: the handshake has not begun, so none of its stages
/// can time out while traffic holds the robot. Released up to the contact node, it
/// docks and the pick goes through.
#[test]
fn a_dock_handshake_waits_until_the_route_is_released_to_the_contact_node() {
    let [transfer, _, _] = seeded_bodies();
    let mut linked = Linked::start("release-dock", &model(400, "normal"));
    let route = ["N0", "N1"].map(String::from).to_vec();
    let mut task = TaskSpec::new(Uuid::new_v4(), "pick")
        .with_equipment(step(transfer, TransferDirection::Receive))
        .with_route(route, linked.layout.clone());
    task.released_until = Some(0);
    let pick = linked.work_on(&task);
    linked.await_state("on the pick", |s| s.executing_task == Some(pick));
    std::thread::sleep(Duration::from_secs(3));
    let held = std::iter::from_fn(|| linked.states.try_recv().ok())
        .last()
        .expect("states while held");
    assert_eq!(held.executing_task, Some(pick), "still on the pick");
    assert!(held.x < 0.1, "short of the dock: {}", held.x);
    assert_eq!(held.run_state, RobotRunState::Navigating, "not working");
    assert!(!linked.stands_docked(), "no docking began");

    linked
        .fleet
        .interrupt(&Interrupt::Release {
            task_id: pick,
            attempt: task.attempt,
            revision: 1,
            released_until: 1,
            released_beyond_mm: 0,
            route_hash: route_hash_of(&task),
        })
        .unwrap();
    let picked = linked.done(pick);
    assert_eq!(picked.load, Some(true), "the pick went through");
}

#[test]
fn a_cancel_while_the_robot_is_in_a_handshake_is_refused_and_the_handshake_ends() {
    let [transfer, _, _] = seeded_bodies();
    // A conveyor slow enough to cancel in the middle of the transfer.
    let mut linked = Linked::start("cancel", &model(3_000, "normal"));

    let pick = linked.work("pick", step(transfer, TransferDirection::Receive));
    linked.await_state("on the pick", |s| s.executing_task == Some(pick));
    // Every step waits for the equipment's round trip, so the docking is a few
    // hundred ms in; the conveyor's 3 s leaves the transfer running long after.
    let on_pick = std::time::Instant::now();
    while !linked.stands_docked() && on_pick.elapsed() < Duration::from_secs(2) {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        linked.stands_docked(),
        "the dock marker stands in the handshake"
    );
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
    assert!(!linked.stands_docked(), "driven out, the marker is gone");
}

/// The last release step timing out at the entry node, after the payload came
/// aboard, ends the handshake in the cycle it times out, its lines already down:
/// the step's alarm is settled as soon as it is raised, and still a frame carries
/// it once, so the fleet hears of it.
#[test]
fn a_step_timing_out_at_the_entry_node_after_the_transfer_is_reported_once() {
    const CODE: &str = "PIO_TIMEOUT_RECEIVE_09";
    let [transfer, _, _] = seeded_bodies();
    let mut linked = Linked::start("entry-timeout", &model(400, "stall:8"));
    let pick = linked.work("pick", step(transfer, TransferDirection::Receive));
    let deadline = Instant::now() + WORK_BOUND;
    let (mut carried, mut cleared, mut failed_at) = (false, false, None);
    while !cleared {
        assert!(
            Instant::now() <= deadline,
            "carried {carried}, failed {failed_at:?}"
        );
        if let Ok(RobotTaskEvent::TaskFailed {
            task_id, handshake, ..
        }) = linked.events.try_recv()
            && task_id == pick
        {
            let failure = handshake.expect("the handshake's failure");
            assert_eq!((failure.stage, failure.phase), (9, TransferPhase::After));
            failed_at = Some(Instant::now());
        }
        if let Ok(state) = linked.states.recv_timeout(Duration::from_millis(200)) {
            let has = state.alarms.iter().any(|a| a.code == CODE);
            carried |= has;
            cleared = carried && !has;
        }
        if let Some(at) = failed_at {
            assert!(
                at.elapsed() < Duration::from_secs(10),
                "no frame carried {CODE}"
            );
        }
    }
}

#[test]
fn a_failed_handshake_ends_the_task_with_where_it_failed() {
    let [transfer, _, _] = seeded_bodies();
    let mut linked = Linked::start("error", &model(400, "error:4"));

    let pick = linked.work("pick", step(transfer, TransferDirection::Receive));
    let deadline = Instant::now() + WORK_BOUND;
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

/// `model` with the robot starting on the dock's link, `x` m past its entry node.
fn started_in_the_dock(model: &str, x: f64) -> String {
    let placed = model.replace(
        "level = \"localization\"\n",
        &format!("level = \"localization\"\nstart = {{ x = {x}, y = 0.0, theta = 0.0 }}\n"),
    );
    assert_ne!(placed, model, "the model's simulation section");
    placed
}

/// Sends a `kind` task at `step` to a robot that stands on the link into the dock, by the way
/// out to the entry node and in again as the fleet routes it, and returns what the robot
/// reports once done, having seen it reach the entry node before it worked in the dock.
fn worked_by_the_way_out(
    linked: &mut Linked,
    kind: &str,
    step: EquipmentStep,
) -> RobotStateUpdated {
    let route = ["N1", "N0", "N1"].map(String::from).to_vec();
    let mut task = TaskSpec::new(Uuid::new_v4(), kind)
        .with_equipment(step)
        .with_route(route, linked.layout.clone());
    task.starts_on_link = true;
    let work = linked.work_on(&task);
    let out = linked.await_state("back out at the entry node", |s| {
        s.executing_task == Some(work) && s.x < 0.05
    });
    assert!(!out.completed_tasks.contains(&work), "before the work");
    linked.await_state("in the dock", |s| {
        s.executing_task == Some(work) && s.x > 0.55
    });
    linked.done(work)
}

/// A robot stopped on the link into a dock does the whole of a pick, a drop or a charge there: it
/// backs out to the entry node, comes in again and works the equipment to the end. So it does
/// from just past the entry node and from just off the contact node.
#[test]
fn a_robot_stopped_in_the_dock_does_its_work_there_by_the_way_out() {
    std::thread::scope(|scope| {
        for x in [0.22, 0.3, 0.38] {
            scope.spawn(move || {
                let [transfer, _, _] = seeded_bodies();
                let model = started_in_the_dock(&model(400, "normal"), x);
                let mut linked = Linked::start(&format!("in-dock-pick-{x}"), &model);
                let pick = step(transfer, TransferDirection::Receive);
                let picked = worked_by_the_way_out(&mut linked, "pick", pick);
                assert_eq!(picked.load, Some(true), "from {x}: the payload is aboard");
            });
            scope.spawn(move || {
                let [_, load, _] = seeded_bodies();
                let laden = model(400, "normal")
                    .replace("transfer_ms = 400\n", "transfer_ms = 400\nloaded = true\n");
                let model = started_in_the_dock(&laden, x);
                let mut linked = Linked::start(&format!("in-dock-drop-{x}"), &model);
                linked.await_state("laden", |s| s.load == Some(true));
                let drop = step(load, TransferDirection::Deliver);
                let dropped = worked_by_the_way_out(&mut linked, "drop", drop);
                assert_eq!(dropped.load, Some(false), "from {x}: handed over");
            });
            scope.spawn(move || {
                let model = started_in_the_dock(&charging_model("normal", 0.9, 0.0005), x);
                let mut linked = Linked::start(&format!("in-dock-charge-{x}"), &model);
                let charged = worked_by_the_way_out(&mut linked, "charge", charge_step());
                assert!(charged.battery > Some(0.99), "from {x}: {charged:?}");
            });
        }
    });
}

#[test]
fn a_robot_with_a_charge_contactor_charges_at_a_charger_until_its_battery_is_full() {
    let mut linked = Linked::start("charge", &charging_model("normal", 0.9, 0.0005));
    // The fleet sends a charge over the robot's PIO only to a robot announcing it.
    assert!(
        linked
            .announced
            .capabilities
            .iter()
            .any(|c| c == capability::CHARGE_CONTACTOR),
        "announces {}: {:?}",
        capability::CHARGE_CONTACTOR,
        linked.announced.capabilities
    );
    // The charge starts from the level the model gives it, which the robot says once
    // its battery management is read.
    linked.await_state("with the battery read", |s| {
        s.battery.is_some_and(|soc| soc < 0.95)
    });

    let charge = linked.work("charge", charge_step());
    let charged = linked.done(charge);
    assert!(charged.battery > Some(0.99), "full: {:?}", charged.battery);
    assert!(
        charged.x.abs() < 0.05,
        "back at the contact node: {}",
        charged.x
    );

    // Stopped within the minute a charge may still go on, it is saved under way.
    linked.stop();
    let recorded = linked.charges();
    assert_eq!(recorded.len(), 1, "{recorded:?}");
    let record = &recorded[0];
    assert_eq!(record.end, probe_recording::ChargeEnd::UnderWay);
    assert!(record.charge_ah > 0.0 && record.flow_s > 0.0, "{record:?}");
    assert!(
        record.start_soc < 0.95 && record.end_soc > 0.99,
        "{record:?}"
    );
    assert!(record.started_ms <= record.ended_ms, "{record:?}");
    // The charge contactor closed for it, counted under the bank's name.
    assert!(linked.part_counter("mc", "charge_closes") >= 1.0);
}

/// A layout of a straight link, a quarter circle of radius 1 m turning left and a
/// straight link, joined along their tangents, from `N0` at the origin.
fn curved_layout() -> (BundleNotice, Vec<u8>) {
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
    let link = |from: &str, to: &str, trajectory| LayoutLink {
        id: format!("{from}-{to}"),
        from: from.into(),
        to: to.into(),
        speed_limit: None,
        cost: None,
        drive: Some(LinkDrive {
            orientation: 0.0,
            ..LinkDrive::default()
        }),
        enabled: true,
        trajectory,
    };
    let arc = probe_math::nurbs::Nurbs::arc([1.0, 0.0], 0.0, [2.0, 1.0]);
    let bundle = LayoutBundle {
        format: LAYOUT_FORMAT.into(),
        map: "f1".into(),
        frame: LAYOUT_FRAME.into(),
        nodes: vec![
            node("N0", 0.0, 0.0),
            node("N2", 1.0, 0.0),
            node("N3", 2.0, 1.0),
            node("N4", 2.0, 2.5),
        ],
        links: vec![
            link("N0", "N2", None),
            link("N2", "N3", arc),
            link("N3", "N4", None),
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

/// The robot says it follows curves, and drives a path along a link drawn as one
/// to its end, round the bend rather than across it.
#[test]
fn a_robot_drives_a_path_along_a_curved_link() {
    let mut linked = Linked::start_on("curve", &model(400, "normal"), false, curved_layout());
    let drive = linked.announced.drive.as_ref();
    let follows = drive.is_some_and(|drive| drive.follows_curves);
    assert!(follows, "a model with [curve_drive] says so");
    let route = ["N0", "N2", "N3", "N4"].map(String::from).to_vec();
    let task = TaskSpec::new(Uuid::new_v4(), "navigate").with_route(route, linked.layout.clone());
    let started = Instant::now();
    let id = linked.work_on(&task);
    // Every report from inside the bend's square lies on the bend, not on the chord
    // a straight drive from N2 to N3 would take.
    let mut on_bend = 0;
    // How far along the route each report on the task says the robot has got, and
    // the fastest it says it moved.
    let mut along = Vec::new();
    let mut fastest: f64 = 0.0;
    let done = loop {
        assert!(started.elapsed() < WORK_BOUND, "the path did not end");
        if let Ok(RobotTaskEvent::TaskFailed { task_id, error, .. }) = linked.events.try_recv() {
            panic!("task {task_id} failed: {error}");
        }
        let state = linked.await_state("on the way", |_| true);
        if state.executing_task == Some(id) {
            if along.last() != Some(&state.route_next) {
                along.push(state.route_next);
            }
            fastest = fastest.max(state.velocity);
        }
        if (1.05..1.95).contains(&state.x) && (0.05..0.95).contains(&state.y) {
            let off = (state.x - 1.0).hypot(state.y - 1.0) - 1.0;
            assert!(
                off.abs() < 0.03,
                "off the bend at ({}, {})",
                state.x,
                state.y
            );
            on_bend += 1;
        }
        if state.completed_tasks.contains(&id) && state.executing_task.is_none() {
            break state;
        }
    };
    assert!(on_bend > 0, "reported from the bend");
    // N0 is where the robot stands: past it on the first tick, so at most a report
    // sent before that tick names it.
    assert!(
        matches!(along.as_slice(), [Some(0), Some(1), ..] | [Some(1), ..]),
        "past the node it stands on: {along:?}"
    );
    assert!(
        along.windows(2).all(|w| w[0] < w[1]) && along.contains(&Some(3)),
        "node by node: {along:?}"
    );
    assert!(fastest > 0.1, "the speed it measured: {fastest}");
    assert_eq!(done.route_next, None, "no task, no route");
    assert!(done.velocity.abs() < 1e-9, "at rest: {}", done.velocity);
    assert!(
        (done.x - 2.0).hypot(done.y - 2.5) < 0.2,
        "at the end: ({}, {})",
        done.x,
        done.y
    );
}

/// A charge the fleet keeps on the charger ends with the robot on it, not driven out.
#[test]
fn a_charge_the_fleet_keeps_on_the_charger_ends_with_the_robot_on_it() {
    let mut linked = Linked::start("charge-stay", &charging_model("normal", 0.9, 0.0005));
    let mut task = TaskSpec::new(Uuid::new_v4(), "charge")
        .with_equipment(charge_step())
        .with_route(Vec::new(), linked.layout.clone());
    task.stay_docked = true;
    let charge = linked.work_on(&task);
    let charged = linked.done(charge);
    assert!(charged.battery > Some(0.99), "full: {:?}", charged.battery);
    assert!(charged.x > 0.3, "on the charger: {}", charged.x);
}

/// The check after the charge as `state` shows it: its one step's state and code.
fn after_charge(state: &RobotStateUpdated) -> (CheckStepState, Option<String>) {
    let check = state
        .self_check
        .as_ref()
        .expect("a frame carries the check");
    assert_eq!(
        (check.occasion, check.finished),
        (CheckOccasion::AfterCharge, true)
    );
    let [step] = check.steps.as_slice() else {
        panic!("one step: {:?}", check.steps);
    };
    assert_eq!(step.item, CheckItem::ChargeContactorOpen);
    (step.state, step.code.clone())
}

/// A robot that checks its charge contactor after a charge drives out once it reads
/// open, and raises nothing for it.
#[test]
fn a_robot_checking_its_charge_contactor_drives_out_once_it_reads_open() {
    let mut linked = Linked::start("charge-check", &checking_model("aux_feedback = true"));
    let charge = linked.work("charge", charge_step());
    let charged = linked.done(charge);
    assert!(charged.x.abs() < 0.05, "drove out: {}", charged.x);
    assert_eq!(
        after_charge(&charged),
        (CheckStepState::Passed, None),
        "the frame shows the check"
    );
    assert!(
        !charged
            .alarms
            .iter()
            .any(|a| a.code.starts_with("CONTACTOR_")),
        "{:?}",
        charged.alarms
    );
}

/// A charge contactor whose auxiliary contact hangs fails the check after the
/// charge: the charge is done, its alarm is up by the time the fleet hears so, and
/// it stands with the robot on the charger. A frame that told the fleet the robot
/// was idle with no alarm would let it take the next drive.
#[test]
fn a_charge_contactor_whose_aux_contact_hangs_keeps_the_robot_on_the_charger() {
    let mut linked = Linked::start("charge-hang", &checking_model("charge_aux_hangs = true"));
    let has = |s: &RobotStateUpdated| {
        s.alarms
            .iter()
            .any(|a| a.code == "CONTACTOR_AUX_FEEDBACK_MISMATCH")
    };
    let charge = linked.work("charge", charge_step());
    let ended = linked.done(charge);
    assert!(has(&ended), "up with the charge's end: {:?}", ended.alarms);
    assert_eq!(
        after_charge(&ended),
        (
            CheckStepState::Failed,
            Some("CONTACTOR_AUX_FEEDBACK_MISMATCH".to_owned())
        )
    );
    assert!(ended.x > 0.3, "on the charger: {}", ended.x);
    std::thread::sleep(Duration::from_secs(2));
    let later = linked.await_state("a moment later", |_| true);
    assert!(has(&later), "it stands: {:?}", later.alarms);
    assert!(later.x > 0.3, "still on the charger: {}", later.x);
}

/// A single-steer robot that checks its steering after a charge turns its wheel
/// either way and back on the charger, and drives out once the check passed: the
/// frame shows the check, and nothing is raised for it.
#[test]
fn a_robot_checking_its_steering_after_a_charge_drives_out_once_it_passed() {
    checks_its_steering_after_a_charge("steer-check", "\"steer\"", None);
}

/// As above, on a model whose file leaves the check off and whose fleet turns it on.
#[test]
fn a_fleet_turns_the_steering_check_after_a_charge_on() {
    let on = model_settings(serde_json::json!({ "after_charge": { "steer": true } }));
    checks_its_steering_after_a_charge("steer-set", "", Some(on));
}

/// Charges a single-steer robot whose file checks `after_charge` and which is handed
/// `settings`, and sees the steering check pass.
fn checks_its_steering_after_a_charge(
    name: &str,
    after_a_charge: &str,
    settings: Option<RobotSettings>,
) {
    let model = format!(
        "{}
[drive]
kinematics = \"SingleSteer\"
max_steer_deg = 90

[behavior_check]
after_charge = [{after_a_charge}]
",
        charging_model("normal", 0.9, 0.0005)
    );
    let mut linked = Linked::start_full(name, &model, false, layout(), settings);
    let charge = linked.work("charge", charge_step());
    let charged = linked.done(charge);
    assert!(charged.x.abs() < 0.05, "drove out: {}", charged.x);
    let check = charged
        .self_check
        .as_ref()
        .expect("a frame carries the check");
    assert_eq!(
        (check.occasion, check.finished),
        (CheckOccasion::AfterCharge, true)
    );
    let [step] = check.steps.as_slice() else {
        panic!("one step: {:?}", check.steps);
    };
    assert_eq!(
        (step.item, step.state, step.code.as_deref()),
        (CheckItem::SteerDirection, CheckStepState::Passed, None)
    );
    assert!(
        !charged.alarms.iter().any(|a| a.code.starts_with("STEER_")),
        "{:?}",
        charged.alarms
    );
}

/// A simulated double-steer robot whose model fails its rear wheel turns that
/// wheel the wrong way checking its steering after a charge: the check fails,
/// its alarm is up by the time the fleet hears the charge is done, and the robot
/// stays on the charger.
#[test]
fn a_robot_whose_model_reverses_a_steering_wheel_fails_its_check_on_the_charger() {
    let model = format!(
        "{}
[simulation.steer_fault]
wheel = 1
fault = \"reversed\"

[drive]
kinematics = \"DoubleSteer\"

[behavior_check]
after_charge = [\"steer\"]
",
        charging_model("normal", 0.9, 0.0005)
    );
    let mut linked = Linked::start("steer-reversed", &model);
    let charge = linked.work("charge", charge_step());
    let ended = linked.done(charge);
    let check = ended
        .self_check
        .as_ref()
        .expect("a frame carries the check");
    let [step] = check.steps.as_slice() else {
        panic!("one step: {:?}", check.steps);
    };
    assert_eq!(
        (step.item, step.state, step.code.as_deref()),
        (
            CheckItem::SteerDirection,
            CheckStepState::Failed,
            Some("STEER_CHECK_FAILED")
        )
    );
    assert!(
        ended.alarms.iter().any(|a| a.code == "STEER_CHECK_FAILED"),
        "up with the charge's end: {:?}",
        ended.alarms
    );
    assert!(ended.x > 0.3, "on the charger: {}", ended.x);
    std::thread::sleep(Duration::from_secs(2));
    let later = linked.await_state("a moment later", |_| true);
    assert!(
        later.alarms.iter().any(|a| a.code == "STEER_CHECK_FAILED"),
        "it stands: {:?}",
        later.alarms
    );
    assert!(later.x > 0.3, "still on the charger: {}", later.x);
}

#[test]
fn a_charge_the_fleet_cancels_ends_the_usual_way_out_as_cancelled() {
    // Charging slowly enough to cancel well before the battery is full.
    let mut linked = Linked::start("charge-cancel", &charging_model("normal", 0.5, 0.00001));
    let charge = linked.work("charge", charge_step());
    let start = linked.await_state("on the charge", |s| {
        s.executing_task == Some(charge) && s.battery.is_some()
    });
    let charging = linked.await_state("charging", |s| {
        s.battery > start.battery.map(|soc| soc + 0.0005)
    });
    assert!(charging.x > 0.3, "docked at the charger: {}", charging.x);
    assert_eq!(
        linked
            .fleet
            .interrupt(&Interrupt::CancelTask { task_id: charge })
            .unwrap(),
        AdapterAck::Accepted
    );
    let (error, handshake) = linked.failed(charge);
    assert_eq!((error.as_str(), handshake), (CANCELLED, None));
    let idle = linked.await_state("idle again", |s| s.executing_task.is_none());
    assert!(idle.x.abs() < 0.05, "drove out: {}", idle.x);
}

#[test]
fn a_charge_at_a_charger_that_never_answers_fails_its_handshake() {
    let mut linked = Linked::start("charge-silent", &charging_model("silent", 0.9, 0.0005));
    let charge = linked.work("charge", charge_step());
    let (error, handshake) = linked.failed(charge);
    assert_eq!(error, HANDSHAKE);
    let failure = handshake.expect("the handshake's failure rides with the ending");
    assert_eq!(failure.phase, TransferPhase::Before, "{failure:?}");
}

#[test]
fn a_robot_without_a_charge_contactor_refuses_a_charge() {
    let mut linked = Linked::start("no-contactor", &model(400, "normal"));
    assert!(
        !linked
            .announced
            .capabilities
            .iter()
            .any(|c| c == capability::CHARGE_CONTACTOR),
        "{:?}",
        linked.announced.capabilities
    );
    let task = TaskSpec::new(Uuid::new_v4(), "charge")
        .with_equipment(charge_step())
        .with_route(Vec::new(), linked.layout.clone());
    let deadline = Instant::now() + Duration::from_secs(30);
    let refused = loop {
        match linked.fleet.dispatch(&task).unwrap() {
            AdapterAck::Rejected { reason } if reason == INITIALIZING => {
                assert!(Instant::now() <= deadline, "the robot never started up");
                std::thread::sleep(Duration::from_millis(100));
            }
            other => break other,
        }
    };
    assert_eq!(
        refused,
        AdapterAck::Rejected {
            reason: "equipment: this robot has no charge contactor to charge with".into()
        }
    );
}

#[test]
fn a_robot_that_cannot_keep_its_data_reports_a_warning_and_still_works() {
    let [transfer, _, _] = seeded_bodies();
    let mut linked = Linked::start_with("no-data", &model(400, "normal"), true);
    let warned = linked.await_state("with the store's warning", |s| {
        s.alarms.iter().any(|a| a.code == "ROBOT_DATA_STORE_FAILED")
    });
    let store = warned
        .alarms
        .iter()
        .find(|a| a.code == "ROBOT_DATA_STORE_FAILED")
        .expect("the store's warning");
    assert_eq!(
        store.category,
        Some(AlarmCategory::System),
        "filed under the robot's own classification"
    );
    let pick = linked.work("pick", step(transfer, TransferDirection::Receive));
    assert_eq!(
        linked.done(pick).load,
        Some(true),
        "a Warning slows, not stops"
    );
}

#[test]
fn a_host_short_of_memory_is_reported_to_the_fleet_and_its_danger_refuses_work() {
    let [transfer, _, _] = seeded_bodies();
    let mut linked = Linked::start("host-memory", &model(400, "normal"));
    let has = |s: &RobotStateUpdated, code: &str| s.alarms.iter().any(|a| a.code == code);

    linked.push_host(9, 10);
    linked.await_state("with the host's Danger", |s| has(s, "HOST_MEMORY_DANGER"));
    let task = TaskSpec::new(Uuid::new_v4(), "pick")
        .with_equipment(step(transfer, TransferDirection::Receive))
        .with_route(Vec::new(), linked.layout.clone());
    let deadline = Instant::now() + Duration::from_secs(30);
    let refused = loop {
        match linked.fleet.dispatch(&task).unwrap() {
            AdapterAck::Rejected { reason } if reason == INITIALIZING => {
                assert!(Instant::now() <= deadline, "the robot never started up");
                std::thread::sleep(Duration::from_millis(100));
            }
            other => break other,
        }
    };
    assert_eq!(
        refused,
        AdapterAck::Rejected {
            reason: alarm_refusal("HOST_MEMORY_DANGER")
        }
    );

    linked.push_host(8, 10);
    let lower = linked.await_state("down to Warning", |s| {
        has(s, "HOST_MEMORY_WARNING") && !has(s, "HOST_MEMORY_DANGER")
    });
    assert!(!has(&lower, "HOST_MEMORY_CAUTION"), "one grade at a time");
    linked.push_host(1, 10);
    linked.await_state("clear", |s| {
        !s.alarms.iter().any(|a| a.code.starts_with("HOST_MEMORY"))
    });
}

/// A straight line from `N0`, where the robot starts, through `N1` and `N2` a metre
/// apart, a door standing between them, to `N3`.
fn door_layout() -> (BundleNotice, Vec<u8>) {
    let node = |id: &str, x: f64| LayoutNode {
        id: id.into(),
        x,
        y: 0.0,
        theta: 0.0,
        z: None,
        constraints: Vec::new(),
        service_point: false,
        enabled: true,
        arrival_radius: None,
    };
    let link = |from: &str, to: &str| LayoutLink {
        id: format!("{from}-{to}"),
        from: from.into(),
        to: to.into(),
        speed_limit: None,
        cost: None,
        drive: Some(LinkDrive {
            orientation: 0.0,
            ..LinkDrive::default()
        }),
        enabled: true,
        trajectory: None,
    };
    let bundle = LayoutBundle {
        format: LAYOUT_FORMAT.into(),
        map: "f1".into(),
        frame: LAYOUT_FRAME.into(),
        nodes: vec![
            node("N0", 0.0),
            node("N1", 1.0),
            node("N2", 2.0),
            node("N3", 3.0),
        ],
        links: vec![link("N0", "N1"), link("N1", "N2"), link("N2", "N3")],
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

/// The standard radio door between `N1` and `N2` of [`door_layout`].
fn door() -> DoorPass {
    DoorPass {
        equipment_id: "door-1".into(),
        port: "door-1-west".into(),
        before: "N1".into(),
        after: "N2".into(),
        protocol: PinnedProtocol::new(
            "p-door".into(),
            1,
            "RF".into(),
            false,
            probe_world::protocol::seeded_body(SEED, "Probe standard door RF").unwrap(),
        ),
        comm_id: Some("DOOR01".into()),
        retries: 0,
    }
}

/// A simulated robot passes the door on its route against the simulated door: it
/// stands in front of it while the leaf opens, drives through and on, and closes it
/// behind, leaving no door open and raising no alarm on the way.
#[test]
fn a_simulated_robot_passes_a_door_on_its_route() {
    let mut linked = Linked::start_on("door", &model(400, "normal"), false, door_layout());
    let route = ["N0", "N1", "N2", "N3"].map(String::from).to_vec();
    let task = TaskSpec::new(Uuid::new_v4(), "navigate")
        .with_route(route, linked.layout.clone())
        .with_doors(vec![door()]);
    // A leg that is not precise ends within its node's arrival radius.
    let reached =
        |x: f64, node: f64| (x - node).abs() <= probe_world::DEFAULT_NODE_ARRIVAL_RADIUS_M + 0.01;
    let started = Instant::now();
    let id = linked.work_on(&task);
    // When the robot was first and last seen at rest in front of the door.
    let mut at_the_door: Option<(Instant, Instant)> = None;
    let done = loop {
        assert!(started.elapsed() < WORK_BOUND, "the pass did not end");
        if let Ok(RobotTaskEvent::TaskFailed {
            task_id,
            error,
            door,
            ..
        }) = linked.events.try_recv()
        {
            panic!("task {task_id} failed: {error} {door:?}");
        }
        let state = linked.await_state("on the way", |_| true);
        assert!(
            state.doors_left_open.is_empty(),
            "a door left open: {:?}",
            state.doors_left_open
        );
        assert!(
            !state.alarms.iter().any(|a| a.code.contains("DOOR")),
            "a door alarm: {:?}",
            state.alarms
        );
        if state.executing_task == Some(id) && reached(state.x, 1.0) && state.velocity.abs() < 1e-3
        {
            let now = Instant::now();
            at_the_door = Some((at_the_door.map_or(now, |(first, _)| first), now));
        }
        if state.completed_tasks.contains(&id) && state.executing_task.is_none() {
            break state;
        }
    };
    let (first, last) = at_the_door.expect("it stood in front of the door at N1");
    // Reports arrive every 100 ms or so, so the wait shows a little shorter.
    assert!(
        last - first >= Duration::from_millis(probe_handshake::sim::DOOR_OPEN_MS - 300),
        "it waited {:?} for the leaf to open",
        last - first
    );
    assert!(reached(done.x, 3.0), "at the end: {}", done.x);
}

/// The route through a door released a node at a time: released none of it, the
/// robot stays where it starts though the piece to the door lies ahead; released
/// up to the node before the door, it stands there on its way, the door's stages
/// not begun; released past the door, it passes it and drives on to the end.
#[test]
fn a_door_is_passed_only_once_the_route_is_released_past_it() {
    let mut linked = Linked::start_on("release-door", &model(400, "normal"), false, door_layout());
    let route = ["N0", "N1", "N2", "N3"].map(String::from).to_vec();
    let mut task = TaskSpec::new(Uuid::new_v4(), "navigate")
        .with_route(route, linked.layout.clone())
        .with_doors(vec![door()]);
    task.released_until = Some(0);
    let id = linked.work_on(&task);
    linked.await_state("on the route", |s| s.executing_task == Some(id));
    let held = |linked: &mut Linked| {
        std::thread::sleep(Duration::from_secs(3));
        let state = std::iter::from_fn(|| linked.states.try_recv().ok())
            .last()
            .expect("states while held");
        assert_eq!(state.executing_task, Some(id), "still on the route");
        assert_eq!(state.run_state, RobotRunState::Navigating, "on its way");
        state
    };
    let hash = route_hash_of(&task);
    let release = |linked: &mut Linked, revision: u32, until: u32| {
        linked
            .fleet
            .interrupt(&Interrupt::Release {
                task_id: id,
                attempt: task.attempt,
                revision,
                released_until: until,
                released_beyond_mm: 0,
                route_hash: hash.clone(),
            })
            .unwrap();
    };

    let start = held(&mut linked);
    assert!(start.x.abs() < 0.05, "where it starts: {}", start.x);
    release(&mut linked, 1, 1);
    // Starting takes the start warning, the brake and the set confirmation, so it is
    // waited for by state, not by a fixed time; then it must stay where it stopped.
    linked.await_state("at rest in front of the door", |s| {
        (s.x - 1.0).abs() <= probe_world::DEFAULT_NODE_ARRIVAL_RADIUS_M + 0.01
            && s.velocity.abs() < 1e-3
    });
    let front = held(&mut linked);
    assert!(
        (front.x - 1.0).abs() <= probe_world::DEFAULT_NODE_ARRIVAL_RADIUS_M + 0.01,
        "in front of the door: {}",
        front.x
    );
    release(&mut linked, 2, 3);
    let done = linked.done(id);
    assert!(
        (done.x - 3.0).abs() <= probe_world::DEFAULT_NODE_ARRIVAL_RADIUS_M + 0.01,
        "at the end: {}",
        done.x
    );
}

/// A robot stopped right after its link came up has the row its stop commits on
/// the fleet before the process ends: a controller replaced after an orderly stop
/// leaves no row that only its disk holds.
#[test]
fn a_robot_stopped_right_after_its_link_came_up_has_its_stop_row_on_the_fleet() {
    let mut linked = Linked::start("stop-row", &model(400, "normal"));
    let counters = linked
        .fleet
        .subscribe_counters()
        .expect("the fleet hears counters");
    let up = counters
        .recv_timeout(Duration::from_secs(20))
        .expect("the row its link coming up commits");
    let asked = Instant::now();
    linked.stop();
    let took = asked.elapsed();

    let store = probe_maintenance_sqlite::SqliteStore::open(linked.robot.data.join("robot.sqlite"))
        .expect("the robot's store");
    let rows = tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(store.chain_after(0, 1_000))
        .expect("the robot's chain");
    let stopped = rows.last().expect("a chain").seq;
    assert!(stopped > up.seq, "the stop committed a row past {}", up.seq);
    let mut heard = vec![up.seq];
    while let Ok(row) = counters.recv_timeout(Duration::from_secs(3)) {
        heard.push(row.seq);
    }
    assert!(
        heard.contains(&stopped),
        "the stop's row {stopped} reached the fleet: heard {heard:?}"
    );
    // The broker acknowledged the last word, rather than the link giving up on
    // it at the cap and the row going out by chance before the process ended.
    let log = std::fs::read_to_string(&linked.robot.log).expect("the robot's log");
    assert!(
        log.contains("the last state and counters row reached the broker"),
        "the link said the broker had the last word"
    );
    assert!(
        !log.contains("did not go out before the end"),
        "no last word given up on"
    );
    assert!(
        took < Duration::from_millis(1_500),
        "the stop did not wait out the link's cap: {took:?}"
    );
}
