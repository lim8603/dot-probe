//! A stop signal from the OS ends `robot-sim-serve` through its shutdown sequence,
//! whether it runs until stopped or for a set time: every robot shuts down and its
//! counters make their last commit before the process exits cleanly. A signal the
//! process does not handle would end it with that signal instead.
#![cfg(unix)]
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]` functions but
// not the fixture helpers they call, and a panic in setup is this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use uuid::Uuid;

/// The simulator's process and its files; killed and removed if a failed assertion
/// leaves them.
struct Simulator {
    child: Child,
    dir: PathBuf,
}

impl Drop for Simulator {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Runs one robot that keeps its counters, sends `signal` once it runs, and returns
/// how the process ended.
fn stopped_by(signal: &str, run_for: Option<&str>) -> ExitStatus {
    let dir =
        std::env::temp_dir().join(format!("robot-sim-stop-{}-{}", std::process::id(), signal));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let id = Uuid::new_v4();
    std::fs::write(
        dir.join("roster.toml"),
        format!("data_dir = \"data\"\n[[robots]]\nid = \"{id}\"\n"),
    )
    .unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_robot-sim-serve"));
    command.arg("--roster").arg(dir.join("roster.toml"));
    // No entrance for causes: this test has none to put.
    command.env("ROBOT_SIM_HTTP_ADDR", "off");
    if let Some(seconds) = run_for {
        command.args(["--seconds", seconds]);
    }
    let child = command
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("start robot-sim-serve");
    let mut simulator = Simulator {
        child,
        dir: dir.clone(),
    };

    // The store opens as the robot is assembled, after the process listens for a stop.
    let store = dir.join("data").join(id.to_string()).join("robot.sqlite");
    let deadline = Instant::now() + Duration::from_mins(1);
    while !store.exists() {
        assert!(
            Instant::now() < deadline,
            "the robot never opened its store"
        );
        assert!(
            simulator.child.try_wait().unwrap().is_none(),
            "the simulator ended before its robot ran"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    let sent = Command::new("kill")
        .arg(format!("-{signal}"))
        .arg(simulator.child.id().to_string())
        .status()
        .expect("run kill");
    assert!(sent.success(), "kill -{signal}");

    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if let Some(status) = simulator.child.try_wait().unwrap() {
            return status;
        }
        assert!(Instant::now() < deadline, "the simulator did not stop");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn sigterm_ends_a_run_until_stopped_through_its_shutdown() {
    let status = stopped_by("TERM", None);
    assert!(status.success(), "{status}");
}

#[test]
fn sigint_ends_a_timed_run_through_its_shutdown() {
    let status = stopped_by("INT", Some("3600"));
    assert!(status.success(), "{status}");
}
