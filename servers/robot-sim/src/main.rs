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

mod roster;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use probe_robot_server::assembly::{self, AssembledRobot, RobotSpec};
use probe_robot_server::boot::Boot;
use probe_robot_server::dock_marker::DockMarker;
use probe_robot_server::fleet_link::mqtt::Brokers;
use probe_robot_server::{log_queue, tick_report};
use probe_runtime::config::ModelConfig;
use probe_runtime::realtime::{RealtimeConfig, RealtimeMode};

use crate::roster::Roster;

/// The robot server's virtual model, used when no model is given.
const DEFAULT_CONFIG: &str = include_str!("../../robot/models/virtual_default.toml");

const USAGE: &str = "robot-sim-serve --roster <roster.toml> [--seconds <S>] \
                     | robot-sim-serve [model.toml] --robots <N> [--seconds <S>]";

/// What `robot-sim-serve` was asked to run.
struct Args {
    what: Run,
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
    let value = |args: &mut dyn Iterator<Item = String>, flag: &str| {
        args.next().ok_or(format!("{flag} needs a value ({USAGE})"))
    };
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--roster" => roster = Some(PathBuf::from(value(&mut args, "--roster")?)),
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
    Ok(Args { what, run_for })
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args = parse_args()?;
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

    let started = Instant::now();
    let linked = planned.iter().filter(|p| p.brokers.is_some()).count();
    let mut robots = Vec::with_capacity(planned.len());
    for plan in planned {
        if let Some(dir) = &plan.data_dir {
            forget_dock(dir).await?;
        }
        let spec = RobotSpec {
            robot_id: plan.id,
            brokers: plan.brokers,
            data_dir: plan.data_dir,
            boot: Boot::start(),
            restarted_on_reset: false,
        };
        let mut robot = Box::pin(assembly::assemble(&plan.config, spec)).await?;
        Box::pin(robot.start()).await?;
        robots.push(robot);
    }
    tracing::info!(
        "{} robots running ({linked} linked to a fleet), started in {} ms",
        robots.len(),
        started.elapsed().as_millis()
    );

    let tick_report = tick_report::path_from_env().map(|path| {
        let threads = report_threads(&robots);
        let task = tick_report::spawn(path.clone(), threads.clone());
        (path, threads, task)
    });

    match args.run_for {
        Some(run_for) => tokio::time::sleep(run_for).await,
        None => {
            tokio::signal::ctrl_c().await?;
        }
    }

    tracing::info!("shutting down {} robots", robots.len());
    let stopping = Instant::now();
    for mut robot in robots {
        let counter_writer = robot.counter_writer.take();
        robot.process.shutdown().await?;
        // The counters' last commit, once nothing counts any more.
        if let Some(writer) = counter_writer {
            writer.join().await;
        }
    }
    if let Some((path, threads, task)) = tick_report {
        task.abort();
        write_report(&path, &threads);
    }
    tracing::info!("stopped in {} ms", stopping.elapsed().as_millis());
    Ok(())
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
        let Some(simulation) = config.simulation.as_mut() else {
            return Err(format!(
                "robot {}: model '{}' has no [simulation]; a simulator runs only simulated robots",
                robot.id, config.robot.name
            )
            .into());
        };
        if let Some(start) = robot.start {
            simulation.start = Some(start);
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
        });
    }
    Ok(planned)
}

/// The model at `path`, or the virtual default; real-time off, as the process is.
fn load_model(path: Option<&Path>) -> Result<ModelConfig, Box<dyn std::error::Error>> {
    let toml = match path {
        Some(path) => {
            std::fs::read_to_string(path).map_err(|e| format!("model {}: {e}", path.display()))?
        }
        None => DEFAULT_CONFIG.to_string(),
    };
    let mut config = ModelConfig::from_toml_str(&toml).map_err(|e| {
        format!(
            "model {}: {e}",
            path.map_or("(default)".into(), |p| p.display().to_string())
        )
    })?;
    config.realtime.mode = RealtimeMode::Off;
    Ok(config)
}

/// Removes the dock marker a robot's last run left in `dir`. The simulator puts
/// every robot where its roster says at every start, so a marker from before would
/// tell the robot it stands docked somewhere it does not. The lifetime counters in
/// the same directory go on.
async fn forget_dock(dir: &Path) -> Result<(), String> {
    let marker = DockMarker::in_dir(dir);
    if marker.is_set() {
        marker
            .clear()
            .await
            .map_err(|e| format!("dock marker in {}: {e}", dir.display()))?;
    }
    Ok(())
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
