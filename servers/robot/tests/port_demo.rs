//! The real `robot-serve` binary runs an equipment handshake to its end: its own
//! runtime drives into the docking pose and back, its conveyor moves the payload, and
//! its PIO module talks to simulated equipment.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]` functions but
// not the fixture helpers they call, and a panic in setup is this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "virtual")]

use std::path::PathBuf;
use std::process::Command;

use probe_fleet_interface::equipment::{DockPose, EquipmentStep, TransferDirection};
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

/// Runs `robot-serve --port-demo` and returns the line saying how the work ended.
fn port_demo(name: &str, loaded: bool, step: &EquipmentStep, equipment: &str) -> String {
    let dir = std::env::temp_dir();
    let tag = format!("{name}-{}", std::process::id());
    let model_path: PathBuf = dir.join(format!("robot-serve-port-{tag}.toml"));
    let step_path: PathBuf = dir.join(format!("robot-serve-port-{tag}.json"));
    std::fs::write(&model_path, model(loaded)).expect("write model");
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
