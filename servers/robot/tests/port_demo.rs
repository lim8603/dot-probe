//! The real `robot-serve` binary runs an equipment handshake to its end: its own
//! runtime drives into the dock and back, its conveyor or its fork moves the
//! payload, and its PIO module talks to simulated equipment.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]` functions but
// not the fixture helpers they call, and a panic in setup is this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "virtual")]

use std::path::PathBuf;
use std::process::Command;

use probe_fleet_interface::equipment::{ContactOffset, DockPose, EquipmentStep, TransferDirection};
use probe_world::protocol::{PinnedProtocol, ProtocolBody};

const MODEL: &str = include_str!("../models/virtual_default.toml");
const SEED: &str = include_str!("../../solution/migrations/0099_standard_protocols_v2.sql");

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

/// The default model with a conveyor, `loaded` or not, in place of its lift, at its
/// front 0.4 m from the body centre, and a docking tolerance as tight as real
/// equipment asks for.
fn model(loaded: bool) -> String {
    let (head, _) = MODEL
        .split_once("[attachment]")
        .expect("the default model's attachment");
    format!(
        "{head}[attachment]
id = \"conveyor-1\"
type = \"virtual_conveyor\"
transfer_ms = 400
loaded = {loaded}

[[transfer_sides]]
angle_rad = 0.0
reach_m = 0.4

[docking]
tolerance_m = 0.005
tolerance_rad = 0.01
"
    )
}

/// The default model with its lift as a fork, carrying a payload or not, whose top
/// stands 80 mm off the floor at the lift's down end-stop: it comes in 30 mm under a
/// load surface to take a payload and lifts it to 50 mm over, the way back for a drop.
fn fork_model(loaded: bool) -> String {
    let (head, _) = MODEL
        .split_once("[attachment]")
        .expect("the default model's attachment");
    format!(
        "{head}[attachment]
id = \"fork-1\"
type = \"virtual_lift\"
rate_m_s = 0.5
up_limit_m = 1.5
load_sensor = true
loaded = {loaded}

[fork]
lowered_mm = 80
raised_mm = 1580
under_mm = 30
over_mm = 50
tolerance_mm = 4
wait_s = 10

[docking]
tolerance_m = 0.005
tolerance_rad = 0.01
"
    )
}

/// The port's load surface above the floor at its contact node, for the fork, in mm.
const SURFACE_MM: i32 = 600;

/// `step` at a port whose load surface stands [`SURFACE_MM`] up.
fn at_surface(mut step: EquipmentStep) -> EquipmentStep {
    step.contact_offset = Some(ContactOffset {
        x_mm: 0,
        y_mm: 0,
        z_mm: SURFACE_MM,
    });
    step
}

fn step(body: ProtocolBody, direction: TransferDirection) -> EquipmentStep {
    EquipmentStep {
        equipment_id: "stocker-1".into(),
        port: "A1".into(),
        contact_node: "N1".into(),
        level: None,
        // The port faces back toward the robot at the origin.
        dock_pose: Some(DockPose {
            x: 1.0,
            y: 0.0,
            theta: std::f64::consts::PI,
        }),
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
        height_mm: None,
    }
}

/// Runs `robot-serve --port-demo` with the conveyor model and returns the line saying
/// how the work ended.
fn port_demo(name: &str, loaded: bool, step: &EquipmentStep, equipment: &str) -> String {
    port_demo_of(name, &model(loaded), step, equipment)
}

/// [`port_demo`] with the model `model`.
fn port_demo_of(name: &str, model: &str, step: &EquipmentStep, equipment: &str) -> String {
    let dir = std::env::temp_dir();
    let tag = format!("{name}-{}", std::process::id());
    let model_path: PathBuf = dir.join(format!("robot-serve-port-{tag}.toml"));
    let step_path: PathBuf = dir.join(format!("robot-serve-port-{tag}.json"));
    std::fs::write(&model_path, model).expect("write model");
    std::fs::write(&step_path, serde_json::to_string(step).unwrap()).expect("write step");
    let output = Command::new(env!("CARGO_BIN_EXE_robot-serve"))
        .arg(&model_path)
        .arg("--port-demo")
        .arg(&step_path)
        .arg("--equipment")
        .arg(equipment)
        .output()
        .expect("run robot-serve");
    let _ = std::fs::remove_file(&model_path);
    let _ = std::fs::remove_file(&step_path);
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(
        output.status.success(),
        "{stdout}{}",
        String::from_utf8_lossy(&output.stderr)
    );
    stdout
        .lines()
        .find_map(|line| line.split_once("port work: ").map(|(_, ended)| ended))
        .unwrap_or_else(|| panic!("no port work line in:\n{stdout}"))
        .to_owned()
}

#[test]
fn a_pick_ends_with_the_payload_on_the_robot_back_at_the_entry_node() {
    let [transfer, _, _] = seeded_bodies();
    let ended = port_demo(
        "pick",
        false,
        &step(transfer, TransferDirection::Receive),
        "normal",
    );
    assert!(ended.starts_with("done; loaded=Some(true)"), "{ended}");
    let pose: Vec<f64> = ended
        .split_once("pose=(")
        .and_then(|(_, rest)| rest.strip_suffix(')'))
        .unwrap_or_else(|| panic!("no pose in {ended}"))
        .split(", ")
        .map(|v| v.parse().unwrap())
        .collect();
    assert!(
        pose[0].abs() < 0.01 && pose[1].abs() < 0.01,
        "back where it started, the entry node: {ended}"
    );
}

#[test]
fn an_infrared_port_is_worked_by_facing_it_with_no_address() {
    let [transfer, _, _] = seeded_bodies();
    let mut step = step(transfer, TransferDirection::Receive);
    let rf = step.protocol.take().unwrap();
    step.protocol = Some(PinnedProtocol::new(
        rf.id.clone(),
        rf.version,
        "IR".into(),
        false,
        rf.body.clone(),
    ));
    step.comm_id = None;

    let ended = port_demo("infrared", false, &step, "normal");

    assert!(ended.starts_with("done; loaded=Some(true)"), "{ended}");
}

#[test]
fn a_drop_ends_with_the_payload_handed_over() {
    let [_, load, _] = seeded_bodies();
    let ended = port_demo(
        "drop",
        true,
        &step(load, TransferDirection::Deliver),
        "normal",
    );
    assert!(ended.starts_with("done; loaded=Some(false)"), "{ended}");
}

#[test]
fn equipment_raising_its_error_fails_before_the_transfer_with_the_payload_on_it() {
    let [transfer, _, _] = seeded_bodies();
    let ended = port_demo(
        "error",
        false,
        &step(transfer, TransferDirection::Receive),
        "error:4",
    );
    // Stage 4 waits for the same equipment lines as stage 3, so with the module's
    // one-cycle lag the robot may pass it before the equipment gets there and meet the
    // error in stage 5. Either way nothing has moved.
    let stage_4 = "failed phase=Before stage=4 cause=Some(Interlock) payload=Equipment retries_used=0; loaded=Some(false)";
    let stage_5 = stage_4.replace("stage=4", "stage=5");
    assert!(
        ended.starts_with(stage_4) || ended.starts_with(&stage_5),
        "{ended}"
    );
}

/// The fork comes in 30 mm under the load surface (600 - 30 - 80 = 490 mm on the
/// lift), lifts the payload off the port on its way to 50 mm over it (570 mm) and
/// backs out with it.
#[test]
fn a_fork_pick_lifts_the_payload_off_the_port_and_backs_out_with_it() {
    let [transfer, _, _] = seeded_bodies();
    let ended = port_demo_of(
        "fork-pick",
        &fork_model(false),
        &at_surface(step(transfer, TransferDirection::Receive)),
        "normal",
    );
    assert!(
        ended.starts_with("done; loaded=Some(true) port_loaded=Some(false) lift_mm=Some(57"),
        "{ended}"
    );
}

/// The fork comes in 50 mm over the load surface (570 mm on the lift) and sets the
/// payload down on its way to 30 mm under it (490 mm).
#[test]
fn a_fork_drop_sets_the_payload_down_on_the_port() {
    let [_, load, _] = seeded_bodies();
    let ended = port_demo_of(
        "fork-drop",
        &fork_model(true),
        &at_surface(step(load, TransferDirection::Deliver)),
        "normal",
    );
    assert!(
        ended.starts_with("done; loaded=Some(false) port_loaded=Some(true) lift_mm=Some(49"),
        "{ended}"
    );
}

/// A port whose load surface the step does not give leaves the fork no height to
/// work it at: refused before anything moves.
#[test]
fn a_fork_refuses_a_port_without_its_offset() {
    let [transfer, _, _] = seeded_bodies();
    let dir = std::env::temp_dir();
    let tag = format!("fork-unmeasured-{}", std::process::id());
    let model_path: PathBuf = dir.join(format!("robot-serve-port-{tag}.toml"));
    let step_path: PathBuf = dir.join(format!("robot-serve-port-{tag}.json"));
    std::fs::write(&model_path, fork_model(false)).expect("write model");
    std::fs::write(
        &step_path,
        serde_json::to_string(&step(transfer, TransferDirection::Receive)).unwrap(),
    )
    .expect("write step");
    let output = Command::new(env!("CARGO_BIN_EXE_robot-serve"))
        .arg(&model_path)
        .arg("--port-demo")
        .arg(&step_path)
        .arg("--equipment")
        .arg("normal")
        .output()
        .expect("run robot-serve");
    let _ = std::fs::remove_file(&model_path);
    let _ = std::fs::remove_file(&step_path);
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!output.status.success(), "{said}");
    assert!(
        said.contains("offset from its contact node is missing"),
        "{said}"
    );
}
