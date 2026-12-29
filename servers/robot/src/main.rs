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

use probe_runtime::config::ModelConfig;
use probe_runtime::{AttachmentAction, AttachmentCommand, ControlCommand, RobotProcess};

use managed::{LiveRobot, ManagedSurface, ShutdownRequest};
use probe_robot_server::assembly::{self, AssembledRobot, RobotSpec};
use probe_robot_server::data_dir;
use probe_robot_server::fleet_link::mqtt::Brokers;
use probe_robot_server::host_memory::HostMemory;
use probe_robot_server::kept_frontier::FrontierKeeper;
use probe_robot_server::kept_settings::SettingsKeeper;
use probe_robot_server::{log_queue, rt_late, tick_report};

/// Embedded default model — also the parse fixture for the factory tests.
const DEFAULT_CONFIG: &str = include_str!("../models/virtual_default.toml");

/// Seconds the shutdown sequence may take when no one waiting named a grace.
const DEFAULT_SHUTDOWN_DEADLINE: Duration = Duration::from_secs(20);

/// Taken off an asker's grace so the sequence ends before the asker kills.
const SHUTDOWN_MARGIN: Duration = Duration::from_secs(2);

/// How long the end of a robot whose runtime stopped waits for its last records to reach
/// the disk: the agent starts it again only once it ended.
const KEPT_WITHIN: Duration = Duration::from_secs(5);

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

/// The runtime stopped without a stop request, by itself for the reason it gives.
#[derive(Debug)]
struct RuntimeStopped(Option<String>);

impl std::fmt::Display for RuntimeStopped {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the robot runtime stopped on its own")?;
        self.0.iter().try_for_each(|why| write!(f, ": {why}"))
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
    let result = Box::pin(run()).await;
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
    let restarted_on_reset = agent_respawns_on(
        std::env::var(RESPAWN_EXIT_CODES_ENV).ok().as_deref(),
        SYSTEM_RESET_EXIT,
    );
    let robot_id = fleet
        .as_ref()
        .map_or_else(uuid::Uuid::new_v4, |(id, _)| *id);

    #[cfg(feature = "virtual")]
    if let (Mode::PortDemo { equipment, .. }, Some(step)) = (&mode, &step_json) {
        return port_demo_run(&config, robot_id, restarted_on_reset, step, equipment).await;
    }
    #[cfg(not(feature = "virtual"))]
    if step_json.is_some() {
        return Err("--port-demo needs the virtual feature".into());
    }

    let robot = assembly::assemble(
        &config,
        RobotSpec {
            robot_id,
            brokers: fleet.map(|(_, brokers)| brokers),
            data_dir: data_path,
            boot,
            restarted_on_reset,
        },
    )
    .await?;
    match peer {
        // On the heap: the fleet link's future is large, and is awaited once.
        Some(peer) => Box::pin(serve_counted(robot, peer)).await,
        None => demo_run(robot.process).await,
    }
}

/// `--port-demo`: one equipment handshake against simulated equipment that behaves
/// as `equipment` says, then the shutdown sequence.
#[cfg(feature = "virtual")]
async fn port_demo_run(
    config: &ModelConfig,
    robot_id: uuid::Uuid,
    restarted_on_reset: bool,
    step: &str,
    equipment: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let docking = assembly::docking_model(config)?;
    let (mut process, _) = assembly::spawn_robot(config, robot_id, restarted_on_reset)?;
    let work_until = assembly::attach_devices(&mut process, config)?.work_until;
    let port_demo = probe_robot_server::port_demo::PortDemo::set_up(&mut process, step, equipment)?;
    assembly::attach_attachment(
        &mut process,
        config,
        |_| Some(port_demo.transfer_peer()),
        &work_until,
    )?;
    let senses_load = config
        .attachment
        .as_ref()
        .is_some_and(probe_robot_server::factory::senses_load);
    let ended = port_demo.run(&process, &docking, senses_load).await;
    process.shutdown().await?;
    tracing::info!("port work: {}", ended?);
    Ok(())
}

/// [`serve`], then the lifetime counters' last commit once the process has shut down
/// and nothing counts any more, then the fleet link's last word: the state as the
/// robot ends and that commit's row, sent before the link leaves its broker within
/// what is left of the shutdown deadline. A row that cannot go out stays committed
/// and goes out on the next start; without this it went out only then, and a
/// controller replaced in between took it with it. See ADR-091.
async fn serve_counted(
    mut robot: AssembledRobot,
    peer: SocketAddr,
) -> Result<(), Box<dyn std::error::Error>> {
    let counter_writer = robot.counter_writer.take();
    let link = robot.link_ending();
    let ends_by = std::sync::Mutex::new(None);
    let served = Box::pin(serve(robot, peer, &ends_by)).await;
    if let Some(writer) = counter_writer {
        writer.join().await;
    }
    if let Some(link) = link.get() {
        let ends_by = *ends_by
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let within = ends_by.map_or(LINK_CLOSE_LIMIT, |by| {
            by.saturating_duration_since(tokio::time::Instant::now())
                .min(LINK_CLOSE_LIMIT)
        });
        if link.close(within).await {
            tracing::info!("fleet link: the last state and counters row reached the broker");
        } else {
            tracing::warn!(
                "fleet link: the last state and counters row did not go out before the end; \
                 the row stays committed and goes out on the next start"
            );
        }
    }
    served
}

/// The longest the fleet link's last word may hold the end of the process, within
/// the shutdown deadline when there is one: a broker that answers takes a few
/// milliseconds, and a link that is going should not hold a stop for long.
const LINK_CLOSE_LIMIT: Duration = Duration::from_secs(2);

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
    mut robot: AssembledRobot,
    peer: SocketAddr,
    ends_by: &std::sync::Mutex<Option<tokio::time::Instant>>,
) -> Result<(), Box<dyn std::error::Error>> {
    // ── 6. The agent's lower axis, then initialize ──
    // Bound before the robot initializes: the agent judges installs by `Alive`, and
    // until start-up ends the answer is "not ready", not silence.
    let shutdown = ShutdownRequest::default();
    let process = &robot.process;
    let liveness = process.liveness();
    let live = LiveRobot::new(
        process.async_handle.duty_rx.clone(),
        process.async_handle.motion_rx.clone(),
        process.async_handle.alarms_rx.clone(),
        process.async_handle.sender().judged(),
        process
            .attachment_handles()
            .iter()
            .map(|h| (h.attachment_id().to_owned(), h.shared_mode()))
            .collect(),
        liveness.clone(),
    )
    .with_link_work(robot.link_work());
    let host = HostMemory::default();
    let sender = process.async_handle.sender();
    tokio::spawn(host.clone().follow(move |status| {
        sender.set_host_memory(status.grade);
        sender.set_host_memory_unreported(status.unreported);
    }));
    drop(spawn_lower_axis(peer, live, shutdown.clone(), host)?);
    spawn_os_signal(shutdown.clone());
    let system_reset = robot.system_reset.clone();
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
    robot.start().await?;
    let kept = robot.kept_work();
    let kept_settings = robot.kept_settings();
    let alarm_params = robot.alarm_params.clone();
    let process = robot.process;
    let sender = process.async_handle.sender();
    tokio::spawn(rt_late::watch(
        process.tick_stats(),
        alarm_params,
        move |late| {
            sender.set_rt_late(late);
        },
    ));
    tracing::info!("running — waiting for RequestStop or a stop signal");

    // ── 7. Run until asked to stop, then the shutdown sequence ──
    let grace = tokio::select! {
        grace = shutdown.requested() => grace,
        () = liveness.stopped() => {
            return end_stopped_runtime(process, kept.as_deref(), kept_settings.as_deref()).await;
        }
    };
    let deadline = grace.map_or(DEFAULT_SHUTDOWN_DEADLINE, |g| {
        g.saturating_sub(SHUTDOWN_MARGIN)
    });
    tracing::info!("shutting down (within {}s)", deadline.as_secs());
    let began = tokio::time::Instant::now();
    *ends_by
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(began + deadline);
    let ended = tokio::time::timeout(deadline, process.shutdown()).await;
    // However the sequence ended: the next start goes on from these, and runs by the
    // settings with its fleet down.
    let left = deadline.saturating_sub(began.elapsed());
    keep_newest(kept.as_deref(), kept_settings.as_deref(), left).await;
    match ended {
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
        // The fleet link's last word, sent as the program ends, says so.
        return Err(SystemReset.into());
    }
    Ok(())
}

/// Waits, at most `within` in all, until the `work` the robot reported last, a task
/// finished just before the stop included, and the `settings` its fleet set last are on
/// disk for the next start. See ADR-091.
async fn keep_newest(
    work: Option<&FrontierKeeper>,
    settings: Option<&SettingsKeeper>,
    within: Duration,
) {
    let began = tokio::time::Instant::now();
    if let Some(work) = work
        && !work.flush(within).await
    {
        tracing::warn!("kept work: the newest record did not reach the disk before the stop");
    }
    if let Some(settings) = settings
        && !settings.flush(within.saturating_sub(began.elapsed())).await
    {
        tracing::warn!("kept settings: the newest did not reach the disk before the stop");
    }
}

/// The runtime stopped with nobody asking: joins its threads, which have already left
/// their loops, keeps the last of `work` and `settings` and ends with [`RuntimeStopped`].
async fn end_stopped_runtime(
    process: RobotProcess,
    work: Option<&FrontierKeeper>,
    settings: Option<&SettingsKeeper>,
) -> Result<(), Box<dyn std::error::Error>> {
    let stopped = RuntimeStopped(process.liveness().why_stopped().map(str::to_owned));
    tracing::error!("{stopped} — ending the process");
    match tokio::time::timeout(DEFAULT_SHUTDOWN_DEADLINE, process.shutdown()).await {
        Ok(Ok(())) => {}
        Ok(Err(e)) => tracing::error!("robot: joining the stopped runtime: {e}"),
        Err(_) => tracing::error!(
            "robot: the stopped runtime's threads did not end within {}s",
            DEFAULT_SHUTDOWN_DEADLINE.as_secs()
        ),
    }
    keep_newest(work, settings, KEPT_WITHIN).await;
    Err(stopped.into())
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

    /// The release manifest asks the agent to start the robot again on the code a
    /// system reset ends with; without it the agent would not pass the code on and
    /// every system reset would be refused for want of an agent (ADR-048 Am.9).
    #[test]
    fn the_manifest_asks_for_a_start_after_a_system_reset() {
        let manifest: serde_json::Value =
            serde_json::from_str(include_str!("../probe-manifest.json")).unwrap();
        let codes: Vec<i64> = manifest["respawn_exit_codes"]
            .as_array()
            .expect("the manifest lists respawn_exit_codes")
            .iter()
            .filter_map(serde_json::Value::as_i64)
            .collect();
        assert!(codes.contains(&i64::from(SYSTEM_RESET_EXIT)), "{codes:?}");
    }

    /// A robot whose runtime stopped by itself ends only once the work it reported last,
    /// which a worker may still have to hand over, and its fleet's settings are on disk.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_robot_whose_runtime_stopped_keeps_its_last_work_and_settings() {
        use probe_fleet_interface_conduit::pb;
        use probe_robot_server::kept_frontier::FrontierFile;
        use probe_robot_server::kept_settings::{KeptSettings, SettingsFile};
        let dir = std::env::temp_dir().join(format!("probe-stopped-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let config =
            ModelConfig::from_toml_str(include_str!("../models/virtual_default.toml")).unwrap();
        let (process, _) = assembly::spawn_robot(&config, uuid::Uuid::new_v4(), false).unwrap();
        let work = FrontierKeeper::start(
            FrontierFile::in_dir(&dir),
            pb::RobotState::default(),
            |_| {},
        );
        let settings = SettingsKeeper::start(SettingsFile::in_dir(&dir), None, |_| {});
        let done = pb::RobotState {
            executing_mission: "mission".to_owned(),
            completed_tasks: vec!["last".to_owned()],
            ..pb::RobotState::default()
        };
        let set = KeptSettings {
            model: config.robot.name.clone(),
            hash: "last".to_owned(),
            ..KeptSettings::default()
        };
        let worker = work.unsettled();
        let ends = end_stopped_runtime(process, Some(&work), Some(&settings));
        let (ended, ()) = tokio::join!(ends, async {
            tokio::time::sleep(Duration::from_millis(500)).await;
            work.keep(done.clone());
            settings.keep(Some(set.clone()));
            drop(worker);
        });
        assert!(ended.is_err());
        assert_eq!(
            FrontierFile::in_dir(&dir)
                .load()
                .unwrap()
                .map(|kept| kept.completed_tasks),
            Some(done.completed_tasks)
        );
        assert_eq!(SettingsFile::in_dir(&dir).load(&set.model), Ok(Some(set)));
        std::fs::remove_dir_all(&dir).unwrap();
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
