//! Runs virtual VDA 5050 3.0.1 robots against a broker.
//!
//! ```text
//! vda-robot-serve <roster.toml> [--seconds <S>]
//! ```
//!
//! Every robot the roster lists dials the broker by itself, over mutual TLS with
//! its own certificate where the roster names a CA and in plaintext otherwise, and
//! runs until Ctrl-C or for `--seconds`; it then says it goes offline. The process
//! ended any other way, the broker sends each robot's last will. `RUST_LOG` sets
//! what is logged, `info` without it. The roster's keys are in
//! [`probe_vda_robot::roster`], and `example-roster.toml` beside this crate runs as it
//! is against a broker on this host.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use probe_vda_robot::link::Link;
use probe_vda_robot::robot::Robot;
use probe_vda_robot::roster::Roster;
use tokio::sync::watch;
use tokio::task::JoinSet;

const USAGE: &str = "vda-robot-serve <roster.toml> [--seconds <S>]";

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
    let (path, run_for) = arguments(std::env::args().skip(1))?;
    let roster = Roster::load(&path)?;
    let broker = roster.fleet.address()?;
    let (stop, stopping) = watch::channel(false);
    let mut robots = JoinSet::new();
    for robot in roster.robots {
        let tls = roster.fleet.tls_for(&robot)?;
        robots.spawn(Link::new(Robot::new(robot), broker.clone(), tls).run(stopping.clone()));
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
    Ok(())
}

fn arguments(
    mut given: impl Iterator<Item = String>,
) -> Result<(PathBuf, Option<Duration>), String> {
    let mut path = None;
    let mut run_for = None;
    while let Some(argument) = given.next() {
        if argument == "--seconds" {
            run_for = given
                .next()
                .and_then(|s| s.parse().ok())
                .and_then(|s| Duration::try_from_secs_f64(s).ok());
            if run_for.is_none() {
                return Err(format!("--seconds takes a number\n{USAGE}"));
            }
        } else if path.is_none() && !argument.starts_with('-') {
            path = Some(PathBuf::from(argument));
        } else {
            return Err(USAGE.to_owned());
        }
    }
    path.map(|p| (p, run_for)).ok_or_else(|| USAGE.to_owned())
}
