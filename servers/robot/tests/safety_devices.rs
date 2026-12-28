//! The real `robot-serve` binary assembles a model's safety devices onto the safety
//! thread, and a model whose devices cannot serve its field sets does not start.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]` functions but
// not the fixture helpers they call, and a panic in setup is this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "virtual")]

use std::path::PathBuf;
use std::process::{Command, Output};

const MODEL: &str = include_str!("../models/virtual_safety_fields.toml");

/// Runs `robot-serve --demo` on `model`, written to a file of its own.
fn demo(name: &str, model: &str) -> Output {
    let path: PathBuf =
        std::env::temp_dir().join(format!("robot-serve-{name}-{}.toml", std::process::id()));
    std::fs::write(&path, model).expect("write model");
    let output = Command::new(env!("CARGO_BIN_EXE_robot-serve"))
        .arg(&path)
        .arg("--demo")
        .output()
        .expect("run robot-serve");
    let _ = std::fs::remove_file(&path);
    output
}

#[test]
fn a_model_with_field_sets_runs_on_its_safety_scanner() {
    let output = demo("fields", MODEL);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "{stdout}{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        stdout.contains("'scanner_front' (virtual_safety_scanner) attached: protective stop"),
        "{stdout}"
    );
    assert!(
        stdout.contains("'operating_switch' (virtual_operating_switch) attached: operating switch"),
        "{stdout}"
    );
    assert!(
        stdout.contains("'brake' (virtual_brake) attached: brake"),
        "{stdout}"
    );
    assert!(
        stdout.contains("'contactor' (virtual_contactor) attached: contactor"),
        "{stdout}"
    );
}

#[test]
fn a_model_whose_devices_cannot_serve_its_field_sets_does_not_start() {
    // The field sets reach the process: a safety-controller guard needs a scanner that
    // monitors speed.
    let guarded = MODEL.replace(
        "speed_guard = \"software\"",
        "speed_guard = \"safety_controller\"",
    );
    let output = demo("guard", &guarded);
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("does not monitor speed"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let no_scanner = MODEL.replace(
        "type = \"virtual_safety_scanner\"",
        "type = \"virtual_battery\"",
    );
    let output = demo("no-scanner", &no_scanner);
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("needs a protective-stop device"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
