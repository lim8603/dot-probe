//! What a robot model sets, from the save to the robot: this server, the fleet itself
//! with its broker, and the robot server's own robot, which runs by what it takes. Three
//! stand-ins agreeing with each other would not show a value one of them drops. See
//! ADR-088.
//!
//! Gated on `TEST_DATABASE_URL` like the other suites: unset ⇒ skip.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::sync::Arc;
use std::time::Duration;

use axum::http::StatusCode;
use probe_fleet_interface::Capabilities;
use probe_fleet_interface::robot_settings::refusal;
use probe_fleet_interface_conduit::ConduitHub;
use probe_fleet_server::FleetRuntime;
use probe_fleet_server::ledger::Intake;
use probe_fleet_server::robot_settings::RobotSettingsLive;
use probe_fleet_server::serve::{FleetGrpc, RobotConnector, ServerCommand, spawn_fleet_loop};
use probe_robot_server::assembly::{AssembledRobot, RobotSpec, assemble};
use probe_robot_server::boot::Boot;
use probe_robot_server::fleet_link::mqtt::Brokers;
use probe_router_astar::AstarRouter;
use probe_runtime::config::ModelConfig;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::RouteGraph;
use serde_json::{Value, json};
use tokio::sync::{mpsc, oneshot};
use uuid::Uuid;

mod common;
use common::{Fixture, name, send};

#[path = "../../robot/tests/support/broker.rs"]
mod broker;

/// Far past what a save takes to reach the robot.
const PATIENCE: Duration = Duration::from_secs(20);

/// The fleet's gRPC address, its loop's commands, and its broker's port.
async fn real_fleet() -> (String, mpsc::Sender<ServerCommand>, u16) {
    let (port, hub) = broker::broker_with(|broker| ConduitHub::attach(broker).unwrap());
    let runtime = FleetRuntime::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(RouteGraph::default())),
        Box::new(BasicTrafficManager::new()),
    );
    let handle = spawn_fleet_loop(runtime, Duration::from_millis(50), None, None, None, None);
    let connector: RobotConnector = Arc::new(move |request| {
        let adapter = hub
            .adapter(request.robot_id, Capabilities::new())
            .map_err(|e| e.to_string())?;
        Ok(Box::new(adapter) as Box<dyn probe_fleet_interface::FleetInterfacePort>)
    });
    let service = FleetGrpc::server(handle.commands.clone(), Some(connector), Intake::Volatile);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = tonic::transport::Server::builder()
            .add_service(service)
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
            .await;
    });
    (format!("http://{address}"), handle.commands, port)
}

/// Every value there is.
fn every_value() -> Value {
    json!({
        "start_warning": { "standstill_ms": 8_000, "warning_ms": 3_000 },
        "start_up": { "block_work_until_tested": true, "first_pose_timeout_ms": 60_000 },
        "after_charge": { "contactor": true, "steer": false, "every_charges": 3 },
        "docking": { "position_um": 12_345, "heading_urad": 23_456 },
        "fork": { "leave": { "within_mm": 50 }, "wait_ms": 30_000, "under_mm": 20, "over_mm": 30 },
        "panel": { "long_press_ms": 6_000 },
        "battery_temperature": {
            "warning_c": 51, "danger_c": 56, "emergency_c": 61, "low_c": -11
        },
        "alarms": {
            "codes": [
                {
                    "code": "BATTERY_SOC_WARNING", "grade": "Danger", "debounce_ms": 500,
                    "stop": "decelerate", "resume_hold_ms": 4_000, "slow_permille": 400,
                    "blocks_work": true
                },
                { "code": "LOCALIZATION_LOST", "stop": "immediate" }
            ],
            "resume_hold_ms": 3_500
        },
        "faces": { "transfer_mrad": [0, 1_571], "charge_mrad": [-1_571] },
        "braking": { "without_regen": true },
        "precise_drive": {
            "align_urad": 8_000, "depart_urad": 86_999, "approach_zone_mm": 260,
            "creep_mmps": 60, "settle_mmps": 11, "stop_um": 2_100, "node_stop_um": 11_000,
            "arrive_offset_um": 5_100
        }
    })
}

/// What the fleet answers of the robot, once `done` holds of it.
async fn answered(
    fleet: &mpsc::Sender<ServerCommand>,
    robot_id: Uuid,
    done: impl Fn(&RobotSettingsLive) -> bool,
) -> RobotSettingsLive {
    let deadline = tokio::time::Instant::now() + PATIENCE;
    loop {
        let (reply, read) = oneshot::channel();
        let asked = ServerCommand::RobotSettings { robot_id, reply };
        assert!(fleet.send(asked).await.is_ok(), "the fleet runs");
        let live = read.await.unwrap().expect("a robot of this fleet");
        if done(&live) {
            return live;
        }
        assert!(tokio::time::Instant::now() < deadline, "{live:#?}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Waits until `done` holds.
async fn within_patience(done: impl Fn() -> bool) {
    let deadline = tokio::time::Instant::now() + PATIENCE;
    while !done() {
        assert!(tokio::time::Instant::now() < deadline, "not in time");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// A simulation solution on a fleet at `url` with one conduit robot, and the ids of the
/// solution, the robot and its model.
async fn site(fx: &Fixture, url: &str) -> (String, Uuid, String) {
    let create = |path: &'static str, body: Value| async move {
        let (status, row) = send(&fx.app, "POST", path, Some(body)).await;
        assert_eq!(status, StatusCode::CREATED, "{row}");
        row
    };
    let model = create(
        "/api/v1/robot-models",
        json!({
            "name": name("model"),
            "capabilities": ["navigation", "conduit"],
            "path_deviation_mm": 500,
            "heading_deviation_deg": 10,
        }),
    )
    .await;
    let robot = create(
        "/api/v1/robot-instances",
        json!({ "model_id": model["id"], "serial_number": name("robot") }),
    )
    .await;
    let install = common::seed_sw_instance(&fx.pool, "fleet").await;
    sqlx::query("UPDATE sw_instances SET service_url = $2 WHERE id = $1")
        .bind(install)
        .bind(url)
        .execute(&fx.pool)
        .await
        .unwrap();
    let map: Uuid = sqlx::query_scalar("INSERT INTO maps (name) VALUES ($1) RETURNING id")
        .bind(name("map"))
        .fetch_one(&fx.pool)
        .await
        .unwrap();
    common::seed_map_version(&fx.pool, map, 1).await;
    let simulators = common::seed_simulators(&fx.pool).await;
    let solution = create(
        "/api/v1/solutions",
        json!({
            "name": name("solution"),
            "map_id": map,
            "environment_profile": "SIMULATION",
            "sim_order_sw_instance_id": simulators.0,
            "sim_robot_sw_instance_id": simulators.1,
            "fleet_sw_instance_id": install,
            "robot_assignments": [{ "model_id": model["id"], "instances": [robot["id"]] }],
        }),
    )
    .await;
    let id = |row: &Value| row["id"].as_str().unwrap().to_owned();
    (id(&solution), id(&robot).parse().unwrap(), id(&model))
}

/// The virtual robot, with a contactor bank that reports its auxiliary contacts, a fork
/// and no brake to test, linked to the broker at `port`.
async fn real_robot(robot_id: Uuid, port: u16) -> AssembledRobot {
    let file = include_str!("../../robot/models/virtual_default.toml");
    let config = ModelConfig::from_toml_str(&format!(
        "{file}\n[[devices]]\nid = \"contactor\"\ntype = \"virtual_contactor\"\naux_feedback = true\n\
         [fork]\nlowered_mm = 80\nraised_mm = 1080\nunder_mm = 30\nover_mm = 30\n\
         tolerance_mm = 5\nwait_s = 20\n"
    ))
    .expect("the model parses");
    let spec = RobotSpec {
        robot_id,
        brokers: Some(Brokers {
            addrs: vec![("127.0.0.1".to_owned(), port)],
            tls: None,
        }),
        data_dir: None,
        boot: Boot::start(),
        restarted_on_reset: false,
    };
    let mut robot = Box::pin(assemble(&config, spec)).await.expect("assembles");
    robot.start().await.expect("starts");
    robot
}

/// The robot runs by what its model sets in this server, says so back through the fleet
/// and names what it refuses; what is taken back is its own file's again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_robot_server_runs_by_what_its_model_sets_and_by_its_file_once_taken_back() {
    let Some((fx, _scratch)) = common::scratch_fixture().await else {
        return;
    };
    let (url, fleet, port) = real_fleet().await;
    let (solution, robot_id, model) = site(&fx, &url).await;
    let path = format!("/api/v1/robot-models/{model}/robot-settings");
    let save = |settings: Value| {
        let (fx, path) = (&fx, &path);
        async move {
            let body = json!({ "settings": settings });
            let (status, row) = send(&fx.app, "PUT", path, Some(body)).await;
            assert_eq!(status, StatusCode::OK, "{row}");
        }
    };
    let act = |verb: &'static str| {
        let (fx, uri) = (&fx, format!("/api/v1/solutions/{solution}/{verb}"));
        async move {
            let (status, body) = send(&fx.app, "POST", &uri, None).await;
            assert_eq!(status, StatusCode::OK, "{verb}: {body}");
        }
    };
    let robot = Box::pin(real_robot(robot_id, port)).await;
    act("start").await;
    let live = answered(&fleet, robot_id, |live| live.in_force.is_some()).await;
    let own = json!(live.in_force);
    assert_eq!(own["panel"]["long_press_ms"], 10_000);
    assert_eq!(own["faces"]["transfer_mrad"], json!([0]));

    let full = every_value();
    save(full.clone()).await;
    let live = answered(&fleet, robot_id, |live| !live.refused.is_empty()).await;
    assert_eq!(json!(live.sent), full);
    assert_eq!(live.takes_settings, Some(true));
    assert!(live.waiting.is_empty(), "it stands: {live:#?}");
    let mut answer = json!(live);
    let refused: Vec<_> = answer["refused"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["path"].as_str().unwrap(), r["reason"].as_str().unwrap()))
        .collect();
    assert_eq!(
        refused,
        [("start_up.block_work_until_tested", refusal::NOT_FITTED)]
    );
    // The site's value beside the model's: the robot's own, as nobody set it.
    let runs = &mut answer["in_force"]["alarms"];
    let blocked = runs.as_object_mut().unwrap().remove("blocked_danger_ms");
    assert_eq!(blocked, Some(json!(180_000)));
    for group in [
        "start_warning",
        "after_charge",
        "docking",
        "fork",
        "panel",
        "battery_temperature",
        "alarms",
        "faces",
        "braking",
        "precise_drive",
    ] {
        assert_eq!(answer["in_force"][group], full[group], "{group}");
    }
    assert_eq!(answer["in_force"]["start_up"], own["start_up"]);
    // Its real-time loops themselves, not only what it says of them.
    let judged = robot.process.async_handle.sender().judged();
    let low_c = || judged.now().battery_temperature.low_c();
    within_patience(|| (low_c() + 11.0).abs() < 1e-9).await;
    assert!(judged.now().brakes_without_regen);

    save(json!({})).await;
    let live = answered(&fleet, robot_id, |live| {
        live.in_force.is_some() && live.refused.is_empty()
    })
    .await;
    assert_eq!(json!(live.in_force), own);
    within_patience(|| (low_c() + 10.0).abs() < 1e-9).await;

    act("stop").await;
    robot.process.shutdown().await.expect("stops");
}
