//! Drive simulation server — runs many virtual robots in one process, each
//! assembled by the robot server's own assembly, so a simulated robot runs the
//! real control, safety, device and transfer runtimes and only its devices are
//! virtual. See ADR-070 and ADR-017.
//!
//! What a process has once is set here once: the log writer and the real-time
//! plan, which is off, since a simulator shares an ordinary PC.
//!
//! ```text
//! robot-sim-serve [model.toml] --robots <N> [--seconds <S>]
//! ```
//!
//! Every robot is built from the one model and runs with no fleet link. The
//! process runs until an OS stop signal, or for `--seconds` when given, then shuts
//! every robot down. `PROBE_TICK_REPORT=<path>` writes the tick timing of every
//! robot's real-time threads to `path`, each thread named `r<index>/<thread>`.

use std::path::Path;
use std::time::{Duration, Instant};

use probe_robot_server::assembly::{self, AssembledRobot, RobotSpec};
use probe_robot_server::boot::Boot;
use probe_robot_server::{log_queue, tick_report};
use probe_runtime::config::ModelConfig;
use probe_runtime::realtime::RealtimeMode;

/// The robot server's virtual model, used when no model is given.
const DEFAULT_CONFIG: &str = include_str!("../../robot/models/virtual_default.toml");

const USAGE: &str = "robot-sim-serve [model.toml] --robots <N> [--seconds <S>]";

/// What `robot-sim-serve` was asked to run.
struct Args {
    model_path: Option<String>,
    robots: usize,
    /// How long to run; until an OS stop signal when `None`.
    run_for: Option<Duration>,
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
    let mut model_path = None;
    let mut robots = None;
    let mut run_for = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--robots" => {
                let n = args
                    .next()
                    .ok_or(format!("--robots needs a count ({USAGE})"))?;
                robots = Some(
                    n.parse::<usize>()
                        .map_err(|e| format!("--robots `{n}`: {e} ({USAGE})"))?,
                );
            }
            "--seconds" => {
                let s = args
                    .next()
                    .ok_or(format!("--seconds needs a count ({USAGE})"))?;
                run_for = Some(Duration::from_secs(
                    s.parse::<u64>()
                        .map_err(|e| format!("--seconds `{s}`: {e} ({USAGE})"))?,
                ));
            }
            _ if model_path.is_none() => model_path = Some(arg),
            _ => return Err(format!("unexpected argument `{arg}` ({USAGE})")),
        }
    }
    let robots = robots.ok_or(format!("--robots is required ({USAGE})"))?;
    Ok(Args {
        model_path,
        robots,
        run_for,
    })
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args = parse_args()?;
    let toml = match &args.model_path {
        Some(path) => std::fs::read_to_string(path).map_err(|e| format!("model `{path}`: {e}"))?,
        None => DEFAULT_CONFIG.to_string(),
    };
    let mut config = ModelConfig::from_toml_str(&toml)?;
    // The real-time plan is the process's, installed once for every robot in it.
    // Fixed priorities for hundreds of threads would starve the PC they share.
    config.realtime.mode = RealtimeMode::Off;
    probe_runtime::realtime::prepare(&config.realtime)?;

    let started = Instant::now();
    let mut robots = Vec::with_capacity(args.robots);
    for _ in 0..args.robots {
        let spec = RobotSpec {
            robot_id: uuid::Uuid::new_v4(),
            brokers: None,
            data_dir: None,
            boot: Boot::start(),
            restarted_on_reset: false,
        };
        let mut robot = Box::pin(assembly::assemble(&config, spec)).await?;
        Box::pin(robot.start()).await?;
        robots.push(robot);
    }
    tracing::info!(
        "{} robots of model '{}' running, started in {} ms",
        robots.len(),
        config.robot.name,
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
    for robot in robots {
        robot.process.shutdown().await?;
    }
    if let Some((path, threads, task)) = tick_report {
        task.abort();
        write_report(&path, &threads);
    }
    tracing::info!("stopped in {} ms", stopping.elapsed().as_millis());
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
