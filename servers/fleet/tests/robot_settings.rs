//! `GET /robots/{id}/settings`: what the console is told of a robot's settings, asked of
//! a running fleet with conduit and VDA 5050 robots on its own broker. See ADR-088.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

mod common;

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use probe_fleet_interface::robot_settings::RobotSettingsReport;
use probe_fleet_interface::types::{Capabilities, capability};
use probe_fleet_interface::{
    DeviationLimits, ModelSettings, SettingRefused, SettingWait, SettingWaiting,
};
use probe_fleet_interface_conduit::{ConduitHub, MqttConduitRobot};
use probe_fleet_interface_vda5050::hub::Vda5050Hub;
use probe_fleet_server::drive_settings::ModelDrive;
use probe_fleet_server::robot_settings::DeclaredSettings;
use probe_fleet_server::runtime::RobotDeclaration;
use probe_fleet_server::serve::{ReplaySources, RunInfo, ServerCommand, ws_router};
use probe_fleet_server::ws_auth::WsAuth;
use probe_fleet_server::{FleetRuntime, RobotSession};
use probe_vda_robot::link::Link;
use probe_vda_robot::robot::Robot;
use probe_vda_robot::roster::Roster;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::sync::{mpsc, oneshot, watch};
use uuid::Uuid;

use common::auth::{SECRET, token_as};
use common::conduit::{line_runtime, start_broker_with};

const PATIENCE: Duration = Duration::from_secs(20);

/// A running fleet, asked over HTTP.
struct Fleet {
    port: u16,
    commands: mpsc::Sender<ServerCommand>,
}

fn nav_caps() -> Capabilities {
    let mut caps = Capabilities::new();
    caps.add(capability::NAVIGATION);
    caps
}

/// `robot` declared with `settings` and what the fleet left out of them.
fn declared(robot: Uuid, settings: &Value, refused: Vec<SettingRefused>) -> RobotDeclaration {
    RobotDeclaration {
        serial_number: robot.to_string(),
        robot_id: robot,
        capabilities: nav_caps(),
        longer_side_m: None,
        deviation: DeviationLimits::of_model(500, 45),
        drive: ModelDrive::default(),
        settings: DeclaredSettings {
            settings: serde_json::from_value(settings.clone()).unwrap(),
            refused,
        },
        slots: Vec::new(),
        model_id: None,
        footprint: None,
    }
}

impl Fleet {
    async fn run(runtime: FleetRuntime) -> Self {
        let tick = Duration::from_millis(50);
        let handle =
            probe_fleet_server::serve::spawn_fleet_loop(runtime, tick, None, None, None, None);
        let app = ws_router(
            handle.frames.clone(),
            Arc::new(WsAuth::from_secret(SECRET)),
            ReplaySources::default(),
            handle.commands.clone(),
            probe_fleet_server::ledger::Intake::Volatile,
            RunInfo::default(),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move { axum::serve(listener, app).await });
        Self {
            port,
            commands: handle.commands,
        }
    }

    async fn declare(&self, roster: Vec<RobotDeclaration>) {
        let (reply, done) = oneshot::channel();
        let command = ServerCommand::SyncRobots {
            owner: "sol".to_owned(),
            roster,
            hash: None,
            reply,
        };
        assert!(self.commands.send(command).await.is_ok());
        done.await.unwrap();
    }

    /// The status and body `robot`'s settings are answered with.
    async fn asked(&self, robot: &str, bearer: Option<&str>) -> (u16, Value) {
        let mut socket = tokio::net::TcpStream::connect(("127.0.0.1", self.port))
            .await
            .unwrap();
        let auth = bearer.map(|token| format!("Authorization: Bearer {token}\r\n"));
        let request = format!(
            "GET /robots/{robot}/settings HTTP/1.1\r\nHost: 127.0.0.1\r\n\
             Connection: close\r\n{}\r\n",
            auth.unwrap_or_default()
        );
        socket.write_all(request.as_bytes()).await.unwrap();
        let mut raw = Vec::new();
        socket.read_to_end(&mut raw).await.unwrap();
        let text = String::from_utf8(raw).unwrap();
        let status = text.split_whitespace().nth(1).unwrap().parse().unwrap();
        let body = text.split_once("\r\n\r\n").unwrap().1;
        (status, serde_json::from_str(body).unwrap())
    }

    /// What `robot`'s settings are answered as, once `done` holds of it.
    async fn settings(&self, robot: Uuid, done: impl Fn(&Value) -> bool) -> Value {
        let token = token_as("Operator");
        let deadline = tokio::time::Instant::now() + PATIENCE;
        loop {
            let (status, body) = self.asked(&robot.to_string(), Some(&token)).await;
            assert_eq!(status, 200, "{body}");
            if done(&body) {
                return body;
            }
            assert!(tokio::time::Instant::now() < deadline, "{body:#}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
}

/// A robot that runs by its file's panel, refuses the contactor check it has no contact
/// for and one alarm's grade, waits for its next start with the first pose, and names a
/// setting and a reason this fleet does not know.
fn of_two_minds(_set: &ModelSettings) -> RobotSettingsReport {
    RobotSettingsReport {
        in_force: serde_json::from_value(json!({ "panel": { "long_press_ms": 10_000 } })).ok(),
        refused: [
            ("after_charge.contactor", "not_fitted"),
            ("alarms.MOTOR_STALL.grade", "stop_lowered"),
            ("charge_bands.low", "too_new"),
        ]
        .map(|(path, reason)| SettingRefused::new(path, reason))
        .to_vec(),
        waiting: vec![SettingWaiting {
            path: "start_up.first_pose_timeout_ms".to_owned(),
            until: SettingWait::NextStart,
        }],
        ..RobotSettingsReport::default()
    }
}

/// What the robot refuses stands beside what the fleet left out, each under a name of
/// the closed list; what it waits with says for what. Once the settings change, what it
/// said of the earlier ones is not shown against the new, also while it is not heard.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_console_reads_what_a_robot_makes_of_its_settings() {
    let (broker, hub) = start_broker_with(|broker| ConduitHub::attach(broker).unwrap());
    let id = Uuid::new_v4();
    let robot = MqttConduitRobot::new(id).taking_settings(of_two_minds);
    let shadow = robot.radio_shadow();
    robot.serve("127.0.0.1".to_owned(), broker).await.unwrap();
    let mut runtime = line_runtime();
    let adapter = hub.adapter(id, nav_caps()).unwrap();
    runtime.register_robot(RobotSession::new(Box::new(adapter)));
    let fleet = Fleet::run(runtime).await;

    // Before any roster the fleet does not know what its robots are set.
    let untold = fleet
        .settings(id, |read| read["takes_settings"] == true)
        .await;
    assert!(untold["sent"].is_null(), "{untold:#}");

    let set = json!({
        "start_up": { "first_pose_timeout_ms": 60_000 },
        "after_charge": { "contactor": true },
        "panel": { "long_press_ms": 6_000 }
    });
    let left_out = SettingRefused::new("fork.wait_ms", "out_of_range");
    fleet
        .declare(vec![declared(id, &set, vec![left_out])])
        .await;
    let read = fleet
        .settings(id, |read| {
            !read["sent"].is_null() && !read["in_force"].is_null()
        })
        .await;
    let refused = |path: &str, code: Option<&str>, name: &str, reason: &str| json!({ "path": path, "code": code, "name": name, "reason": reason });
    let contactor = "after_charge.contactor";
    let pose = "start_up.first_pose_timeout_ms";
    let expected = json!({
        "robot_id": id,
        "sent": set,
        "in_force": { "panel": { "long_press_ms": 10_000 } },
        "refused": [
            refused("fork.wait_ms", None, "fork.wait_ms", "out_of_range"),
            refused(contactor, None, contactor, "not_fitted"),
            refused(
                "alarms.codes.grade", Some("MOTOR_STALL"), "alarms.MOTOR_STALL.grade",
                "stop_lowered"
            ),
            refused("unknown", None, "charge_bands.low", "unknown"),
        ],
        "waiting": [{ "path": pose, "code": null, "name": pose, "until": "next_start" }],
        "takes_settings": true,
    });
    assert_eq!(read, expected, "{read:#}");

    // Out of reach, it still answers as it last said.
    shadow.store(true, Ordering::Relaxed);
    assert_eq!(fleet.settings(id, |_| true).await, expected);
    let other = json!({ "panel": { "long_press_ms": 7_000 } });
    fleet.declare(vec![declared(id, &other, Vec::new())]).await;
    let read = fleet.settings(id, |read| read["sent"] == other).await;
    assert!(read["in_force"].is_null(), "{read:#}");
    assert_eq!(
        (&read["refused"], &read["waiting"]),
        (&json!([]), &json!([]))
    );
    assert_eq!(read["takes_settings"], true);

    // Heard again, it is sent them and answers these.
    shadow.store(false, Ordering::Relaxed);
    let read = fleet.settings(id, |read| !read["in_force"].is_null()).await;
    assert_eq!(read["sent"], other);
    assert_eq!(read["refused"].as_array().unwrap().len(), 3);

    let (status, body) = fleet
        .asked(&Uuid::new_v4().to_string(), Some(&token_as("Operator")))
        .await;
    assert_eq!(
        (status, &body["reason_code"]),
        (404, &json!("fleet.unknown_robot"))
    );
    let (status, _) = fleet.asked(&id.to_string(), None).await;
    assert_eq!(status, 401);
}

/// Neither a VDA 5050 robot nor a conduit robot older than the settings takes them: it
/// is sent none, and says so rather than showing them as taken. A robot not heard yet
/// has not said either way.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_robot_that_takes_no_settings_says_so() {
    let (broker, (conduit, vda)) = start_broker_with(|broker| {
        (
            ConduitHub::attach(broker).unwrap(),
            Vda5050Hub::attach(broker).unwrap(),
        )
    });
    let [older, standard, absent] = [(); 3].map(|()| Uuid::new_v4());
    let robot = MqttConduitRobot::new(older);
    robot.serve("127.0.0.1".to_owned(), broker).await.unwrap();
    let mut runtime = line_runtime();
    for id in [older, absent] {
        let adapter = conduit.adapter(id, nav_caps()).unwrap();
        runtime.register_robot(RobotSession::new(Box::new(adapter)));
    }
    let shelf = runtime.bundle_shelf();
    let layouts = Arc::new(move |hash: &str| shelf.get(probe_world::BUNDLE_KIND_LAYOUT, hash));
    let adapter = vda
        .adapter(standard, "VDA-01", nav_caps(), layouts)
        .unwrap();
    runtime.register_robot(RobotSession::new(Box::new(adapter)).with_serial_number("VDA-01"));
    let roster = format!(
        "[fleet]\nbroker = \"127.0.0.1:{broker}\"\n[[robots]]\nid = \"{standard}\"\n\
         serial_number = \"VDA-01\"\nstart = {{ x = 0.0, y = 0.0, map = \"floor-1\" }}\n\
         maps = [{{ id = \"floor-1\", version = \"1\" }}]\n"
    );
    let mut roster = Roster::parse(&roster, std::path::Path::new(".")).unwrap();
    let robot = Robot::new(roster.robots.remove(0));
    let (_running, stop) = watch::channel(false);
    tokio::spawn(Link::new(robot, ("127.0.0.1".to_owned(), broker), None).run(stop));

    let fleet = Fleet::run(runtime).await;
    let set = json!({ "panel": { "long_press_ms": 6_000 } });
    let declare = |id| declared(id, &set, Vec::new());
    fleet
        .declare([older, standard, absent].map(declare).to_vec())
        .await;
    for id in [older, standard] {
        let read = fleet
            .settings(id, |read| read["takes_settings"] == false)
            .await;
        assert_eq!(read["sent"], json!({}), "{read:#}");
        assert!(read["in_force"].is_null(), "{read:#}");
        assert_eq!(read["refused"], json!([]));
    }
    let read = fleet.settings(absent, |_| true).await;
    assert!(read["takes_settings"].is_null(), "{read:#}");
}
