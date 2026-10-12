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
//! attachment mode for a moment and shuts down. `--port-demo` runs one equipment
//! handshake, a step as a dispatch carries it, against simulated equipment that
//! behaves as `--equipment` says, prints how it ended and shuts down.
//!
//! Every device in the default model is virtual, so the binary
//! boots with no hardware — the Simulation-First payoff: the *real* control,
//! safety, device, and attachment runtimes all run, only the device layer is
//! swapped (ADR-017). A model path may be given, else the embedded
//! `models/virtual_default.toml` is used.
//!
//! ```text
//! robot-serve [model.toml] [--demo | --port-demo <step.json> [--equipment <scenario>]]
//! ```

mod managed;

use std::net::SocketAddr;
use std::time::Duration;

use probe_device::{PioCapability, PioMedium};
use probe_fleet_interface::types::{Capabilities, capability};
use probe_robot::runtime::RobotRuntimeConfig;
use probe_runtime::DataStore;
use probe_runtime::attachment_runtime::AttachmentRuntimeConfig;
use probe_runtime::config::ModelConfig;
use probe_runtime::control_thread::InitialPose;
use probe_runtime::maintenance::MaintenanceConfig;
use probe_runtime::{
    AttachmentAction, AttachmentCommand, ControlCommand, PermissiveInterlock, RobotProcess,
    RobotProcessConfig,
};

use managed::{LiveRobot, ManagedSurface, ShutdownRequest};
use probe_robot_server::counters::{
    self, COMMIT_INTERVAL, CounterBook, CounterWriterHandle, items,
};
use probe_robot_server::data_dir::{self, DataDir};
use probe_robot_server::dock_marker::DockMarker;
use probe_robot_server::fleet_link::mqtt::{Brokers, PortTools, RobotFeed};
use probe_robot_server::fleet_link::{Identity, Link};
use probe_robot_server::host_memory::HostMemory;
use probe_robot_server::sampler::{Sampler, Sources};
use probe_robot_server::{factory, lifetime, log_queue, tick_report};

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

/// The exit code when a person asked for a system reset at the robot: the agent starts
/// the process again whatever its restart option, so the start-up check runs from the
/// beginning, and does not count it toward a crash loop. 75 is `EX_TEMPFAIL`, a failure
/// to try again. See ADR-090 and ADR-048.
const SYSTEM_RESET_EXIT: i32 = 75;

/// The variable in which the agent names the exit codes it starts the process again on.
const RESPAWN_EXIT_CODES_ENV: &str = "PROBE_RESPAWN_EXIT_CODES";

/// A person asked for a system reset; the process has shut down for it.
#[derive(Debug)]
struct SystemReset;

impl std::fmt::Display for SystemReset {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a system reset was asked for at the robot")
    }
}

impl std::error::Error for SystemReset {}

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
    let flush = match init_tracing() {
        Ok(flush) => flush,
        Err(e) => {
            eprintln!("fatal: no log writer: {e}");
            std::process::exit(1);
        }
    };
    let result = run().await;
    if let Err(e) = &result {
        tracing::error!("fatal: {e}");
    }
    // Every line out before the process ends.
    drop(flush);
    if let Err(e) = result {
        // The reason the process ends, where whoever started it reads it.
        eprintln!("[robot-server] fatal: {e}");
        std::process::exit(if e.is::<RuntimeStopped>() {
            RUNTIME_STOPPED_EXIT
        } else if e.is::<SystemReset>() {
            SYSTEM_RESET_EXIT
        } else {
            1
        });
    }
}

/// Logs to stdout through the log queue, at info unless `RUST_LOG` says otherwise,
/// every line stamped in UTC (RFC 3339, `Z`) and never in local time: a robot left
/// off across a daylight-saving change, or one whose time zone rules are stale,
/// would log hours apart from the fleet. The start line gives the local offset. See
/// ADR-088.
fn init_tracing() -> std::io::Result<log_queue::Flush> {
    use std::io::IsTerminal;
    let (writer, flush) = log_queue::start()?;
    tracing_subscriber::fmt()
        .with_writer(writer)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .with_timer(tracing_subscriber::fmt::time::SystemTime)
        .with_ansi(std::io::stdout().is_terminal())
        .init();
    Ok(flush)
}

/// What `robot-serve` was asked to do.
enum Mode {
    /// Serve the agent until asked to stop.
    Serve,
    /// Raise the lift once and shut down.
    Demo,
    /// Run one equipment handshake against simulated equipment and shut down.
    PortDemo {
        /// Path to the step, as JSON.
        step: String,
        /// How the equipment behaves: `normal`, `stall:N`, `error:N` or `silent`.
        equipment: String,
    },
}

const USAGE: &str = "robot-serve [model.toml] [--demo | --port-demo <step.json> [--equipment <normal|stall:N|error:N|silent>]]";

/// The model path, if any, and what to do.
fn parse_args() -> Result<(Option<String>, Mode), String> {
    let mut args = std::env::args().skip(1);
    let mut model_path = None;
    let mut mode = Mode::Serve;
    let mut equipment = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--demo" => mode = Mode::Demo,
            "--port-demo" => {
                let step = args
                    .next()
                    .ok_or(format!("--port-demo needs a step ({USAGE})"))?;
                mode = Mode::PortDemo {
                    step,
                    equipment: String::new(),
                };
            }
            "--equipment" => {
                equipment = Some(
                    args.next()
                        .ok_or(format!("--equipment needs a scenario ({USAGE})"))?,
                );
            }
            _ if model_path.is_none() => model_path = Some(arg),
            _ => return Err(format!("unexpected argument `{arg}` ({USAGE})")),
        }
    }
    if let Some(scenario) = equipment {
        let Mode::PortDemo { equipment, .. } = &mut mode else {
            return Err(format!("--equipment goes with --port-demo ({USAGE})"));
        };
        *equipment = scenario;
    }
    Ok((model_path, mode))
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let boot = probe_robot_server::boot::Boot::start();
    tracing::info!(
        "starting: boot {} · local time is UTC{}",
        boot.id,
        boot.utc_offset
    );
    let (model_path, mode) = parse_args()?;

    // ── 1. Load the model config (path, else embedded default) ──
    let toml = match model_path {
        Some(path) => std::fs::read_to_string(&path).map_err(|e| format!("model `{path}`: {e}"))?,
        None => DEFAULT_CONFIG.to_string(),
    };
    let config = ModelConfig::from_toml_str(&toml)?;
    tracing::info!(
        "model='{}' control_interval={}ms",
        config.robot.name,
        config.robot.control_interval_ms
    );

    // A field robot's model sets `[realtime] mode = "required"`, so an error
    // here stops the start before any robot thread runs.
    let realtime = probe_runtime::realtime::prepare(&config.realtime)?;
    tracing::info!("realtime: {realtime}");

    // Read before any thread starts, so a bad address or data directory fails the
    // start cleanly. The demos keep nothing.
    let (peer, fleet, data_path) = match mode {
        Mode::Serve => (
            Some(peer_addr()?),
            fleet_from_env()?,
            Some(data_dir::configured()?),
        ),
        Mode::Demo | Mode::PortDemo { .. } => (None, None, None),
    };
    let step_json = match &mode {
        Mode::PortDemo { step, .. } => Some(std::fs::read_to_string(step)?),
        Mode::Serve | Mode::Demo => None,
    };
    let docking = docking_model(&config)?;

    let robot_id = fleet
        .as_ref()
        .map_or_else(uuid::Uuid::new_v4, |(id, _)| *id);
    let (mut process, alarm_table) = spawn_robot(&config, robot_id)?;

    // ── 4. DeviceFactory: assemble the devices, safety devices onto the safety thread ──
    let fitted = factory::attach_devices(&mut process, &config)?;
    for (device, role) in config.devices.iter().zip(&fitted.roles) {
        tracing::info!("device '{}' ({}) attached: {role}", device.id, device.kind);
    }
    let mut pio = fitted.pio;

    // ── 4b. --port-demo: simulated equipment the PIO module and the conveyor reach ──
    #[cfg(feature = "virtual")]
    let port_demo = match (&mode, &step_json) {
        (Mode::PortDemo { equipment, .. }, Some(step)) => Some(
            probe_robot_server::port_demo::PortDemo::set_up(&mut process, step, equipment)?,
        ),
        _ => None,
    };
    #[cfg(not(feature = "virtual"))]
    if step_json.is_some() {
        return Err("--port-demo needs the virtual feature".into());
    }

    // ── 5. AttachmentFactory: attach the Direct-Control sub-runtime ──
    if let Some(att) = &config.attachment {
        #[cfg(feature = "virtual")]
        let demo_peer = port_demo
            .as_ref()
            .map(probe_robot_server::port_demo::PortDemo::transfer_peer);
        #[cfg(not(feature = "virtual"))]
        let demo_peer = None;
        let transfer_peer = demo_peer.or_else(|| pio.as_mut().and_then(|p| p.transfer_peer.take()));
        let runtime = factory::build_attachment(att, transfer_peer)?;
        process.attach_attachment_runtime(
            runtime,
            Box::new(PermissiveInterlock),
            AttachmentRuntimeConfig {
                attachment_id: att.id.clone(),
                cycle_interval_ms: 20,
            },
        );
        tracing::info!("attachment '{}' ({}) attached", att.id, att.kind);
    }

    #[cfg(feature = "virtual")]
    if let Some(port_demo) = port_demo {
        let ended = port_demo.run(&process, &docking).await;
        process.shutdown().await?;
        tracing::info!("port work: {}", ended?);
        return Ok(());
    }
    // ── 5b. The data directory: lifetime counters and the dock marker ──
    let (dock_marker, counter_writer) = keep_lifetime(&mut process, data_path).await;
    let counters = counter_writer.as_ref().map(CounterWriterHandle::book);

    let charge = charge_contactor(&process, &fitted.roles);
    let fleet = fleet.map(|(robot_id, brokers)| {
        FleetStart::new(
            &config,
            (robot_id, brokers),
            boot,
            alarm_table.clone(),
            (pio, charge),
            docking,
            (dock_marker, counters),
        )
    });
    match peer {
        Some(peer) => serve_counted(process, peer, alarm_table, fleet, counter_writer).await,
        None => demo_run(process).await,
    }
}

/// How the model docks.
fn docking_model(
    config: &ModelConfig,
) -> Result<probe_robot_server::port_work::DockingModel, Box<dyn std::error::Error>> {
    Ok(probe_robot_server::port_work::DockingModel {
        sides: config.transfer_sides()?,
        tolerance: config.dock_tolerance()?,
        kinematics: config.kinematics()?.0,
        tuning: config.leg_tuning()?,
    })
}

/// [`serve`], then the lifetime counters' last commit once the process has shut down
/// and nothing counts any more.
async fn serve_counted(
    process: RobotProcess,
    peer: SocketAddr,
    alarm_table: probe_robot::AlarmTable,
    fleet: Option<FleetStart>,
    counter_writer: Option<CounterWriterHandle>,
) -> Result<(), Box<dyn std::error::Error>> {
    let served = serve(process, peer, alarm_table, fleet).await;
    if let Some(writer) = counter_writer {
        writer.join().await;
    }
    served
}

/// Opens the data directory at `path`, counts this start in the lifetime counters and
/// starts their writer; returns the dock marker and the writer, each `None` when it
/// cannot be kept, and both without a `path`, as in the demos. Neither a directory
/// that cannot be created nor a store that cannot be opened stops the robot: it runs
/// without what they keep.
async fn keep_lifetime(
    process: &mut RobotProcess,
    path: Option<std::path::PathBuf>,
) -> (Option<DockMarker>, Option<CounterWriterHandle>) {
    let Some(path) = path else {
        return (None, None);
    };
    let sender = process.async_handle.sender();
    let dir = match DataDir::at(path) {
        Ok(dir) => dir,
        Err(e) => {
            sender.set_data_store_failed(DataStore::Counters, true);
            sender.set_data_store_failed(DataStore::DockMarker, true);
            tracing::warn!(
                "{e}: running without lifetime counters or a dock marker ({})",
                data_dir::ENV
            );
            return (None, None);
        }
    };
    tracing::info!(
        "data directory {} ({})",
        dir.path().display(),
        data_dir::ENV
    );
    let marker = DockMarker::in_dir(dir.path());
    if marker.is_set() {
        tracing::info!("the robot stood docked when it last stopped");
    }
    let writer = match lifetime::start(&dir).await {
        Ok(lifetime) => {
            tracing::info!(
                "lifetime counters: start {} · host boot {}",
                lifetime.book.value(items::SERVER_STARTS),
                lifetime.book.value(items::OS_BOOTS)
            );
            let sources = Sources {
                duty: process.async_handle.duty_rx.clone(),
                tally: std::sync::Arc::clone(&process.async_handle.tally),
            };
            let mut sampler = Sampler::new(std::sync::Arc::clone(&lifetime.book), sources.read());
            let writer = counters::spawn(
                std::sync::Arc::new(lifetime.store.clone()),
                lifetime.book,
                COMMIT_INTERVAL,
                move |failed| sender.set_data_store_failed(DataStore::Counters, failed),
                move || sampler.sample(sources.read()),
            );
            process.attach_maintenance(Box::new(lifetime.store), MaintenanceConfig::default());
            Some(writer)
        }
        Err(e) => {
            tracing::warn!("lifetime counters: {e}; running without them");
            process
                .async_handle
                .sender()
                .set_data_store_failed(DataStore::Counters, true);
            None
        }
    };
    (Some(marker), writer)
}

/// The charge sequence's end of the charge contactor, when a contactor bank is
/// fitted to close it.
fn charge_contactor(
    process: &RobotProcess,
    roles: &[factory::DeviceRole],
) -> Option<probe_runtime::ChargeContactor> {
    roles
        .contains(&factory::DeviceRole::Contactor)
        .then(|| process.charge_contactor().ok())
        .flatten()
}

/// The robot's link to its fleet, ready to start.
struct FleetStart {
    link: Link,
    brokers: Brokers,
    /// The transfer device has a load sensor.
    senses_load: bool,
    /// How the robot works at equipment, when it has a PIO module.
    port: Option<PortTools>,
    /// The lifetime counters, when the robot keeps them.
    counters: Option<std::sync::Arc<CounterBook>>,
}

impl FleetStart {
    /// The link of the robot `config` builds, `fleet` naming its id and brokers,
    /// for this `boot`; `pio` is its PIO module, if it has one; `dock_marker` keeps
    /// its docking across a stop and `counters` count its tasks and transfers, when it
    /// has a data directory.
    fn new(
        config: &ModelConfig,
        (robot_id, brokers): (uuid::Uuid, Brokers),
        boot: probe_robot_server::boot::Boot,
        alarm_table: probe_robot::AlarmTable,
        (pio, charge): (
            Option<factory::FittedPio>,
            Option<probe_runtime::ChargeContactor>,
        ),
        docking: probe_robot_server::port_work::DockingModel,
        (dock_marker, counters): (Option<DockMarker>, Option<std::sync::Arc<CounterBook>>),
    ) -> Self {
        let table = alarm_table.clone();
        Self {
            link: Link::new(
                Identity {
                    robot_id,
                    model: config.robot.name.clone(),
                    capabilities: fitted_capabilities(
                        config,
                        pio.as_ref().map(|p| p.media),
                        charge.is_some(),
                    ),
                    charges: charge.is_some(),
                    docking: docking.clone(),
                },
                boot,
                alarm_table,
            ),
            brokers,
            senses_load: config.attachment.as_ref().is_some_and(factory::senses_load),
            port: pio.map(|p| PortTools {
                pio: tokio::sync::Mutex::new(p.handle),
                docking,
                set_up: p.set_up,
                charge,
                alarm_table: table,
                dock_marker,
            }),
            counters,
        }
    }
}

/// `ROBOT_ID`: the robot's id in the fleet's roster, which names its broker
/// tenant and topics; the brokers as [`Brokers::from_env`] reads them. Without
/// `ROBOT_ID` the robot runs with no fleet link.
fn fleet_from_env() -> Result<Option<(uuid::Uuid, Brokers)>, String> {
    let Some(raw) = std::env::var("ROBOT_ID")
        .ok()
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
    else {
        tracing::info!("no ROBOT_ID: running without a fleet link");
        return Ok(None);
    };
    let robot_id =
        uuid::Uuid::parse_str(&raw).map_err(|e| format!("ROBOT_ID `{raw}` is not a uuid: {e}"))?;
    Ok(Some((robot_id, Brokers::from_env()?)))
}

/// What the model fits, by the fleet's capability names: what the robot
/// announces, so the fleet gives it only work it can carry out. `pio` is the
/// media of its PIO module, if it has one; `charges`, whether a charge contactor
/// is fitted.
fn fitted_capabilities(
    config: &ModelConfig,
    pio: Option<PioCapability>,
    charges: bool,
) -> Vec<String> {
    let mut fitted = vec![capability::NAVIGATION.to_owned()];
    if let Some(attachment) = &config.attachment {
        fitted.push(capability::LOAD_HANDLING.to_owned());
        if factory::senses_load(attachment) {
            fitted.push(capability::PAYLOAD_PRESENCE_DETECTION.to_owned());
        }
    }
    for (medium, name) in [
        (PioMedium::Rf, capability::PIO_RF),
        (PioMedium::Ir, capability::PIO_IR),
    ] {
        if pio.is_some_and(|media| media.speaks(medium)) {
            fitted.push(name.to_owned());
        }
    }
    if charges {
        fitted.push(capability::CHARGE_CONTACTOR.to_owned());
    }
    fitted
}

/// Assembles the model's algorithm strategies and spawns the robot process on them;
/// returns it with the alarm table it grades by.
fn spawn_robot(
    config: &ModelConfig,
    robot_id: uuid::Uuid,
) -> Result<(RobotProcess, probe_robot::AlarmTable), Box<dyn std::error::Error>> {
    // ── 2. AlgoFactory: assemble the algorithm strategies ──
    let localization =
        factory::localization_for(&config.algorithms.localization, config.simulation)?;
    let navigation = factory::build_navigation(&config.algorithms.navigation)?;
    let perception = factory::build_perception(&config.algorithms.perception)?;
    tracing::info!(
        "algorithms: localization={} navigation={} perception={}",
        config.algorithms.localization.kind,
        config.algorithms.navigation.kind,
        config.algorithms.perception.kind,
    );

    // ── 3. Spawn the robot process (RT threads + tokio tasks) ──
    let mut caps = Capabilities::new();
    caps.add(capability::NAVIGATION);
    let (kinematics, wheelbase) = config.kinematics()?;
    let mut robot_config =
        RobotRuntimeConfig::new(robot_id, caps).with_kinematics(kinematics, wheelbase);
    if let Some(start) = config.simulation.and_then(|s| s.start) {
        robot_config = robot_config.with_position(start.x, start.y, start.theta);
    }
    let alarm_table = config.alarm_table()?;
    let field_sets = config.field_sets()?;
    let start_warning = config.start_warning()?;
    let leg_tuning = config.leg_tuning()?;
    let mut process_config = RobotProcessConfig::new(robot_config)
        .with_leg_tuning(leg_tuning)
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
    if factory::takes_battery_from_device(config) {
        process_config = process_config.with_battery_from_device();
    }
    process_config = process_config
        .with_start_warning(start_warning)
        .with_system_reset(probe_runtime::SystemResetConfig {
            long_press_ms: config.long_press_ms()?,
            agent: agent_respawns_on(
                std::env::var(RESPAWN_EXIT_CODES_ENV).ok().as_deref(),
                SYSTEM_RESET_EXIT,
            ),
        });
    let process = RobotProcess::spawn(process_config, localization, navigation, perception);
    Ok((process, alarm_table))
}

/// Whether the agent's list of exit codes it starts the process again on (comma
/// separated, as `PROBE_RESPAWN_EXIT_CODES` gives it) holds `code`. Without the list no
/// agent will.
fn agent_respawns_on(codes: Option<&str>, code: i32) -> bool {
    codes.is_some_and(|codes| {
        codes
            .split(',')
            .any(|c| c.trim().parse::<i32>() == Ok(code))
    })
}

/// Ends the run for a system reset when the robot takes one, and logs one it refused.
fn watch_system_reset(
    mut events: tokio::sync::broadcast::Receiver<probe_robot::runtime::RuntimeEvent>,
    shutdown: ShutdownRequest,
    asked: std::sync::Arc<std::sync::atomic::AtomicBool>,
) {
    use probe_robot::runtime::RuntimeEvent;
    tokio::spawn(async move {
        loop {
            match events.recv().await {
                Ok(RuntimeEvent::SystemResetRequested) => {
                    // A stop already under way, such as the agent's for an update,
                    // keeps its own meaning: the process must not come back against it.
                    if shutdown.request(None) {
                        tracing::warn!("robot: system reset asked for at the robot — restarting");
                        asked.store(true, std::sync::atomic::Ordering::Release);
                    }
                    return;
                }
                Ok(RuntimeEvent::SystemResetRefused { reason }) => {
                    tracing::warn!("robot: system reset refused: {}", reason.name());
                }
                Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
            }
        }
    });
}

/// Opens the agent's lower axis, initializes the robot, starts its fleet link when
/// it has one and runs until `RequestStop` or an OS signal, then runs the shutdown
/// sequence within the asker's grace. A runtime that stops on its own ends the
/// process with [`RUNTIME_STOPPED_EXIT`], so the agent sees the death instead of a
/// process that still answers.
///
/// # Errors
/// [`RuntimeStopped`] when the runtime stopped on its own; otherwise the lower axis
/// failing to bind, start-up, or a shutdown sequence that failed or overran.
async fn serve(
    process: RobotProcess,
    peer: SocketAddr,
    alarm_table: probe_robot::AlarmTable,
    fleet: Option<FleetStart>,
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
    let host = HostMemory::default();
    let sender = process.async_handle.sender();
    tokio::spawn(
        host.clone()
            .follow(move |grade| sender.set_host_memory(grade)),
    );
    drop(spawn_lower_axis(peer, robot, shutdown.clone(), host)?);
    spawn_os_signal(shutdown.clone());
    let system_reset = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    watch_system_reset(
        process.async_handle.subscribe_events(),
        shutdown.clone(),
        system_reset.clone(),
    );
    let tick_report = tick_report::path_from_env().map(|path| {
        let threads = process.tick_stats();
        let task = tick_report::spawn(path.clone(), threads.clone());
        (path, threads, task)
    });
    process.send_command(ControlCommand::Initialize).await?;
    if let Some(fleet) = fleet {
        let feed = RobotFeed {
            motion: process.async_handle.motion_rx.clone(),
            duty: process.async_handle.duty_rx.clone(),
            alarms: process.async_handle.alarms_rx.clone(),
            events: process.async_handle.subscribe_events(),
            control: process.async_handle.sender(),
            transfer: process
                .attachment_handles()
                .first()
                .map(probe_runtime::AttachmentRuntimeHandle::ends),
            senses_load: fleet.senses_load,
            port: fleet.port,
            counters: fleet.counters,
        };
        tracing::info!(
            "fleet link: robot {} via {:?}{}",
            fleet.link.robot_id(),
            fleet.brokers.addrs,
            if fleet.brokers.tls.is_some() {
                " over mutual TLS"
            } else {
                " in plaintext"
            }
        );
        probe_robot_server::fleet_link::mqtt::spawn(fleet.link, feed, fleet.brokers)?;
    }
    tracing::info!("running — waiting for RequestStop or a stop signal");

    // ── 7. Run until asked to stop, then the shutdown sequence ──
    let grace = tokio::select! {
        grace = shutdown.requested() => grace,
        () = liveness.stopped() => return end_stopped_runtime(process).await,
    };
    let deadline = grace.map_or(DEFAULT_SHUTDOWN_DEADLINE, |g| {
        g.saturating_sub(SHUTDOWN_MARGIN)
    });
    tracing::info!("shutting down (within {}s)", deadline.as_secs());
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
    if let Some((path, threads, task)) = tick_report {
        task.abort();
        if let Err(e) = tick_report::write(&path, &threads) {
            tracing::warn!("tick report: cannot write {}: {e}", path.display());
        }
    }
    tracing::info!("stopped cleanly");
    if system_reset.load(std::sync::atomic::Ordering::Acquire) {
        return Err(SystemReset.into());
    }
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
        tracing::info!("attachment command: LiftUp");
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
        tracing::info!(
            "t={}ms devices={:?} attachment_mode={}",
            (step + 1) * 300,
            devices,
            attachment_mode,
        );
    }

    tracing::info!("shutting down");
    process.shutdown().await?;
    tracing::info!("OK — booted from ModelConfig, ran, and shut down cleanly");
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
    host: HostMemory,
) -> Result<tokio::task::JoinHandle<()>, String> {
    let incoming = tonic::transport::server::TcpIncoming::bind(addr)
        .map_err(|e| format!("the agent's lower axis cannot bind {addr}: {e}"))?
        .with_nodelay(Some(true));
    let package = std::env::var("ROBOT_PACKAGE_NAME")
        .ok()
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| managed::DEFAULT_PACKAGE_NAME.to_owned());
    tracing::info!("agent lower axis on http://{addr} as `{package}` (ROBOT_PEER_ADDR)");
    let surface = ManagedSurface::new(package, robot, shutdown, host);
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

#[cfg(test)]
mod tests {
    use super::*;
    use probe_robot::runtime::RuntimeEvent;
    use probe_robot::system_reset::SystemResetRefusal;

    #[test]
    fn the_agent_respawns_only_on_the_codes_it_names() {
        assert!(agent_respawns_on(Some("70, 75"), SYSTEM_RESET_EXIT));
        assert!(!agent_respawns_on(Some("70"), SYSTEM_RESET_EXIT));
        assert!(!agent_respawns_on(Some(""), SYSTEM_RESET_EXIT));
        assert!(!agent_respawns_on(None, SYSTEM_RESET_EXIT), "no agent");
    }

    fn watched(
        already_stopping: bool,
    ) -> (
        tokio::sync::broadcast::Sender<RuntimeEvent>,
        ShutdownRequest,
        std::sync::Arc<std::sync::atomic::AtomicBool>,
    ) {
        let (tx, rx) = tokio::sync::broadcast::channel(8);
        let shutdown = ShutdownRequest::default();
        if already_stopping {
            assert!(shutdown.request(None));
        }
        let asked = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        watch_system_reset(rx, shutdown.clone(), asked.clone());
        (tx, shutdown, asked)
    }

    #[tokio::test]
    async fn a_system_reset_the_robot_takes_ends_the_run_for_a_restart() {
        let (tx, shutdown, asked) = watched(false);
        tx.send(RuntimeEvent::SystemResetRefused {
            reason: SystemResetRefusal::Moving,
        })
        .unwrap();
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(!shutdown.is_requested(), "a refusal ends nothing");

        tx.send(RuntimeEvent::SystemResetRequested).unwrap();
        tokio::time::timeout(Duration::from_secs(2), shutdown.requested())
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(asked.load(std::sync::atomic::Ordering::Acquire));
    }

    #[tokio::test]
    async fn a_stop_already_under_way_keeps_its_own_ending() {
        let (tx, _shutdown, asked) = watched(true);
        tx.send(RuntimeEvent::SystemResetRequested).unwrap();
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(
            !asked.load(std::sync::atomic::Ordering::Acquire),
            "the process must not come back against the agent's stop"
        );
    }
}
