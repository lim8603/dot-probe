//! Robot Control Server (hexagon) — boots a robot from a `ModelConfig.toml`
//! (ADR-006 §4/§5).
//!
//! Flow:
//!
//! ```text
//! ModelConfig.toml
//!   ── AlgoFactory ──→ localization / navigation / perception (ports)
//!   ── DeviceFactory ─→ virtual devices (safety devices onto the safety thread)
//!   ── AttachmentFactory → Direct-Control sub-runtime
//!        ↓
//!   RobotProcess::spawn  (RT threads + tokio tasks)
//!        ↓
//!   agent lower axis (ADR-048) → initialize → run until asked to stop
//!        ↓
//!   shutdown sequence: attachments to a safe rest, then the threads
//! ```
//!
//! The process stays up until the agent's `RequestStop` or an OS signal asks it to
//! stop; both run the same sequence. `--demo` instead raises the lift once, prints the
//! attachment mode for a moment and shuts down.
//!
//! Every device in the default model is virtual, so the binary
//! boots with no hardware — the Simulation-First payoff: the *real* control,
//! safety, device, and attachment runtimes all run, only the device layer is
//! swapped (ADR-017). A model path may be given, else the embedded
//! `models/virtual_default.toml` is used.
//!
//! ```text
//! robot-serve [model.toml] [--demo]
//! ```

mod factory;
mod managed;

use std::net::SocketAddr;
use std::time::Duration;

use probe_fleet_interface::types::{Capabilities, capability};
use probe_robot::runtime::RobotRuntimeConfig;
use probe_runtime::attachment_runtime::AttachmentRuntimeConfig;
use probe_runtime::config::ModelConfig;
use probe_runtime::control_thread::InitialPose;
use probe_runtime::{
    AttachmentAction, AttachmentCommand, ControlCommand, PermissiveInterlock, RobotProcess,
    RobotProcessConfig,
};

use managed::{LiveRobot, ManagedSurface, ShutdownRequest};

/// Embedded default model — also the parse fixture for the factory tests.
const DEFAULT_CONFIG: &str = include_str!("../models/virtual_default.toml");

/// Seconds the shutdown sequence may take when no one waiting named a grace.
const DEFAULT_SHUTDOWN_DEADLINE: Duration = Duration::from_secs(20);

/// Taken off an asker's grace so the sequence ends before the asker kills.
const SHUTDOWN_MARGIN: Duration = Duration::from_secs(2);

/// A debug build runs the real-time loops under the allocation guard, so a heap
/// call inside a guarded cycle aborts at once (ADR-078 P4). Release builds keep
/// the system allocator and skip the check.
#[cfg(debug_assertions)]
#[global_allocator]
static ALLOC_GUARD: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

/// The exit code when the runtime stopped without being asked to: a safety loop that
/// panicked, or a thread the supervisor found stalled. Not 0, so the agent restarts the
/// process under its restart option and counts the death toward a crash loop, and not
/// 1, a start that failed. 70 is `EX_SOFTWARE`, an internal software error.
const RUNTIME_STOPPED_EXIT: i32 = 70;

/// The runtime stopped without a stop request.
#[derive(Debug)]
struct RuntimeStopped;

impl std::fmt::Display for RuntimeStopped {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the robot runtime stopped on its own")
    }
}

impl std::error::Error for RuntimeStopped {}

#[tokio::main]
async fn main() {
    if let Err(e) = run().await {
        eprintln!("[robot-server] fatal: {e}");
        std::process::exit(if e.is::<RuntimeStopped>() {
            RUNTIME_STOPPED_EXIT
        } else {
            1
        });
    }
}

/// `robot-serve [model.toml] [--demo]`: the model path, if any, and whether to demo.
fn parse_args() -> Result<(Option<String>, bool), String> {
    let mut demo = false;
    let mut model_path = None;
    for arg in std::env::args().skip(1) {
        if arg == "--demo" {
            demo = true;
        } else if model_path.is_none() {
            model_path = Some(arg);
        } else {
            return Err(format!(
                "unexpected argument `{arg}` (robot-serve [model.toml] [--demo])"
            ));
        }
    }
    Ok((model_path, demo))
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let (model_path, demo) = parse_args()?;

    // ── 1. Load the model config (path, else embedded default) ──
    let toml = match model_path {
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

    // Read before any thread starts, so a bad address fails the start cleanly.
    let peer = if demo { None } else { Some(peer_addr()?) };

    // ── 2. AlgoFactory: assemble the algorithm strategies ──
    let localization = factory::localization_for(
        &config.algorithms.localization,
        config.simulation.map(|s| s.level),
    )?;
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
    let alarm_table = config.alarm_table()?;
    let field_sets = config.field_sets()?;
    let start_warning = config.start_warning()?;
    let mut process_config = RobotProcessConfig::new(robot_config)
        .with_control_interval(config.robot.control_interval_ms)
        .with_alarm_table(alarm_table.clone())
        .with_initial_pose(InitialPose::Wait {
            timeout: config
                .algorithms
                .localization
                .initial_pose_timeout_s
                .map(Duration::from_secs),
        });
    if let Some(field_sets) = field_sets {
        process_config = process_config.with_field_sets(field_sets);
    }
    if factory::takes_battery_from_device(&config) {
        process_config = process_config.with_battery_from_device();
    }
    process_config = process_config.with_start_warning(start_warning);
    let mut process = RobotProcess::spawn(process_config, localization, navigation, perception);

    // ── 4. DeviceFactory: assemble the devices, safety devices onto the safety thread ──
    let roles = factory::attach_devices(&mut process, &config)?;
    for (device, role) in config.devices.iter().zip(roles) {
        println!(
            "[robot-server] device '{}' ({}) attached: {role}",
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

    match peer {
        Some(peer) => serve(process, peer, alarm_table).await,
        None => demo_run(process).await,
    }
}

/// Opens the agent's lower axis, initializes the robot and runs until `RequestStop` or
/// an OS signal, then runs the shutdown sequence within the asker's grace. A runtime that
/// stops on its own ends the process with [`RUNTIME_STOPPED_EXIT`], so the agent sees
/// the death instead of a process that still answers.
///
/// # Errors
/// [`RuntimeStopped`] when the runtime stopped on its own; otherwise the lower axis
/// failing to bind, start-up, or a shutdown sequence that failed or overran.
async fn serve(
    process: RobotProcess,
    peer: SocketAddr,
    alarm_table: probe_robot::AlarmTable,
) -> Result<(), Box<dyn std::error::Error>> {
    // ── 6. The agent's lower axis, then initialize ──
    // Bound before the robot initializes: the agent judges installs by `Alive`, and
    // until start-up ends the answer is "not ready", not silence.
    let shutdown = ShutdownRequest::default();
    let liveness = process.liveness();
    let robot = LiveRobot::new(
        process.async_handle.duty_rx.clone(),
        process.async_handle.motion_rx.clone(),
        process.async_handle.alarms_rx.clone(),
        alarm_table,
        process
            .attachment_handles()
            .iter()
            .map(|h| (h.attachment_id().to_owned(), h.shared_mode()))
            .collect(),
        liveness.clone(),
    );
    drop(spawn_lower_axis(peer, robot, shutdown.clone())?);
    spawn_os_signal(shutdown.clone());
    process.send_command(ControlCommand::Initialize).await?;
    println!("[robot-server] running — waiting for RequestStop or a stop signal");

    // ── 7. Run until asked to stop, then the shutdown sequence ──
    let grace = tokio::select! {
        grace = shutdown.requested() => grace,
        () = liveness.stopped() => return end_stopped_runtime(process).await,
    };
    let deadline = grace.map_or(DEFAULT_SHUTDOWN_DEADLINE, |g| {
        g.saturating_sub(SHUTDOWN_MARGIN)
    });
    println!(
        "[robot-server] shutting down (within {}s)",
        deadline.as_secs()
    );
    match tokio::time::timeout(deadline, process.shutdown()).await {
        Ok(done) => done?,
        Err(_) => {
            return Err(format!(
                "the shutdown sequence did not end within {}s",
                deadline.as_secs()
            )
            .into());
        }
    }
    println!("[robot-server] stopped cleanly");
    Ok(())
}

/// The runtime stopped with nobody asking: joins its threads, which have already left
/// their loops, and ends with [`RuntimeStopped`].
async fn end_stopped_runtime(process: RobotProcess) -> Result<(), Box<dyn std::error::Error>> {
    tracing::error!("robot: the runtime stopped on its own — ending the process");
    match tokio::time::timeout(DEFAULT_SHUTDOWN_DEADLINE, process.shutdown()).await {
        Ok(Ok(())) => {}
        Ok(Err(e)) => tracing::error!("robot: joining the stopped runtime: {e}"),
        Err(_) => tracing::error!(
            "robot: the stopped runtime's threads did not end within {}s",
            DEFAULT_SHUTDOWN_DEADLINE.as_secs()
        ),
    }
    Err(RuntimeStopped.into())
}

/// `--demo`: initialize, raise the lift, watch the attachment mode go Idle → Active →
/// Holding, then shut down.
async fn demo_run(mut process: RobotProcess) -> Result<(), Box<dyn std::error::Error>> {
    process.send_command(ControlCommand::Initialize).await?;
    let has_attachment = !process.attachment_handles().is_empty();
    if has_attachment {
        process.attachment_handles()[0]
            .send(AttachmentCommand::Action(AttachmentAction::LiftUp))?;
        println!("[robot-server] attachment command: LiftUp");
    }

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

    println!("[robot-server] shutting down");
    process.shutdown().await?;
    println!("[robot-server] OK — booted from ModelConfig, ran, and shut down cleanly");
    Ok(())
}

/// `ROBOT_PEER_ADDR`: loopback only — the agent's lower axis has no authentication
/// and can stop the robot.
fn peer_addr() -> Result<SocketAddr, String> {
    let raw = std::env::var("ROBOT_PEER_ADDR")
        .ok()
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| managed::DEFAULT_PEER_ADDR.to_owned());
    let addr: SocketAddr = raw
        .parse()
        .map_err(|e| format!("ROBOT_PEER_ADDR `{raw}` is not an address: {e}"))?;
    if !addr.ip().is_loopback() {
        return Err(format!(
            "ROBOT_PEER_ADDR `{addr}` must be a loopback address — the agent's lower axis has \
             no authentication and can stop the robot"
        ));
    }
    Ok(addr)
}

/// The agent's lower axis (ADR-048): safety, health, `Alive` and the graceful stop.
/// Bound before it returns: the agent judges installs and hangs by `Alive`, so an
/// address already taken stops the start instead of leaving the robot unanswerable.
fn spawn_lower_axis(
    addr: SocketAddr,
    robot: LiveRobot,
    shutdown: ShutdownRequest,
) -> Result<tokio::task::JoinHandle<()>, String> {
    let incoming = tonic::transport::server::TcpIncoming::bind(addr)
        .map_err(|e| format!("the agent's lower axis cannot bind {addr}: {e}"))?
        .with_nodelay(Some(true));
    let package = std::env::var("ROBOT_PACKAGE_NAME")
        .ok()
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| managed::DEFAULT_PACKAGE_NAME.to_owned());
    println!("[robot-server] agent lower axis on http://{addr} as `{package}` (ROBOT_PEER_ADDR)");
    let surface = ManagedSurface::new(package, robot, shutdown);
    Ok(tokio::spawn(async move {
        let served = tonic::transport::Server::builder()
            .add_service(
                probe_proto::managedsw::managed_software_service_server::ManagedSoftwareServiceServer::new(surface),
            )
            .serve_with_incoming(incoming)
            .await;
        if let Err(e) = served {
            tracing::error!("robot: the agent's lower axis on {addr} stopped: {e}");
        }
    }))
}

/// The OS asks the process to stop: Ctrl-C everywhere, SIGTERM on Unix, Ctrl-Break
/// and console close on Windows. A second signal ends the process at once.
fn spawn_os_signal(shutdown: ShutdownRequest) {
    tokio::spawn(async move {
        os_stop_signal().await;
        if shutdown.request(None) {
            tracing::info!("robot: stop signal — running the shutdown sequence");
        }
        os_stop_signal().await;
        tracing::warn!("robot: second stop signal — ending without the shutdown sequence");
        std::process::exit(130);
    });
}

#[cfg(unix)]
async fn os_stop_signal() {
    use tokio::signal::unix::{SignalKind, signal};
    let Ok(mut terminate) = signal(SignalKind::terminate()) else {
        let _ = tokio::signal::ctrl_c().await;
        return;
    };
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = terminate.recv() => {}
    }
}

#[cfg(windows)]
async fn os_stop_signal() {
    use tokio::signal::windows::{ctrl_break, ctrl_close};
    let (Ok(mut brk), Ok(mut close)) = (ctrl_break(), ctrl_close()) else {
        let _ = tokio::signal::ctrl_c().await;
        return;
    };
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = brk.recv() => {}
        _ = close.recv() => {}
    }
}
