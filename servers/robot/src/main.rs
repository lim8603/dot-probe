//! Robot Control Server (hexagon) — boots a robot from a `ModelConfig.toml`
//! (ADR-006 §4/§5).
//!
//! Flow:
//!
//! ```text
//! ModelConfig.toml
//!   ── AlgoFactory ──→ localization / navigation / perception (ports)
//!   ── DeviceFactory ─→ virtual devices (managed by DeviceManager)
//!   ── AttachmentFactory → Direct-Control sub-runtime
//!        ↓
//!   RobotProcess::spawn  (RT threads + tokio tasks)
//!        ↓
//!   demo: initialize + raise the lift, observe the attachment mode
//!         transition Idle → Active → Holding, then graceful shutdown.
//! ```
//!
//! Every device in the default model is virtual, so the binary
//! boots with no hardware — the Simulation-First payoff: the *real* control,
//! safety, device, and attachment runtimes all run, only the device layer is
//! swapped (ADR-017). A model is supplied as `argv[1]`, else the embedded
//! `models/virtual_default.toml` is used.

mod factory;

use std::time::Duration;

use probe_fleet_interface::types::{Capabilities, capability};
use probe_robot::runtime::RobotRuntimeConfig;
use probe_runtime::attachment_runtime::AttachmentRuntimeConfig;
use probe_runtime::config::ModelConfig;
use probe_runtime::device_task::{DeviceTaskConfig, ReconnectConfig};
use probe_runtime::{
    AttachmentAction, AttachmentCommand, ControlCommand, PermissiveInterlock, RobotProcess,
    RobotProcessConfig,
};

/// Embedded default model — also the parse fixture for the factory tests.
const DEFAULT_CONFIG: &str = include_str!("../models/virtual_default.toml");

/// A debug build runs the real-time loops under the allocation guard, so a heap
/// call inside a guarded cycle aborts at once (ADR-078 P4). Release builds keep
/// the system allocator and skip the check.
#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC_GUARD: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

#[tokio::main]
async fn main() {
    if let Err(e) = run().await {
        eprintln!("[robot-server] fatal: {e}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    // ── 1. Load the model config (argv[1] path, else embedded default) ──
    let toml = match std::env::args().nth(1) {
        Some(path) => std::fs::read_to_string(&path)?,
        None => DEFAULT_CONFIG.to_string(),
    };
    let config = ModelConfig::from_toml_str(&toml)?;
    println!(
        "[robot-server] model='{}' control_interval={}ms",
        config.robot.name, config.robot.control_interval_ms
    );

    // A field robot's model sets `[realtime] mode = "required"`, so an error
    // here stops the start before any robot thread runs.
    let realtime = probe_runtime::realtime::prepare(&config.realtime)?;
    println!("[robot-server] realtime: {realtime}");

    // ── 2. AlgoFactory: assemble the algorithm strategies ──
    let localization = factory::build_localization(&config.algorithms.localization)?;
    let navigation = factory::build_navigation(&config.algorithms.navigation)?;
    let perception = factory::build_perception(&config.algorithms.perception)?;
    println!(
        "[robot-server] algorithms: localization={} navigation={} perception={}",
        config.algorithms.localization.kind,
        config.algorithms.navigation.kind,
        config.algorithms.perception.kind,
    );

    // ── 3. Spawn the robot process (RT threads + tokio tasks) ──
    let mut caps = Capabilities::new();
    caps.add(capability::NAVIGATION);
    let robot_config = RobotRuntimeConfig::new(uuid::Uuid::new_v4(), caps);
    let process_config = RobotProcessConfig::new(robot_config)
        .with_control_interval(config.robot.control_interval_ms)
        .with_alarm_table(config.alarm_table()?);
    let mut process = RobotProcess::spawn(process_config, localization, navigation, perception);

    // ── 4. DeviceFactory: assemble + manage virtual devices ──
    for device in &config.devices {
        let driver = factory::build_device(device)?;
        process.device_manager().add_connectable(
            driver,
            DeviceTaskConfig {
                device_id: device.id.clone(),
                cycle_interval_ms: 50,
                reconnect: ReconnectConfig::default(),
                auto_connect: true,
            },
        );
        println!(
            "[robot-server] device '{}' ({}) attached",
            device.id, device.kind
        );
    }

    // ── 5. AttachmentFactory: attach the Direct-Control sub-runtime ──
    if let Some(att) = &config.attachment {
        let runtime = factory::build_attachment(att)?;
        process.attach_attachment_runtime(
            runtime,
            Box::new(PermissiveInterlock),
            AttachmentRuntimeConfig {
                attachment_id: att.id.clone(),
                cycle_interval_ms: 20,
            },
        );
        println!(
            "[robot-server] attachment '{}' ({}) attached",
            att.id, att.kind
        );
    }

    // ── 6. Initialize, then demo: raise the lift and watch it complete ──
    process.send_command(ControlCommand::Initialize).await?;
    let has_attachment = !process.attachment_handles().is_empty();
    if has_attachment {
        process.attachment_handles()[0]
            .send(AttachmentCommand::Action(AttachmentAction::LiftUp))?;
        println!("[robot-server] attachment command: LiftUp");
    }

    // ── 7. Run for a short while, reporting state each step ──
    for step in 0..6 {
        tokio::time::sleep(Duration::from_millis(300)).await;
        // Collect owned so the &mut DeviceManager borrow ends before the
        // immutable attachment_handles() borrow below.
        let devices: Vec<(String, probe_runtime::DeviceState)> = process
            .device_manager()
            .device_states()
            .into_iter()
            .map(|(id, state)| (id.to_string(), state))
            .collect();
        let attachment_mode = process
            .attachment_handles()
            .first()
            .map_or_else(|| "—".to_string(), |h| h.mode().to_string());
        println!(
            "[robot-server] t={}ms devices={:?} attachment_mode={}",
            (step + 1) * 300,
            devices,
            attachment_mode,
        );
    }

    // ── 8. Graceful shutdown (attachments to safe rest, then threads) ──
    println!("[robot-server] shutting down");
    process.shutdown().await?;
    println!("[robot-server] OK — booted from ModelConfig, ran, and shut down cleanly");
    Ok(())
}
