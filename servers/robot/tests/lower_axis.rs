//! The real `robot-serve` binary answers the agent's lower axis and stops on its own
//! sequence when asked, leaving the report of its real-time threads' ticks it was
//! asked for and its lifetime counters committed in its data directory.
//!
//! The process is started as the agent would start it: the surface and the robot are
//! one process, so a stop that only ended the gRPC task would leave the child running
//! and fail here.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]` functions but
// not the fixture helpers they call, and a panic in setup is this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use probe_maintenance_sqlite::SqliteStore;
use probe_proto::managedsw as pb;
use probe_proto::managedsw::managed_software_service_client::ManagedSoftwareServiceClient;
use probe_recording::MaintenanceStore;
use tonic::transport::Channel;

/// Kills the child if a failed assertion leaves it running.
struct Robot(Child);

impl Drop for Robot {
    fn drop(&mut self) {
        let _ = self.0.kill();
    }
}

fn free_port() -> u16 {
    probe_fleet_interface_conduit::test_port::loopback_test_port()
}

async fn connect(port: u16, robot: &mut Robot) -> ManagedSoftwareServiceClient<Channel> {
    let started = Instant::now();
    loop {
        if let Ok(client) =
            ManagedSoftwareServiceClient::connect(format!("http://127.0.0.1:{port}")).await
        {
            return client;
        }
        assert!(
            robot.0.try_wait().expect("child").is_none(),
            "robot-serve exited before opening the lower axis"
        );
        assert!(started.elapsed() < Duration::from_secs(30), "no lower axis");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Each thread's tick count in the report at `path`, by thread name, once it can be read.
fn tick_counts(path: &std::path::Path) -> Option<Vec<(String, u64)>> {
    let report: serde_json::Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    report["threads"]
        .as_array()?
        .iter()
        .map(|t| Some((t["name"].as_str()?.to_owned(), t["ticks"].as_u64()?)))
        .collect()
}

#[tokio::test]
async fn robot_serve_answers_the_agent_and_stops_when_asked() {
    let port = free_port();
    let report =
        std::env::temp_dir().join(format!("robot-serve-ticks-{}.json", std::process::id()));
    let _ = std::fs::remove_file(&report);
    // Never one used before: Windows remembers until the host boots that a server started on it,
    // and process ids come round again.
    let data = std::env::temp_dir().join(format!("robot-serve-data-{}", uuid::Uuid::new_v4()));
    let mut robot = Robot(
        Command::new(env!("CARGO_BIN_EXE_robot-serve"))
            .env("ROBOT_PEER_ADDR", format!("127.0.0.1:{port}"))
            .env("PROBE_TICK_REPORT", &report)
            .env("ROBOT_DATA_DIR", &data)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("start robot-serve"),
    );
    let mut client = connect(port, &mut robot).await;

    // Ready once start-up ends.
    let started = Instant::now();
    let alive = loop {
        let reply = client
            .alive(pb::AliveQuery {
                request_id: "a".to_owned(),
            })
            .await
            .expect("alive")
            .into_inner();
        if reply.ready {
            break reply;
        }
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "never ready: {reply:?}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    assert_eq!(alive.version, env!("CARGO_PKG_VERSION"));

    // Standing, no task, the lift at rest: it may be updated.
    let verdict = client
        .query_safety(pb::SafetyQuery {
            request_id: "q".to_owned(),
            package_name: "probe-robot".to_owned(),
            intent: pb::Intent::Update as i32,
            expected_downtime_secs: 0,
        })
        .await
        .expect("query safety")
        .into_inner();
    assert!(verdict.safe, "{verdict:?}");

    // On a fast host the robot is ready within a few ticks, and a stop asked for at once
    // leaves only the ticks of the shutdown sequence itself. Asking once the running
    // report shows more than that makes the counts below a property of the run.
    let running = loop {
        if let Some(counts) = tick_counts(&report)
            && counts.len() == 3
            && counts.iter().all(|(_, ticks)| *ticks > 10)
        {
            break counts;
        }
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "the tick report never passed ten ticks: {:?}",
            tick_counts(&report)
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    };

    let ack = client
        .request_stop(pb::StopRequest {
            request_id: "s".to_owned(),
            package_name: "probe-robot".to_owned(),
            intent: pb::Intent::Update as i32,
            grace_secs: 15,
        })
        .await
        .expect("request stop")
        .into_inner();
    assert!(ack.accepted);

    let asked = Instant::now();
    let status = loop {
        if let Some(status) = robot.0.try_wait().expect("child") {
            break status;
        }
        assert!(
            asked.elapsed() < Duration::from_secs(15),
            "robot-serve still running after the grace"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    assert!(status.success(), "the shutdown sequence failed: {status}");

    let ticks: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&report).expect("the tick report")).unwrap();
    let _ = std::fs::remove_file(&report);
    let threads = ticks["threads"].as_array().expect("threads");
    let names: Vec<&str> = threads.iter().filter_map(|t| t["name"].as_str()).collect();
    assert_eq!(names, ["SafetyThread", "ControlThread", "battery_main"]);
    for (thread, (name, before)) in threads.iter().zip(&running) {
        assert_eq!(thread["name"].as_str(), Some(name.as_str()));
        // The report left at the stop is no older than the one read before asking.
        assert!(thread["ticks"].as_u64() >= Some(*before), "{thread}");
        assert!(thread["exec"]["samples"].as_u64() > Some(10), "{thread}");
    }

    assert_first_start_committed(&data).await;
}

/// The data directory `data` holds the lifetime counters of one start, the first
/// since the host booted as that directory sees it, committed when the process
/// stopped: the start, the boot, and the time the server ran inside the time the
/// computer was on. Removes the directory.
async fn assert_first_start_committed(data: &std::path::Path) {
    let committed: Vec<(String, f64)> = SqliteStore::open(data.join("robot.sqlite"))
        .expect("the counter store")
        .load_counters()
        .await
        .expect("load")
        .counters
        .robot
        .into_iter()
        .map(|v| (v.item, v.value))
        .collect();
    let _ = std::fs::remove_dir_all(data);
    let value = |item: &str| {
        committed
            .iter()
            .find(|(name, _)| name == item)
            .map_or(0.0, |(_, value)| *value)
    };
    assert!(
        (value("server_starts") - 1.0).abs() < f64::EPSILON,
        "{committed:?}"
    );
    assert!(
        (value("os_boots") - 1.0).abs() < f64::EPSILON,
        "{committed:?}"
    );
    let ran = value("server_run_s");
    assert!(ran > 0.5, "{committed:?}");
    assert!(value("pc_on_s") > ran, "{committed:?}");
}

#[test]
fn a_relative_data_directory_stops_the_start_before_anything_is_written() {
    // The agent starts the drive server in its version's directory.
    let version = std::env::temp_dir().join(format!("robot-serve-version-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&version);
    std::fs::create_dir_all(&version).expect("version directory");
    let mut robot = Robot(
        Command::new(env!("CARGO_BIN_EXE_robot-serve"))
            .current_dir(&version)
            .env("ROBOT_PEER_ADDR", format!("127.0.0.1:{}", free_port()))
            .env("ROBOT_DATA_DIR", "data")
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .expect("start robot-serve"),
    );
    let started = Instant::now();
    let status = loop {
        if let Some(status) = robot.0.try_wait().expect("child") {
            break status;
        }
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "robot-serve kept running on a relative data directory"
        );
        std::thread::sleep(Duration::from_millis(50));
    };
    let mut stderr = String::new();
    std::io::Read::read_to_string(&mut robot.0.stderr.take().expect("stderr"), &mut stderr)
        .expect("read stderr");
    let left = std::fs::read_dir(&version)
        .expect("version directory")
        .count();
    let _ = std::fs::remove_dir_all(&version);
    assert_eq!(status.code(), Some(1), "{stderr}");
    assert!(
        stderr.contains("ROBOT_DATA_DIR `data` is not an absolute path"),
        "{stderr}"
    );
    assert_eq!(left, 0, "nothing is written in the version directory");
}
