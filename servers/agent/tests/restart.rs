//! The agent restarts what it started when it dies on its own.
//!
//! The child is this test binary itself (`die`), so every OS runs it the same way.
#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "serve")]

use std::path::Path;
use std::time::{Duration, Instant};

use probe_agent_server::control::AgentControl;
use probe_agent_server::identity::AgentIdentity;
use probe_agent_server::supervise::{
    ManagedEntry, Registry, RestartPolicy, SoftwareState, Supervisor,
};
use probe_proto::agent as pb;
use probe_proto::agent::agent_control_service_server::AgentControlService;
use tonic::Request;
use uuid::Uuid;

/// How long the child lives before it exits.
const LIVE_MS_ENV: &str = "PROBE_AGENT_TEST_LIVE_MS";
/// The child's exit code.
const CODE_ENV: &str = "PROBE_AGENT_TEST_EXIT_CODE";

/// Stand-in for a program that dies: lives, then exits with the code the test set.
#[test]
#[ignore = "helper — spawned as a child by the restart tests, not run on its own"]
fn die() {
    let Ok(live) = std::env::var(LIVE_MS_ENV) else {
        return;
    };
    std::thread::sleep(Duration::from_millis(live.parse().expect("live ms")));
    std::process::exit(
        std::env::var(CODE_ENV)
            .ok()
            .and_then(|c| c.parse().ok())
            .unwrap_or(1),
    );
}

fn entry(package: &str, live_ms: u64, code: i32, restart: RestartPolicy) -> ManagedEntry {
    ManagedEntry {
        args: vec![
            "--ignored".to_owned(),
            "--exact".to_owned(),
            "die".to_owned(),
        ],
        env: [
            (LIVE_MS_ENV.to_owned(), live_ms.to_string()),
            (CODE_ENV.to_owned(), code.to_string()),
        ]
        .into_iter()
        .collect(),
        restart,
        ..ManagedEntry::new(
            package,
            "0.1.0",
            std::env::current_exe().expect("test binary path"),
        )
    }
}

fn agent(entry: ManagedEntry) -> AgentControl {
    let registry = Registry::from_entries(vec![entry], Path::new("test")).expect("registry");
    let identity = AgentIdentity::new(Uuid::new_v4(), "test-host".to_owned(), 47412);
    let data_dir = std::env::temp_dir().join(format!("probe-agent-restart-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&data_dir).expect("data dir");
    AgentControl::new(identity, Supervisor::new(registry, &data_dir))
}

async fn control(agent: &AgentControl, verb: pb::ControlVerb) -> pb::ControlAck {
    agent
        .control(Request::new(pb::ControlCommand {
            envelope: None,
            package_name: "p".to_owned(),
            verb: verb as i32,
        }))
        .await
        .expect("control call")
        .into_inner()
}

/// Runs the watch until `state` or the deadline.
async fn watch_until(agent: &AgentControl, state: SoftwareState, within: Duration) -> bool {
    let deadline = Instant::now() + within;
    while Instant::now() < deadline {
        agent.watch_once().await;
        if agent.supervisor().tracked_state("p").await == state {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    false
}

/// Runs the watch until the pid changes: a new process was started.
async fn watch_until_restarted(agent: &AgentControl, within: Duration) -> bool {
    let first = agent.supervisor().persisted_pid("p");
    let deadline = Instant::now() + within;
    while Instant::now() < deadline {
        agent.watch_once().await;
        let now = agent.supervisor().persisted_pid("p");
        if now.is_some() && now != first {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    false
}

#[tokio::test]
async fn a_program_that_dies_is_started_again() {
    let agent = agent(entry("p", 200, 3, RestartPolicy::OnFailure));
    assert!(
        control(&agent, pb::ControlVerb::ControlStart)
            .await
            .accepted
    );
    assert!(
        watch_until_restarted(&agent, Duration::from_secs(5)).await,
        "restarted after the first backoff"
    );
    let _ = agent.supervisor().stop("p").await;
}

#[tokio::test]
async fn a_program_that_ends_itself_is_left_stopped() {
    let agent = agent(entry("p", 100, 0, RestartPolicy::OnFailure));
    assert!(
        control(&agent, pb::ControlVerb::ControlStart)
            .await
            .accepted
    );
    assert!(watch_until(&agent, SoftwareState::Stopped, Duration::from_secs(5)).await);
    assert!(
        !watch_until_restarted(&agent, Duration::from_secs(2)).await,
        "code 0 is the program's own stop"
    );
}

#[tokio::test]
async fn restart_off_only_reports_the_death() {
    let agent = agent(entry("p", 100, 1, RestartPolicy::Off));
    assert!(
        control(&agent, pb::ControlVerb::ControlStart)
            .await
            .accepted
    );
    assert!(watch_until(&agent, SoftwareState::Stopped, Duration::from_secs(5)).await);
    assert!(!watch_until_restarted(&agent, Duration::from_secs(2)).await);
}

#[tokio::test]
async fn past_three_restarts_it_is_a_crash_loop_until_an_operator_starts_it() {
    let agent = agent(entry("p", 50, 1, RestartPolicy::OnFailure));
    assert!(
        control(&agent, pb::ControlVerb::ControlStart)
            .await
            .accepted
    );
    // Backoffs 1 + 2 + 4 s, then the fourth death.
    assert!(
        watch_until(&agent, SoftwareState::CrashLoop, Duration::from_secs(15)).await,
        "a crash loop past three restarts"
    );
    let reported = agent
        .get_status(Request::new(pb::GetStatusRequest { envelope: None }))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(
        reported.managed[0].state,
        pb::SoftwareState::SoftwareCrashLoop as i32
    );

    assert!(
        control(&agent, pb::ControlVerb::ControlStart)
            .await
            .accepted
    );
    assert_ne!(
        agent.supervisor().tracked_state("p").await,
        SoftwareState::CrashLoop,
        "an operator start clears it"
    );
    let _ = agent.supervisor().stop("p").await;
}

/// A program that ends with a code its manifest lists as "start me again" (a redundant
/// fleet that lost its lease) comes back each time and never reaches a crash loop.
#[tokio::test]
async fn an_exit_code_that_asks_for_a_restart_never_ends_in_a_crash_loop() {
    let mut respawning = entry("p", 50, 3, RestartPolicy::OnFailure);
    respawning.respawn_exit_codes = vec![3];
    let agent = agent(respawning);
    assert!(
        control(&agent, pb::ControlVerb::ControlStart)
            .await
            .accepted
    );
    // Counted, the fourth death would be a crash loop; each restart here waits 1 s.
    for death in 1..=5 {
        assert!(
            watch_until_restarted(&agent, Duration::from_secs(5)).await,
            "restart after death {death}"
        );
        assert_ne!(
            agent.supervisor().tracked_state("p").await,
            SoftwareState::CrashLoop
        );
    }
    let _ = agent.supervisor().stop("p").await;
}

/// A program that ends for a system reset a person asked for at the robot comes back
/// with restarting off, each time (ADR-048 Am.9).
#[tokio::test]
async fn a_system_reset_comes_back_with_restarting_off() {
    let exit = probe_agent_server::restart::SYSTEM_RESET_EXIT;
    let mut resetting = entry("p", 50, exit, RestartPolicy::Off);
    resetting.respawn_exit_codes = vec![exit];
    let agent = agent(resetting);
    assert!(
        control(&agent, pb::ControlVerb::ControlStart)
            .await
            .accepted
    );
    for reset in 1..=4 {
        assert!(
            watch_until_restarted(&agent, Duration::from_secs(5)).await,
            "back after reset {reset}"
        );
    }
    let _ = agent.supervisor().stop("p").await;
}

/// A restart that cannot even start the program counts toward the crash loop, and the
/// loop it ends in is handed back like a death, where the automatic rollback looks for it.
#[tokio::test]
async fn restarts_that_fail_to_start_end_in_a_crash_loop_the_watch_is_told_of() {
    let data_dir = std::env::temp_dir().join(format!("probe-agent-restart-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&data_dir).expect("data dir");
    let mut dying = entry("p", 50, 1, RestartPolicy::OnFailureRollback);
    let supervisor = Supervisor::new(
        Registry::from_entries(vec![dying.clone()], Path::new("test")).expect("registry"),
        &data_dir,
    );
    supervisor.start("p").await.expect("first start");

    // The program is gone from the disk after its first run.
    dying.executable = data_dir.join("gone.exe");
    supervisor.register(dying).expect("ledger");

    let deadline = Instant::now() + Duration::from_secs(20);
    let mut loop_reported = false;
    while Instant::now() < deadline && !loop_reported {
        supervisor.reap().await;
        loop_reported = supervisor
            .restart_due()
            .await
            .iter()
            .any(|d| d.verdict == probe_agent_server::restart::Verdict::CrashLoop);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(
        loop_reported,
        "the failed restarts never reported a crash loop"
    );
    assert_eq!(
        supervisor.tracked_state("p").await,
        SoftwareState::CrashLoop
    );
}

#[tokio::test]
async fn a_program_waiting_to_be_started_again_is_not_reported_as_one_that_stays_down() {
    let agent = agent(entry("p", 50, 1, RestartPolicy::OnFailure));
    assert!(
        control(&agent, pb::ControlVerb::ControlStart)
            .await
            .accepted
    );
    tokio::time::sleep(Duration::from_millis(300)).await;
    agent.watch_once().await; // the death: a restart is due in 1 s
    let row = agent.managed_snapshot().await.remove(0);
    assert_eq!(row.state(), pb::SoftwareState::SoftwareStopped);
    assert_eq!(row.busy_with, "a restart");
    agent.supervisor().stop("p").await.expect("stop");
    let row = agent.managed_snapshot().await.remove(0);
    assert_eq!(row.state(), pb::SoftwareState::SoftwareStopped);
    assert_eq!(row.busy_with, "", "a stop takes the restart back");
}

#[tokio::test]
async fn a_stop_during_the_backoff_cancels_the_restart() {
    let agent = agent(entry("p", 50, 1, RestartPolicy::OnFailure));
    assert!(
        control(&agent, pb::ControlVerb::ControlStart)
            .await
            .accepted
    );
    tokio::time::sleep(Duration::from_millis(300)).await;
    agent.watch_once().await; // the death: a restart is due in 1 s
    agent.supervisor().stop("p").await.expect("stop");
    assert!(
        !watch_until_restarted(&agent, Duration::from_secs(2)).await,
        "a person stopped it"
    );
}

#[tokio::test]
async fn configure_sets_the_option_and_an_unstated_one_keeps_it() {
    let agent = agent(entry("p", 60_000, 1, RestartPolicy::OnFailure));
    let configure = |policy: pb::RestartPolicy| {
        Request::new(pb::ConfigureCommand {
            envelope: None,
            package_name: "p".to_owned(),
            restart_policy: policy as i32,
            sw_instance_id: String::new(),
            autostart: None,
        })
    };
    assert!(
        agent
            .configure(configure(pb::RestartPolicy::RestartOnFailureRollback))
            .await
            .unwrap()
            .into_inner()
            .accepted
    );
    agent
        .configure(configure(pb::RestartPolicy::Unspecified))
        .await
        .unwrap();
    assert_eq!(
        agent.supervisor().registry().get("p").unwrap().restart,
        RestartPolicy::OnFailureRollback
    );
    let unknown = agent
        .configure(Request::new(pb::ConfigureCommand {
            envelope: None,
            package_name: "nope".to_owned(),
            restart_policy: pb::RestartPolicy::RestartOff as i32,
            sw_instance_id: String::new(),
            autostart: None,
        }))
        .await;
    assert_eq!(unknown.unwrap_err().code(), tonic::Code::NotFound);
}

/// Solution's ledger id for the install: kept by the agent, reported back so a drift is
/// seen, handed to the program at its start, and left alone by a command without one.
#[tokio::test]
async fn configure_sets_the_ledger_id_and_an_empty_one_keeps_it() {
    let agent = agent(entry("p", 60_000, 1, RestartPolicy::OnFailure));
    let configure = |policy: pb::RestartPolicy, id: &str| {
        Request::new(pb::ConfigureCommand {
            envelope: None,
            package_name: "p".to_owned(),
            restart_policy: policy as i32,
            sw_instance_id: id.to_owned(),
            autostart: None,
        })
    };
    agent
        .configure(configure(pb::RestartPolicy::Unspecified, "3fc175f8"))
        .await
        .unwrap();
    agent
        .configure(configure(pb::RestartPolicy::RestartOff, ""))
        .await
        .unwrap();
    let held = agent.supervisor().registry().get("p").unwrap().clone();
    assert_eq!(held.sw_instance_id.as_deref(), Some("3fc175f8"));
    assert_eq!(held.restart, RestartPolicy::Off);
    assert_eq!(
        held.launch_env()
            .get("PROBE_SW_INSTANCE_ID")
            .map(String::as_str),
        Some("3fc175f8")
    );
    let status = agent
        .get_status(Request::new(pb::GetStatusRequest::default()))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(status.managed[0].sw_instance_id, "3fc175f8");
}

#[tokio::test]
async fn the_clock_is_stamped_on_arrival_and_on_reply() {
    let agent = agent(entry("p", 60_000, 0, RestartPolicy::Off));
    let before = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let reading = agent
        .read_clock(Request::new(pb::ReadClockRequest { envelope: None }))
        .await
        .expect("read clock")
        .into_inner();
    let after = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let (received, replied) = (
        u128::try_from(reading.received_unix_nanos).unwrap(),
        u128::try_from(reading.replied_unix_nanos).unwrap(),
    );
    assert!(before <= received && received <= replied && replied <= after);
}

/// The start options: kept by the agent and written to its ledger, reported back so a drift is
/// seen, and left alone by a command that carries none.
#[tokio::test]
async fn configure_sets_the_start_options_and_a_command_without_them_keeps_them() {
    let agent = agent(entry("p", 60_000, 1, RestartPolicy::OnFailure));
    let options = pb::AutostartOptions {
        enabled: true,
        start_delay_secs: 5,
        start_order: 10,
        after_agent_restart: true,
        ask_first: true,
    };
    let configure = |autostart: Option<pb::AutostartOptions>| {
        Request::new(pb::ConfigureCommand {
            envelope: None,
            package_name: "p".to_owned(),
            restart_policy: pb::RestartPolicy::Unspecified as i32,
            sw_instance_id: String::new(),
            autostart,
        })
    };
    agent.configure(configure(Some(options))).await.unwrap();
    agent.configure(configure(None)).await.unwrap();
    let held = agent.supervisor().registry().get("p").unwrap().autostart;
    assert!(held.enabled && held.after_agent_restart && held.ask_first);
    assert_eq!((held.start_delay_secs, held.start_order), (5, 10));
    let status = agent
        .get_status(Request::new(pb::GetStatusRequest::default()))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(status.managed[0].autostart, Some(options));
}

/// A program that has just died, not yet looked at by the watch, is not reported as one that
/// stays down either.
#[tokio::test]
async fn a_program_that_has_just_died_is_reported_as_one_to_be_started_again() {
    let agent = agent(entry("p", 50, 1, RestartPolicy::OnFailure));
    assert!(
        control(&agent, pb::ControlVerb::ControlStart)
            .await
            .accepted
    );
    tokio::time::sleep(Duration::from_millis(500)).await;
    let row = agent.managed_snapshot().await.remove(0);
    assert_eq!(row.state(), pb::SoftwareState::SoftwareStopped);
    assert_eq!(row.busy_with, "a restart");
}

/// Between the stop and the start of a restart the program is not reported as stopped.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_restart_on_request_is_never_reported_as_a_stop() {
    let agent = std::sync::Arc::new(agent(entry("p", 60_000, 0, RestartPolicy::Off)));
    assert!(
        control(&agent, pb::ControlVerb::ControlStart)
            .await
            .accepted
    );
    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let watchers: Vec<_> = (0..4)
        .map(|_| {
            let (agent, done) = (agent.clone(), done.clone());
            tokio::spawn(async move {
                let mut down = 0;
                while !done.load(std::sync::atomic::Ordering::Relaxed) {
                    let row = agent.managed_snapshot().await.remove(0);
                    if row.state() != pb::SoftwareState::SoftwareRunning && row.busy_with.is_empty()
                    {
                        down += 1;
                    }
                }
                down
            })
        })
        .collect();
    for _ in 0..10 {
        let ack = control(&agent, pb::ControlVerb::ControlRestart).await;
        assert!(ack.accepted, "{}", ack.error_message);
    }
    done.store(true, std::sync::atomic::Ordering::Relaxed);
    let mut down = 0;
    for watcher in watchers {
        down += watcher.await.expect("watcher");
    }
    let _ = agent.supervisor().stop("p").await;
    assert_eq!(down, 0, "reports of a program that stays down");
}

/// The same host after its agent, or the host itself, was started again.
fn agent_started_again(entry: ManagedEntry, data_dir: &Path) -> AgentControl {
    let registry = Registry::from_entries(vec![entry], Path::new("test")).expect("registry");
    AgentControl::new(
        AgentIdentity::new(Uuid::new_v4(), "test-host".to_owned(), 47412),
        Supervisor::new(registry, data_dir),
    )
}

/// After the host was started again a program that does not run is reported stopped, whether
/// it ran before (its record is there, its process is not) or a person had stopped it.
#[tokio::test]
async fn a_program_that_does_not_run_after_a_boot_is_reported_stopped() {
    let data_dir = std::env::temp_dir().join(format!("probe-agent-boot-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&data_dir).expect("data dir");
    let mut ran = entry("p", 50, 1, RestartPolicy::OnFailure);
    // Nobody answers there: this program opens no lower axis.
    ran.peer_port = 1;
    let before = agent_started_again(ran.clone(), &data_dir);
    before.supervisor().start("p").await.expect("start");
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(before.supervisor().persisted_pid("p").is_some());
    drop(before);

    let agent = agent_started_again(ran.clone(), &data_dir);
    let row = agent.managed_snapshot().await.remove(0);
    assert_eq!(row.state(), pb::SoftwareState::SoftwareStopped, "it ran");

    std::fs::remove_file(data_dir.join("running-pids.json")).expect("record");
    let agent = agent_started_again(ran.clone(), &data_dir);
    let row = agent.managed_snapshot().await.remove(0);
    assert_eq!(row.state(), pb::SoftwareState::SoftwareStopped, "stopped");
    let ack = control(&agent, pb::ControlVerb::ControlStop).await;
    assert!(ack.accepted, "nothing to stop: {}", ack.error_message);

    // What cannot be told is not called stopped.
    std::fs::write(data_dir.join("running-pids.json"), "{").expect("damaged");
    let agent = agent_started_again(ran, &data_dir);
    let row = agent.managed_snapshot().await.remove(0);
    assert_eq!(row.state(), pb::SoftwareState::SoftwareUnreachable);
}

/// A program whose turn in the start sequence is still to come is not reported as one that
/// stays down, until a person stops it.
#[tokio::test]
async fn a_program_about_to_be_started_on_its_own_is_not_reported_as_one_that_stays_down() {
    let mut late = entry("p", 60_000, 0, RestartPolicy::Off);
    late.peer_port = 1;
    late.autostart.enabled = true;
    late.autostart.start_delay_secs = 60;
    let data_dir = std::env::temp_dir().join(format!("probe-agent-late-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&data_dir).expect("data dir");
    let agent = std::sync::Arc::new(agent_started_again(late, &data_dir));
    probe_agent_server::control::spawn_autostart(
        agent.clone(),
        probe_agent_server::autostart::Occasion::HostBoot,
    );
    let row = agent.managed_snapshot().await.remove(0);
    assert_eq!(row.busy_with, "a start");
    assert!(control(&agent, pb::ControlVerb::ControlStop).await.accepted);
    let row = agent.managed_snapshot().await.remove(0);
    assert_eq!(row.state(), pb::SoftwareState::SoftwareStopped);
    assert_eq!(row.busy_with, "", "a stop takes the start back");
}

/// A fleet of a pair is not started from what this host recorded before it went down: it is
/// reported as waiting, and stays down until it is started from outside.
#[tokio::test]
async fn a_program_that_asks_first_waits_to_be_started_after_a_boot() {
    let mut fleet = entry("p", 60_000, 0, RestartPolicy::Off);
    fleet.peer_port = 1;
    fleet.autostart.enabled = true;
    fleet.autostart.ask_first = true;
    let data_dir = std::env::temp_dir().join(format!("probe-agent-asks-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&data_dir).expect("data dir");
    let agent = std::sync::Arc::new(agent_started_again(fleet, &data_dir));
    probe_agent_server::control::spawn_autostart(
        agent.clone(),
        probe_agent_server::autostart::Occasion::HostBoot,
    );
    let mut row = agent.managed_snapshot().await.remove(0);
    assert_eq!(row.busy_with, "", "this agent is not about to start it");
    for _ in 0..50 {
        if row.awaits_start {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
        row = agent.managed_snapshot().await.remove(0);
    }
    assert!(row.awaits_start, "{row:?}");
    assert_eq!(row.state(), pb::SoftwareState::SoftwareStopped);

    let ack = control(&agent, pb::ControlVerb::ControlStart).await;
    assert!(ack.accepted, "{}", ack.error_message);
    let row = agent.managed_snapshot().await.remove(0);
    assert!(!row.awaits_start);
    assert_eq!(row.state(), pb::SoftwareState::SoftwareRunning);
    let _ = agent.supervisor().stop("p").await;
    let row = agent.managed_snapshot().await.remove(0);
    assert!(!row.awaits_start, "a person stopped it");
}

/// Whether program `p` waits to be started by the time `within` has passed.
async fn waits(agent: &AgentControl, within: Duration) -> bool {
    let deadline = Instant::now() + within;
    loop {
        let waits = agent.managed_snapshot().await.remove(0).awaits_start;
        if waits || Instant::now() >= deadline {
            return waits;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// The agent restarts while a program waits to be started after a boot, or before its turn
/// came: the program waits again, instead of staying down with nobody to say why. One started
/// or stopped since does not, and neither does one that waited in an earlier boot.
#[tokio::test]
async fn a_wait_for_a_start_after_a_boot_outlives_the_agent() {
    use probe_agent_server::autostart::Occasion;

    const SOON: Duration = Duration::from_secs(5);
    const NEVER: Duration = Duration::from_millis(500);

    let mut fleet = entry("p", 60_000, 0, RestartPolicy::Off);
    fleet.peer_port = 1;
    fleet.autostart.enabled = true;
    fleet.autostart.ask_first = true;
    let up = |fleet: &ManagedEntry, data_dir: &Path, occasion| {
        let agent = std::sync::Arc::new(agent_started_again(fleet.clone(), data_dir));
        probe_agent_server::control::spawn_autostart(agent.clone(), occasion);
        agent
    };
    let new_dir = || {
        let dir = std::env::temp_dir().join(format!("probe-agent-waits-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("data dir");
        dir
    };

    for verb in [pb::ControlVerb::ControlStart, pb::ControlVerb::ControlStop] {
        let dir = new_dir();
        assert!(waits(&up(&fleet, &dir, Occasion::HostBoot), SOON).await);
        let agent = up(&fleet, &dir, Occasion::AgentRestart);
        assert!(waits(&agent, SOON).await, "it still waits");
        let ack = control(&agent, verb).await;
        assert!(ack.accepted, "{}", ack.error_message);
        assert!(!waits(&agent, NEVER).await);
        let _ = agent.supervisor().stop("p").await;
        let agent = up(&fleet, &dir, Occasion::AgentRestart);
        assert!(!waits(&agent, NEVER).await, "ended by {verb:?}");
    }

    let dir = new_dir();
    let mut late = fleet.clone();
    late.autostart.start_delay_secs = 60;
    drop(up(&late, &dir, Occasion::HostBoot));
    let agent = up(&late, &dir, Occasion::AgentRestart);
    assert!(waits(&agent, SOON).await, "its turn had yet to come");

    // The next boot has nothing to start.
    let mut off = fleet.clone();
    off.autostart.enabled = false;
    drop(up(&off, &dir, Occasion::HostBoot));
    let agent = up(&fleet, &dir, Occasion::AgentRestart);
    assert!(!waits(&agent, NEVER).await, "of an earlier boot");
}
