//! Runs virtual VDA 5050 3.0.1 robots against a broker.
//!
//! ```text
//! vda-robot-serve <roster.toml> [--seconds <S>] [--record <file>]
//! ```
//!
//! Every robot the roster lists dials the broker by itself, over mutual TLS with
//! its own certificate where the roster names a CA and in plaintext otherwise, and
//! runs until Ctrl-C or for `--seconds`; it then says it goes offline. The process
//! ended any other way, the broker sends each robot's last will. `RUST_LOG` sets
//! what is logged, `info` without it. `--record` keeps what the robots say and hear, a
//! line of JSON each ([`Link::recorded`]), for `deploy/drills/vda_report.py` to read;
//! it goes on at the end of a file that is there already. The roster's keys are in
//! [`probe_vda_robot::roster`], and `example-roster.toml` beside this crate runs as it
//! is against a broker on this host.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use probe_vda_robot::link::Link;
use probe_vda_robot::robot::Robot;
use probe_vda_robot::roster::Roster;
use tokio::sync::watch;
use tokio::task::JoinSet;

const USAGE: &str = "vda-robot-serve <roster.toml> [--seconds <S>] [--record <file>]";

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), String> {
    let Arguments {
        roster: path,
        run_for,
        record,
    } = arguments(std::env::args().skip(1))?;
    let roster = Roster::load(&path)?;
    let broker = roster.fleet.address()?;
    let (stop, stopping) = watch::channel(false);
    let record = record.map(|path| recorder(&path)).transpose()?;
    let mut robots = JoinSet::new();
    for robot in roster.robots {
        let tls = roster.fleet.tls_for(&robot)?;
        let mut link = Link::new(Robot::new(robot), broker.clone(), tls);
        if let Some((lines, _)) = &record {
            link = link.recorded(lines.clone());
        }
        robots.spawn(link.run(stopping.clone()));
    }
    drop(stopping);
    let time_is_up = async {
        match run_for {
            Some(time) => tokio::time::sleep(time).await,
            None => std::future::pending().await,
        }
    };
    tokio::select! {
        heard = tokio::signal::ctrl_c() => heard.map_err(|e| format!("Ctrl-C: {e}"))?,
        () = time_is_up => {}
        ended = robots.join_next() => {
            return Err(format!("a robot ended by itself: {ended:?}"));
        }
    }
    // It fails only with every robot gone already.
    let _ = stop.send(true);
    while robots.join_next().await.is_some() {}
    if let Some((lines, writer)) = record {
        drop(lines);
        writer
            .join()
            .map_err(|_| "the record's writer panicked".to_owned())??;
    }
    Ok(())
}

type Writer = std::thread::JoinHandle<Result<(), String>>;

/// Writes the lines sent to it at the end of the file `path`, on a thread of its own
/// until every sender is gone.
fn recorder(path: &Path) -> Result<(std::sync::mpsc::Sender<String>, Writer), String> {
    let failed = |e: std::io::Error| format!("record: {e}");
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| format!("record {}: {e}", path.display()))?;
    let (lines, sent) = std::sync::mpsc::channel::<String>();
    let writer = std::thread::spawn(move || {
        let mut file = std::io::BufWriter::new(file);
        while let Ok(line) = sent.recv() {
            writeln!(file, "{line}").map_err(failed)?;
            // Caught up, it leaves nothing behind for a killed process to lose.
            for line in sent.try_iter() {
                writeln!(file, "{line}").map_err(failed)?;
            }
            file.flush().map_err(failed)?;
        }
        Ok(())
    });
    Ok((lines, writer))
}

struct Arguments {
    roster: PathBuf,
    run_for: Option<Duration>,
    record: Option<PathBuf>,
}

fn arguments(mut given: impl Iterator<Item = String>) -> Result<Arguments, String> {
    let mut path = None;
    let mut run_for = None;
    let mut record = None;
    while let Some(argument) = given.next() {
        if argument == "--seconds" {
            run_for = given
                .next()
                .and_then(|s| s.parse().ok())
                .and_then(|s| Duration::try_from_secs_f64(s).ok());
            if run_for.is_none() {
                return Err(format!("--seconds takes a number\n{USAGE}"));
            }
        } else if argument == "--record" {
            let file = given
                .next()
                .ok_or_else(|| format!("--record takes a file\n{USAGE}"))?;
            record = Some(PathBuf::from(file));
        } else if path.is_none() && !argument.starts_with('-') {
            path = Some(PathBuf::from(argument));
        } else {
            return Err(USAGE.to_owned());
        }
    }
    let roster = path.ok_or_else(|| USAGE.to_owned())?;
    Ok(Arguments {
        roster,
        run_for,
        record,
    })
}
