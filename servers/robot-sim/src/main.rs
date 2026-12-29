//! Drive simulation server — runs many virtual robots in one process, each
//! assembled by the robot server's own assembly, so a simulated robot runs the
//! real control, safety, device and transfer runtimes and only its devices are
//! virtual. See ADR-070 and ADR-017.
//!
//! What a process has once is set here once: the log writer and the real-time
//! plan, which is off, since a simulator shares an ordinary PC.
//!
//! ```text
//! robot-sim-serve --roster <roster.toml> [--seconds <S>]
//! robot-sim-serve [model.toml] --robots <N> [--seconds <S>]
//! ```
//!
//! With a roster, each robot listed runs as the roster says, linked to the fleet
//! it names (see [`roster`]). With a count, that many robots of one model run with
//! no fleet link and keep nothing, which is what measuring a robot's cost needs.
//! The process runs until an OS stop signal, or for `--seconds` when given, then
//! shuts every robot down. `PROBE_TICK_REPORT=<path>` writes the tick timing of
//! every robot's real-time threads to `path`, each thread named
//! `r<index>/<thread>`.
//!
//! A robot here refuses a system reset: the reset restarts the process, which
//! would take every other robot in it down too.
//!
//! The entrance for causes inside the robots' bodies and on the doors they share
//! ([`http`]) listens on
//! `ROBOT_SIM_HTTP_ADDR` (`127.0.0.1:21111` when unset) and verifies the fleet's
//! token with `JWT_SECRET`, the Solution Server's value; without it the simulator
//! does not start. It is served over TLS from `PROBE_TLS_CERT` and `PROBE_TLS_KEY`,
//! in plaintext only in a build with `insecure-plaintext`. `ROBOT_SIM_HTTP_ADDR=off`
//! runs without an entrance at all, as measuring a robot's cost does. See ADR-101.

mod hand;
mod http;
mod relay;
mod roster;
mod signal;
mod world;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use probe_device_link_virtual::LinkCause;
use probe_robot_server::assembly::{self, AssembledRobot, RobotSpec};
use probe_robot_server::boot::Boot;
use probe_robot_server::causes::{CauseBoard, FleetLink};
use probe_robot_server::dock_marker::DockMarker;
use probe_robot_server::fleet_link::mqtt::Brokers;
use probe_robot_server::kept_frontier::FrontierFile;
use probe_robot_server::kept_settings::SettingsFile;
use probe_robot_server::{log_queue, rt_late, tick_report};
use probe_runtime::config::ModelConfig;
use probe_runtime::realtime::{RealtimeConfig, RealtimeMode};

use crate::roster::{DEFAULT_SIDE_MARGIN_M, Roster};
use crate::signal::SignalField;
use crate::world::{Collisions, World, WorldRobot};

/// The robot server's virtual model, used when no model is given.
const DEFAULT_CONFIG: &str = include_str!("../../robot/models/virtual_default.toml");

const USAGE: &str = "robot-sim-serve --roster <roster.toml> [--signal <signal.toml>] \
                     [--seconds <S>] | robot-sim-serve [model.toml] --robots <N> [--seconds <S>]";

/// What `robot-sim-serve` was asked to run.
struct Args {
    what: Run,
    /// The wireless field the linked robots read; none read a link without one.
    signal: Option<PathBuf>,
    /// How long to run; until an OS stop signal when `None`.
    run_for: Option<Duration>,
}

enum Run {
    Roster(PathBuf),
    Count {
        model_path: Option<PathBuf>,
        robots: usize,
    },
}

/// One robot as it is to be assembled.
struct Planned {
    config: ModelConfig,
    id: uuid::Uuid,
    brokers: Option<Brokers>,
    data_dir: Option<PathBuf>,
    /// Its body for the world to place; without one the world does not see it.
    body: Option<probe_robot::Body>,
    side_margin_m: f64,
}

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
    drop(flush);
    if let Err(e) = result {
        eprintln!("[robot-sim-serve] fatal: {e}");
        std::process::exit(1);
    }
}

/// Logs to stdout through the robot server's log queue, at warn unless `RUST_LOG`
/// says otherwise: a hundred robots logging their start at info would bury the
/// simulator's own lines.
fn init_tracing() -> std::io::Result<log_queue::Flush> {
    let (writer, flush) = log_queue::start()?;
    tracing_subscriber::fmt()
        .with_writer(writer)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| {
                tracing_subscriber::EnvFilter::new("warn,robot_sim_serve=info")
            }),
        )
        .with_ansi(false)
        .init();
    Ok(flush)
}

fn parse_args() -> Result<Args, String> {
    let mut args = std::env::args().skip(1);
    let mut roster = None;
    let mut model_path = None;
    let mut robots = None;
    let mut run_for = None;
    let mut signal = None;
    let value = |args: &mut dyn Iterator<Item = String>, flag: &str| {
        args.next().ok_or(format!("{flag} needs a value ({USAGE})"))
    };
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--roster" => roster = Some(PathBuf::from(value(&mut args, "--roster")?)),
            "--signal" => signal = Some(PathBuf::from(value(&mut args, "--signal")?)),
            "--robots" => {
                let n = value(&mut args, "--robots")?;
                robots = Some(
                    n.parse::<usize>()
                        .map_err(|e| format!("--robots `{n}`: {e} ({USAGE})"))?,
                );
            }
            "--seconds" => {
                let s = value(&mut args, "--seconds")?;
                run_for = Some(Duration::from_secs(
                    s.parse::<u64>()
                        .map_err(|e| format!("--seconds `{s}`: {e} ({USAGE})"))?,
                ));
            }
            _ if arg.starts_with("--") => {
                return Err(format!("unknown option `{arg}` ({USAGE})"));
            }
            _ if model_path.is_none() => model_path = Some(PathBuf::from(arg)),
            _ => return Err(format!("unexpected argument `{arg}` ({USAGE})")),
        }
    }
    let what = match (roster, robots) {
        (Some(_), Some(_)) => return Err(format!("--roster or --robots, not both ({USAGE})")),
        (Some(_), None) if model_path.is_some() => {
            return Err(format!("a roster names each robot's model ({USAGE})"));
        }
        (Some(path), None) => Run::Roster(path),
        (None, Some(robots)) => Run::Count { model_path, robots },
        (None, None) => return Err(format!("--roster or --robots is required ({USAGE})")),
    };
    Ok(Args {
        what,
        signal,
        run_for,
    })
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args = parse_args()?;
    let entrance = Entrance::from_env()?;
    let field = args.signal.as_deref().map(SignalField::load).transpose()?;
    let planned = match &args.what {
        Run::Roster(path) => plan_roster(&Roster::load(path)?)?,
        Run::Count { model_path, robots } => {
            let config = load_model(model_path.as_deref())?;
            (0..*robots)
                .map(|_| Planned {
                    config: config.clone(),
                    id: uuid::Uuid::new_v4(),
                    brokers: None,
                    data_dir: None,
                    body: None,
                    side_margin_m: DEFAULT_SIDE_MARGIN_M,
                })
                .collect()
        }
    };
    // The real-time plan is the process's, installed once for every robot in it.
    // Fixed priorities for hundreds of threads would starve the PC they share.
    probe_runtime::realtime::prepare(&RealtimeConfig {
        mode: RealtimeMode::Off,
        ..RealtimeConfig::default()
    })?;

    // Listening from before the first robot: a stop asked for while they start is
    // carried out once they run, instead of ending the process unclean.
    let mut stop = StopSignals::listen()?;
    let started = Instant::now();
    let linked = planned.iter().filter(|p| p.brokers.is_some()).count();
    let Started {
        robots,
        boards,
        placed,
    } = Box::pin(start_robots(planned, field)).await?;
    let collisions = Collisions::default();
    let world = tokio::spawn(
        World::new(placed, collisions.clone()).run(Duration::from_millis(WORLD_CYCLE_MS)),
    );
    entrance.serve(boards, collisions).await?;
    tracing::info!(
        "{} robots running ({linked} linked to a fleet), started in {} ms",
        robots.len(),
        started.elapsed().as_millis()
    );
    // Each robot judges its own real-time threads, as one on its own does.
    for (i, robot) in robots.iter().enumerate() {
        let sender = robot.process.async_handle.sender();
        let threads = robot
            .process
            .tick_stats()
            .into_iter()
            .map(|(name, stats)| (format!("r{i}/{name}"), stats))
            .collect();
        tokio::spawn(rt_late::watch(
            threads,
            robot.alarm_params.clone(),
            move |late| {
                sender.set_rt_late(late);
            },
        ));
    }

    let tick_report = tick_report::path_from_env().map(|path| {
        let threads = report_threads(&robots);
        let task = tick_report::spawn(path.clone(), threads.clone());
        (path, threads, task)
    });

    // A stop signal ends a timed run too: either way every robot shuts down and
    // makes its counters' last commit below. A second signal ends the process at
    // once, and the same listener keeps hearing them through the shutdown, however
    // it began.
    let run_out = async {
        match args.run_for {
            Some(run_for) => tokio::time::sleep(run_for).await,
            None => std::future::pending().await,
        }
    };
    let signalled = tokio::select! {
        () = run_out => false,
        () = stop.recv() => true,
    };
    if signalled {
        tracing::info!("stop signal — running the shutdown sequence");
    }
    tokio::spawn(async move {
        if !signalled {
            stop.recv().await;
            tracing::info!("stop signal — already shutting down; a second one ends at once");
        }
        stop.recv().await;
        tracing::warn!("second stop signal — ending without the shutdown sequence");
        std::process::exit(130);
    });

    tracing::info!("shutting down {} robots", robots.len());
    let stopping = Instant::now();
    world.abort();
    let stopped = shut_down(robots).await;
    if let Some((path, threads, task)) = tick_report {
        task.abort();
        write_report(&path, &threads);
    }
    tracing::info!("stopped in {} ms", stopping.elapsed().as_millis());
    stopped
}

/// The robots a roster lists, each model read once and set where the robot starts.
///
/// # Errors
/// A model that cannot be read or is not a simulated robot's, or TLS material that
/// does not make an identity.
fn plan_roster(roster: &Roster) -> Result<Vec<Planned>, Box<dyn std::error::Error>> {
    let mut models: HashMap<Option<PathBuf>, ModelConfig> = HashMap::new();
    let mut planned = Vec::with_capacity(roster.robots.len());
    for robot in &roster.robots {
        if !models.contains_key(&robot.model) {
            models.insert(robot.model.clone(), load_model(robot.model.as_deref())?);
        }
        let mut config = models[&robot.model].clone();
        if let (Some(start), Some(simulation)) = (robot.start, config.simulation.as_mut()) {
            simulation.start = Some(start);
        }
        if let Some(soc) = robot.start_soc {
            start_charged(&mut config, soc).map_err(|e| format!("robot {}: {e}", robot.id))?;
        }
        let brokers = roster
            .fleet
            .as_ref()
            .map(|fleet| fleet.brokers_for(robot))
            .transpose()?;
        planned.push(Planned {
            config,
            id: robot.id,
            brokers,
            data_dir: robot.data_dir.clone(),
            body: robot.body,
            side_margin_m: robot.side_margin_m,
        });
    }
    Ok(planned)
}

/// Starts every virtual battery of `config` at `soc`, in place of the model's own
/// `initial_soc`.
///
/// # Errors
/// The model has no virtual battery: the roster's charge would otherwise be
/// dropped without a word and the run would start from the model's.
fn start_charged(config: &mut ModelConfig, soc: f64) -> Result<(), String> {
    let mut batteries = config
        .devices
        .iter_mut()
        .filter(|device| device.kind == "virtual_battery")
        .peekable();
    if batteries.peek().is_none() {
        return Err(format!(
            "start_soc needs a virtual battery and model '{}' has none",
            config.robot.name
        ));
    }
    for battery in batteries {
        battery
            .params
            .insert("initial_soc".to_owned(), toml::Value::Float(soc));
    }
    Ok(())
}

/// The model at `path`, or the virtual default, as [`simulated_model`] takes it.
///
/// # Errors
/// A model that cannot be read, or one [`simulated_model`] refuses.
fn load_model(path: Option<&Path>) -> Result<ModelConfig, Box<dyn std::error::Error>> {
    let (toml, name) = match path {
        Some(path) => (
            std::fs::read_to_string(path).map_err(|e| format!("model {}: {e}", path.display()))?,
            path.display().to_string(),
        ),
        None => (DEFAULT_CONFIG.to_string(), "(default)".to_owned()),
    };
    Ok(simulated_model(&toml, &name)?)
}

/// `toml` as a simulated robot's model, real-time off as the process is. Both ways
/// of naming the robots come through here, so neither runs a model the other refuses.
///
/// # Errors
/// A model that does not parse, or one without `[simulation]`: that is not a
/// simulated robot's.
fn simulated_model(toml: &str, name: &str) -> Result<ModelConfig, String> {
    let mut config = ModelConfig::from_toml_str(toml).map_err(|e| format!("model {name}: {e}"))?;
    if config.simulation.is_none() {
        return Err(format!(
            "model {name} ('{}') has no [simulation]; a simulator runs only simulated robots",
            config.robot.name
        ));
    }
    config.realtime.mode = RealtimeMode::Off;
    Ok(config)
}

/// Shuts every robot down at once, each making its counters' last commit once
/// nothing counts any more. One after another, each robot's own shutdown would add
/// up to a minute for a few hundred.
///
/// # Errors
/// The first robot whose process did not shut down cleanly; the others still do.
async fn shut_down(robots: Vec<AssembledRobot>) -> Result<(), Box<dyn std::error::Error>> {
    let mut stopping = tokio::task::JoinSet::new();
    for mut robot in robots {
        stopping.spawn(async move {
            let counter_writer = robot.counter_writer.take();
            let stopped = robot.process.shutdown().await.map_err(|e| e.to_string());
            if let Some(writer) = counter_writer {
                writer.join().await;
            }
            stopped
        });
    }
    let mut first_error = None;
    while let Some(done) = stopping.join_next().await {
        let outcome = done.map_err(|e| e.to_string()).and_then(|stopped| stopped);
        if let Err(e) = outcome {
            tracing::error!("a robot did not shut down cleanly: {e}");
            first_error.get_or_insert(e);
        }
    }
    first_error.map_or(Ok(()), |e| Err(e.into()))
}

/// How often the world judges the robots' fields and bodies, ms: as often as a
/// robot's control loop moves it.
const WORLD_CYCLE_MS: u64 = 20;

/// What [`start_robots`] started.
struct Started {
    robots: Vec<AssembledRobot>,
    /// The boards the entrance puts causes on.
    boards: Vec<http::SimRobot>,
    /// The robots the world places, those the roster gives a body.
    placed: Vec<WorldRobot>,
}

/// Assembles and starts every robot `planned`, each linked through a relay where it
/// can be; with a wireless `field`, each relayed robot reads its link off it and its
/// relay fades with it.
///
/// # Errors
/// A robot that does not assemble or start, or a relay that cannot be bound.
async fn start_robots(
    planned: Vec<Planned>,
    field: Option<SignalField>,
) -> Result<Started, Box<dyn std::error::Error>> {
    let mut started = Started {
        robots: Vec::with_capacity(planned.len()),
        boards: Vec::with_capacity(planned.len()),
        placed: Vec::with_capacity(planned.len()),
    };
    let mut radios = Vec::new();
    for plan in planned {
        if let Some(dir) = &plan.data_dir {
            forget_last_run(dir).await?;
        }
        let (brokers, links) = match plan.brokers {
            Some(brokers) => {
                let (brokers, links) = relayed(brokers).await?;
                (Some(brokers), links)
            }
            None => (None, None),
        };
        let spec = RobotSpec {
            robot_id: plan.id,
            brokers,
            data_dir: plan.data_dir,
            boot: Boot::start(),
            restarted_on_reset: false,
        };
        let mut robot = Box::pin(assembly::assemble(&plan.config, spec)).await?;
        if let Some(handle) = robot.cap_fault() {
            robot.causes.set_cap_fault(handle);
        }
        if let Some((link, radio)) = links {
            robot.causes.set_fleet_link(link);
            if field.is_some() {
                let (tx, rx) = tokio::sync::watch::channel(None);
                robot.reads_link(rx);
                radios.push(signal::FieldRobot {
                    motion: robot.process.async_handle.motion_rx.clone(),
                    link: tx,
                    radio,
                    seed: plan.id.as_u64_pair().0,
                });
            }
        }
        if let Some(body) = plan.body {
            started.placed.push(WorldRobot {
                id: plan.id,
                body,
                side_margin_m: plan.side_margin_m,
                fields: plan.config.field_sets()?,
                scanner: robot.causes.scanner_world(),
                motion: robot.process.async_handle.motion_rx.clone(),
            });
        }
        started.boards.push(http::SimRobot {
            id: plan.id,
            model: plan.config.robot.name.clone(),
            board: Arc::new(CauseBoard::new(std::mem::take(&mut robot.causes))),
            hand: robot.by_hand.clone().map(|wheels| hand::Hand {
                wheels,
                motion: robot.process.async_handle.motion_rx.clone(),
                duty: robot.process.async_handle.duty_rx.clone(),
            }),
            lift: (robot.process.attachment_handles().first()).map(|device| hand::LiftByHand {
                device: device.ends(),
                duty: robot.process.async_handle.duty_rx.clone(),
            }),
        });
        Box::pin(robot.start()).await?;
        started.robots.push(robot);
    }
    if let Some(field) = field {
        tokio::spawn(signal::run(field, radios));
    }
    Ok(started)
}

/// `brokers` as the robot dials them through a relay the simulator can cut or fade,
/// with the two links the relay reads: the one causes cut, and the one the wireless
/// field fades. Each broker on a loopback host gets its own relay on that host.
/// Brokers elsewhere are dialled directly and the robot takes no `fleet_link_lost`.
///
/// # Errors
/// A relay cannot be bound.
async fn relayed(
    mut brokers: Brokers,
) -> Result<(Brokers, Option<(FleetLink, LinkCause)>), String> {
    if !brokers
        .addrs
        .iter()
        .all(|(host, _)| relay::is_loopback(host))
    {
        return Ok((brokers, None));
    }
    let link = FleetLink::default();
    let radio = LinkCause::default();
    for (host, port) in &mut brokers.addrs {
        let upstream = (host.clone(), *port);
        *port = relay::start(host, upstream, link.clone(), radio.clone())
            .await
            .map_err(|e| format!("relay to {host}:{port}: {e}"))?;
    }
    Ok((brokers, Some((link, radio))))
}

/// Where the entrance for causes listens, if anywhere, read before any robot starts
/// so a missing secret fails the start at once.
enum Entrance {
    Off,
    On {
        addr: String,
        verifier: Arc<http::TokenVerifier>,
    },
}

impl Entrance {
    /// # Errors
    /// `JWT_SECRET` unset while the entrance is on: a simulator that cannot verify
    /// the token does not start, rather than serve an open surface.
    fn from_env() -> Result<Self, String> {
        let addr =
            std::env::var("ROBOT_SIM_HTTP_ADDR").unwrap_or_else(|_| DEFAULT_HTTP_ADDR.to_owned());
        if addr == "off" {
            return Ok(Self::Off);
        }
        let secret = std::env::var("JWT_SECRET").map_err(|_| {
            "JWT_SECRET must be set to the Solution Server's value for the entrance on \
             ROBOT_SIM_HTTP_ADDR, or ROBOT_SIM_HTTP_ADDR=off to run without one"
                .to_owned()
        })?;
        Ok(Self::On {
            addr,
            verifier: Arc::new(http::TokenVerifier::from_secret(secret.as_bytes())),
        })
    }

    /// Starts serving `robots`.
    ///
    /// # Errors
    /// The address cannot be bound, or the TLS material is incomplete or refused.
    async fn serve(
        self,
        robots: Vec<http::SimRobot>,
        collisions: Collisions,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let Self::On { addr, verifier } = self else {
            tracing::info!("no entrance for causes (ROBOT_SIM_HTTP_ADDR=off)");
            return Ok(());
        };
        let listener = tokio::net::TcpListener::bind(&addr)
            .await
            .map_err(|e| format!("ROBOT_SIM_HTTP_ADDR `{addr}`: {e}"))?;
        let doors = probe_robot_server::sim_doors::DoorWorld::process();
        let ports = probe_robot_server::sim_equipment::PortScenarios::process();
        let router = http::router(Arc::new(robots), doors, ports, collisions, verifier);
        let transport = probe_tls::server_transport().map_err(|e| format!("{e:#}"))?;
        tracing::info!(
            "entrance for causes on {}://{addr}/robots",
            transport.http_scheme()
        );
        tokio::spawn(async move {
            let outcome = match transport {
                probe_tls::ServerTransport::Tls(material) => {
                    // The console's identity is its bearer token, not a certificate.
                    let material = probe_tls::ServerTlsMaterial {
                        client_ca_pem: None,
                        ..*material
                    };
                    match probe_tls::rustls_server_config(&material)
                        .and_then(|c| Ok(probe_tls::TlsListener::from_listener(listener, c)?))
                    {
                        Ok(tls) => axum::serve(tls, router).await,
                        Err(e) => {
                            tracing::error!("entrance TLS setup failed: {e:#}");
                            return;
                        }
                    }
                }
                probe_tls::ServerTransport::Plaintext => axum::serve(listener, router).await,
            };
            if let Err(e) = outcome {
                tracing::error!("entrance for causes stopped: {e}");
            }
        });
        Ok(())
    }
}

/// Where the entrance listens by default: beside the simulator's management peer
/// (ADR-057).
const DEFAULT_HTTP_ADDR: &str = "127.0.0.1:21111";

/// Removes what a robot's last run left in `dir` of where it stood and what it did.
/// The simulator puts every robot where its roster says at every start, a new world
/// with a new fleet: a dock marker from before would tell the robot it stands
/// docked somewhere it does not, the work it kept would report tasks this run's fleet
/// never gave, and the settings it kept are not this fleet's. The lifetime counters in
/// the same directory go on.
async fn forget_last_run(dir: &Path) -> Result<(), String> {
    let marker = DockMarker::in_dir(dir);
    if marker.stands() {
        marker
            .clear()
            .await
            .map_err(|e| format!("dock marker in {}: {e}", dir.display()))?;
    }
    FrontierFile::in_dir(dir)
        .forget()
        .await
        .map_err(|e| format!("kept work in {}: {e}", dir.display()))?;
    SettingsFile::in_dir(dir)
        .forget()
        .await
        .map_err(|e| format!("kept settings in {}: {e}", dir.display()))
}

/// Every robot's real-time threads, named `r<index>/<thread>`.
fn report_threads(robots: &[AssembledRobot]) -> tick_report::Threads {
    robots
        .iter()
        .enumerate()
        .flat_map(|(i, robot)| {
            robot
                .process
                .tick_stats()
                .into_iter()
                .map(move |(name, stats)| (format!("r{i}/{name}"), stats))
        })
        .collect()
}

fn write_report(path: &Path, threads: &tick_report::Threads) {
    if let Err(e) = tick_report::write(path, threads) {
        tracing::warn!("tick report: cannot write {}: {e}", path.display());
    }
}

/// The OS asking the process to stop: Ctrl-C or SIGTERM on Unix, Ctrl-C,
/// Ctrl-Break or console close on Windows. One listener for the whole run, so a
/// signal is heard whenever it comes, including while an earlier wait was dropped.
struct StopSignals {
    #[cfg(unix)]
    interrupt: tokio::signal::unix::Signal,
    #[cfg(unix)]
    terminate: tokio::signal::unix::Signal,
    #[cfg(windows)]
    c: tokio::signal::windows::CtrlC,
    #[cfg(windows)]
    brk: tokio::signal::windows::CtrlBreak,
    #[cfg(windows)]
    close: tokio::signal::windows::CtrlClose,
}

impl StopSignals {
    /// Installs the handlers now, not on the first wait, so a signal in between is
    /// not lost.
    ///
    /// # Errors
    /// A handler cannot be installed.
    #[cfg(unix)]
    fn listen() -> std::io::Result<Self> {
        use tokio::signal::unix::{SignalKind, signal};
        Ok(Self {
            interrupt: signal(SignalKind::interrupt())?,
            terminate: signal(SignalKind::terminate())?,
        })
    }

    /// Installs the handlers now, not on the first wait, so a signal in between is
    /// not lost.
    ///
    /// # Errors
    /// A handler cannot be installed.
    #[cfg(windows)]
    fn listen() -> std::io::Result<Self> {
        use tokio::signal::windows::{ctrl_break, ctrl_c, ctrl_close};
        Ok(Self {
            c: ctrl_c()?,
            brk: ctrl_break()?,
            close: ctrl_close()?,
        })
    }

    /// The next stop signal. Dropping the wait loses no signal.
    #[cfg(unix)]
    async fn recv(&mut self) {
        tokio::select! {
            _ = self.interrupt.recv() => {}
            _ = self.terminate.recv() => {}
        }
    }

    /// The next stop signal. Dropping the wait loses no signal.
    #[cfg(windows)]
    async fn recv(&mut self) {
        tokio::select! {
            _ = self.c.recv() => {}
            _ = self.brk.recv() => {}
            _ = self.close.recv() => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_virtual_default_is_a_simulated_robot() {
        let config = simulated_model(DEFAULT_CONFIG, "(default)").expect("the default runs");
        assert_eq!(config.realtime.mode, RealtimeMode::Off);
    }

    #[test]
    fn a_model_without_simulation_is_refused() {
        let unsimulated = DEFAULT_CONFIG.replace("[simulation]\nlevel = \"localization\"\n", "");
        assert_ne!(unsimulated, DEFAULT_CONFIG, "the fixture removed the table");
        let err = simulated_model(&unsimulated, "plain.toml").expect_err("refused");
        assert!(err.contains("has no [simulation]"), "{err}");
    }

    #[test]
    fn a_roster_charge_replaces_the_models_and_needs_a_battery() {
        let soc = |config: &ModelConfig| {
            config
                .devices
                .iter()
                .find(|d| d.kind == "virtual_battery")
                .and_then(|d| d.params["initial_soc"].as_float())
        };
        let mut config = simulated_model(DEFAULT_CONFIG, "(default)").expect("the default runs");
        assert_eq!(soc(&config), Some(0.85), "the model's own");
        start_charged(&mut config, 0.4).expect("the default has a battery");
        assert_eq!(soc(&config), Some(0.4));

        config.devices.retain(|d| d.kind != "virtual_battery");
        let err = start_charged(&mut config, 0.4).expect_err("no battery to start");
        assert!(err.contains("needs a virtual battery"), "{err}");
    }
}
