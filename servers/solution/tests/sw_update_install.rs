//! Resolution and state machine of the signal-to-install trigger.
//!
//! **What this suite can see is the state machine.** A real install that spawns an
//! agent and reaches `Alive` needs a robot-host agent process, so it is gated on
//! infrastructure. Everything before that (claiming the signal, **resolving**
//! robot + release into that robot's install, its host agent and the OS
//! build, trying to connect to the agent and recording the result on the ledger)
//! is visible with the database alone.
//!
//! **The positive control is the core.** That resolution got as far as the agent
//! connect is proven by failing with *"the agent did not answer"*: it reached
//! that point. The two cases that stop earlier (the robot does not run this
//! package, the release is not a release) must fail with **other reasons**.
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution_test
//! cargo test -p probe-solution-server --test sw_update_install
//! ```
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::http::StatusCode;
use probe_proto::agent as agent_pb;
use probe_proto::agent::agent_control_service_server::{
    AgentControlService, AgentControlServiceServer,
};
use probe_solution_server::fleet_client::SYNC_DEADLINE;
use probe_solution_server::sw_update_installer::{
    InstallWatch, confirm_install, install_signal, report_outcome, report_unreported,
};
use serde_json::{Value, json};
use sqlx::PgPool;
use tonic::{Request, Response, Status};
use uuid::Uuid;

mod common;
use common::stand_in_fleet::{StandIn, Updates, spawn_fleet};
use common::{Opts, fixture, name, request, role_token};

/// Seeds one robot and returns `(instance_id, serial)`. The fleet names it by
/// the id; a signal row also keeps the serial.
async fn seed_robot(pool: &PgPool) -> (Uuid, String) {
    let model_id: Uuid =
        sqlx::query_scalar("INSERT INTO robot_models (name) VALUES ($1) RETURNING id")
            .bind(name("model"))
            .fetch_one(pool)
            .await
            .expect("seed robot model");
    let serial = name("amr");
    let instance_id: Uuid = sqlx::query_scalar(
        "INSERT INTO robot_instances (model_id, serial_number) VALUES ($1, $2) RETURNING id",
    )
    .bind(model_id)
    .bind(&serial)
    .fetch_one(pool)
    .await
    .expect("seed robot instance");
    (instance_id, serial)
}

/// Seeds one release with a Linux build under a package and returns `(release_id, artifact_id)`.
async fn seed_release(pool: &PgPool, package_id: Uuid, version: &str) -> (Uuid, Uuid) {
    let release_id: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_releases (package_id, version) VALUES ($1, $2) RETURNING id",
    )
    .bind(package_id)
    .bind(version)
    .fetch_one(pool)
    .await
    .expect("seed release");
    let artifact_id: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_release_artifacts
            (release_id, os, package_hash, signature, storage_path)
         VALUES ($1, 'linux', $2, 'sig', '/dev/null')
         RETURNING id",
    )
    .bind(release_id)
    // `package_hash` is UNIQUE, so each seed takes a fresh value.
    .bind(Uuid::new_v4().simple().to_string())
    .fetch_one(pool)
    .await
    .expect("seed artifact");
    (release_id, artifact_id)
}

/// Seeds one pending signal, with a hold ticket of its own, and returns its id.
async fn seed_signal(pool: &PgPool, serial: &str, robot_id: Uuid, release_id: &str) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO sw_update_signals (robot_serial, robot_instance_id, release_id, hold_ticket)
         VALUES ($1, $2, $3, $4) RETURNING id",
    )
    .bind(serial)
    .bind(robot_id)
    .bind(release_id)
    .bind(Uuid::new_v4())
    .fetch_one(pool)
    .await
    .expect("seed signal")
}

/// How one signal ended (status, reason).
async fn outcome(pool: &PgPool, id: Uuid) -> (String, Option<String>) {
    sqlx::query_as("SELECT status, failure_reason FROM sw_update_signals WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .expect("read signal outcome")
}

#[tokio::test]
async fn resolution_reaches_the_agent_and_records_each_outcome() {
    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let pool = fx.pool.clone();

    // Setup: a robot, package P (v1) the robot already runs, and the robot's host agent.
    let (robot_id, serial) = seed_robot(&pool).await;
    let package_id: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_packages (name, target_device_type) VALUES ($1, 'robot') RETURNING id",
    )
    .bind(name("family"))
    .fetch_one(&pool)
    .await
    .expect("seed package");
    let (_v1, v1_artifact) = seed_release(&pool, package_id, "1.0.0").await;
    let (v2_release, _v2_artifact) = seed_release(&pool, package_id, "2.0.0").await;

    // This robot's install doubles as its host agent (one row, since probe-agent lives
    // on the robot). It has an `agent_id`, so the COALESCE in `sw_operations::resolve`
    // picks the row itself as the agent, and its address is **a port nobody listens
    // on**, so the connect always fails; that failure is the evidence that
    // *"resolution got this far"*.
    let dead_addr = "127.0.0.1:59";
    sqlx::query(
        "INSERT INTO sw_instances
            (artifact_id, host_name, host_address, host_kind, robot_instance_id, agent_id, state)
         VALUES ($1, $2, $3, 'Robot', $4, $5, 'Running')",
    )
    .bind(v1_artifact)
    .bind(name("host"))
    .bind(dead_addr)
    .bind(robot_id)
    .bind(name("agt"))
    .execute(&pool)
    .await
    .expect("seed the robot's host agent instance");

    // 1. A ready robot: resolution reaches the agent connect, which fails on the dead
    //    address with *"the agent did not answer"*, so release, install, agent and OS
    //    build all resolved.
    let mut watch = InstallWatch::default();
    let ready = seed_signal(&pool, &serial, robot_id, &v2_release.to_string()).await;
    assert!(
        install_signal(&pool, ready, &mut watch).await,
        "a pending signal is claimed"
    );
    let (status, reason) = outcome(&pool, ready).await;
    assert_eq!(status, "failed", "the dead address cannot install");
    let reason = reason.expect("a failure records why");
    assert!(
        reason.contains("did not answer"),
        "resolution reached the agent (release·instance·agent·os all resolved): {reason}"
    );

    // 2. A robot that does not run this package stops earlier, **for another reason**.
    let (other_robot, other_serial) = seed_robot(&pool).await;
    let not_running = seed_signal(&pool, &other_serial, other_robot, &v2_release.to_string()).await;
    assert!(install_signal(&pool, not_running, &mut watch).await);
    let (status, reason) = outcome(&pool, not_running).await;
    assert_eq!(status, "failed");
    assert!(
        reason
            .expect("reason")
            .contains("not running this software family"),
        "a robot without this family is refused before any agent is contacted"
    );

    // 3. The release is not a release (not even a UUID): refused for its own reason.
    let bad = seed_signal(&pool, &serial, robot_id, "not-a-release").await;
    assert!(install_signal(&pool, bad, &mut watch).await);
    let (status, reason) = outcome(&pool, bad).await;
    assert_eq!(status, "failed");
    assert!(reason.expect("reason").contains("not a valid release"));

    // 4. An unknown signal has nothing to claim.
    assert!(
        !install_signal(&pool, Uuid::new_v4(), &mut watch).await,
        "there is nothing to claim for an unknown id"
    );

    // 5. A signal already driven is not driven again (it is no longer pending).
    assert!(
        !install_signal(&pool, ready, &mut watch).await,
        "a signal already driven is not pending, so it is not claimed again"
    );
}

// --- installs nobody heard the end of -----------------------------------------

/// A restarted worker finds a row `installing` while the agent finishes on its
/// own: nothing is told and nobody can cancel until the agent is done.
#[tokio::test]
async fn a_restart_keeps_an_install_open_until_its_agent_is_done() {
    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let pool = fx.pool.clone();
    let _turn = FLEET.lock().await;
    let fleet = running_fleet(&pool, Updates::Holds).await;
    let (agent, address) = spawn_agent().await;
    let (robot_id, serial, release) = robot_on_agent(&pool, &address).await;
    agent.reports(&pool, robot_id, "an install").await;
    let id = seed_signal(&pool, &serial, robot_id, &release).await;
    sqlx::query(
        "UPDATE sw_update_signals
            SET status = 'installing', attempted_at = now(),
                agent_id = (SELECT agent_id FROM sw_instances WHERE robot_instance_id = $2)
          WHERE id = $1",
    )
    .bind(id)
    .bind(robot_id)
    .execute(&pool)
    .await
    .expect("mark the signal as mid-install");
    let admin = role_token(&fx, "admin", "Administrator").await;

    let mut watch = InstallWatch::default();
    confirm_install(&pool, id, &mut watch).await;
    assert_eq!(delivery(&pool, id).await.0, "installing");
    let (status, body) = act(&fx, &admin, id, "cancel").await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(!report_outcome(&pool, id).await, "nothing is owed yet");
    assert!(heard_for(&fleet, &robot_id.to_string()).is_empty());

    agent.reports(&pool, robot_id, "").await;
    confirm_install(&pool, id, &mut watch).await;
    let (status, reason, reported) = delivery(&pool, id).await;
    assert_eq!(status, "failed");
    let reason = reason.expect("reason");
    assert!(
        reason.contains("interrupted by a Solution restart"),
        "{reason}"
    );
    assert!(reported, "the fleet is told at once");

    let (status, body) = act(&fx, &admin, id, "cancel").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(report_outcome(&pool, id).await);
    let heard = heard_for(&fleet, &robot_id.to_string());
    assert_eq!(heard.len(), 2, "{heard:?}");
    assert!(heard[0].starts_with(&format!("settled {robot_id} {release} FAILED ")));
    assert_eq!(heard[1], format!("settled {robot_id} {release} CANCELLED "));
    stop_suite_fleets(&pool).await;
}

/// A stream that breaks off, or ends without saying how the install went, makes
/// the update neither failed nor installed while the agent is at it.
#[tokio::test]
async fn an_install_nobody_heard_the_end_of_waits_for_its_agent() {
    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let pool = fx.pool.clone();
    let _turn = FLEET.lock().await;
    let fleet = running_fleet(&pool, Updates::Holds).await;
    let (agent, address) = spawn_agent().await;

    for (how, cause) in [
        (Installs::BreaksOff, "broke off during installing"),
        (Installs::EndsWordless, "without saying how it went"),
    ] {
        agent.installs(how);
        let (robot_id, serial, release) = robot_on_agent(&pool, &address).await;
        agent.reports(&pool, robot_id, "an install").await;
        let id = seed_signal(&pool, &serial, robot_id, &release).await;

        let mut watch = InstallWatch::default();
        assert!(install_signal(&pool, id, &mut watch).await);
        assert_eq!(delivery(&pool, id).await.0, "installing", "{cause}");
        confirm_install(&pool, id, &mut watch).await;
        assert_eq!(delivery(&pool, id).await.0, "installing", "{cause}");
        assert!(heard_for(&fleet, &robot_id.to_string()).is_empty());

        agent.reports(&pool, robot_id, "").await;
        confirm_install(&pool, id, &mut watch).await;
        let (status, reason, reported) = delivery(&pool, id).await;
        assert_eq!(status, "failed");
        let reason = reason.expect("reason");
        assert!(reason.contains(cause), "{reason}");
        assert!(reported);
    }
    stop_suite_fleets(&pool).await;
}

/// Once the agent is done with an install nobody heard the end of, it counts as
/// installed only if the agent runs the release: another version, or one that
/// does not run, is a failed update. While the agent is at it, running the
/// release says nothing yet.
#[tokio::test]
async fn a_lost_install_is_installed_only_if_the_agent_runs_the_release() {
    use agent_pb::SoftwareState::{SoftwareRunning, SoftwareStopped};

    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let pool = fx.pool.clone();
    let _turn = FLEET.lock().await;
    let fleet = running_fleet(&pool, Updates::Holds).await;
    let (agent, address) = spawn_agent().await;
    agent.installs(Installs::BreaksOff);

    for (version, state, ends) in [
        ("2.0.0", SoftwareRunning, "installed"),
        ("1.0.0", SoftwareRunning, "failed"),
        ("2.0.0", SoftwareStopped, "failed"),
    ] {
        let case = format!("{version} {state:?}");
        let (robot_id, serial, release) = robot_on_agent(&pool, &address).await;
        agent
            .reports_software(&pool, robot_id, "an install", version, state)
            .await;
        let id = seed_signal(&pool, &serial, robot_id, &release).await;
        let mut watch = InstallWatch::default();
        assert!(install_signal(&pool, id, &mut watch).await);
        assert_eq!(delivery(&pool, id).await.0, "installing", "{case}");

        agent
            .reports_software(&pool, robot_id, "", version, state)
            .await;
        confirm_install(&pool, id, &mut watch).await;
        let (status, reason, reported) = delivery(&pool, id).await;
        assert_eq!(status, ends, "{case}: {reason:?}");
        assert!(reported, "{case}");
        let heard = heard_for(&fleet, &robot_id.to_string());
        assert_eq!(heard.len(), 1, "{case}: {heard:?}");
        if ends == "installed" {
            assert_eq!(reason, None, "{case}");
            assert_eq!(heard[0], format!("installed {robot_id} {release}"));
        } else {
            assert!(
                heard[0].starts_with(&format!("settled {robot_id} {release} FAILED ")),
                "{case}: {heard:?}"
            );
        }
    }
    stop_suite_fleets(&pool).await;
}

/// The agent turning the command away is its own word at once, unless it names
/// work on the software: that work may still change the robot.
#[tokio::test]
async fn a_refused_install_fails_once_the_agent_is_not_at_work_on_the_software() {
    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let pool = fx.pool.clone();
    let _turn = FLEET.lock().await;
    stop_suite_fleets(&pool).await;
    let (agent, address) = spawn_agent().await;
    agent.installs(Installs::Refuses);
    let mut watch = InstallWatch::default();

    let (robot_id, serial, release) = robot_on_agent(&pool, &address).await;
    agent.reports(&pool, robot_id, "").await;
    let idle = seed_signal(&pool, &serial, robot_id, &release).await;
    assert!(install_signal(&pool, idle, &mut watch).await);
    let (status, reason) = outcome(&pool, idle).await;
    assert_eq!(status, "failed");
    let reason = reason.expect("reason");
    assert!(reason.contains("refused to install"), "{reason}");

    let (robot_id, serial, release) = robot_on_agent(&pool, &address).await;
    agent.reports(&pool, robot_id, "an install").await;
    let busy = seed_signal(&pool, &serial, robot_id, &release).await;
    assert!(install_signal(&pool, busy, &mut watch).await);
    assert_eq!(outcome(&pool, busy).await.0, "installing");
    agent.reports(&pool, robot_id, "").await;
    confirm_install(&pool, busy, &mut watch).await;
    assert_eq!(outcome(&pool, busy).await.0, "failed");
}

/// An agent that does not answer is not waited for past the limit, and an answer
/// starts the count again. Another host at the agent's address is no answer.
#[tokio::test]
async fn an_agent_silent_past_the_limit_ends_the_wait() {
    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let pool = fx.pool.clone();
    let _turn = FLEET.lock().await;
    stop_suite_fleets(&pool).await;
    let (agent, address) = spawn_agent().await;
    agent.installs(Installs::BreaksOff);
    let (robot_id, serial, release) = robot_on_agent(&pool, &address).await;
    let id = seed_signal(&pool, &serial, robot_id, &release).await;
    // Well above what two questions in a row take on a loaded machine.
    let limit = Duration::from_secs(3);
    let past_limit = limit + Duration::from_millis(100);
    let mut watch = InstallWatch::with_silent_limit(limit);

    assert!(install_signal(&pool, id, &mut watch).await);
    assert_eq!(outcome(&pool, id).await.0, "installing");

    tokio::time::sleep(past_limit).await;
    agent.reports(&pool, robot_id, "an install").await;
    confirm_install(&pool, id, &mut watch).await;
    agent.goes_silent();
    confirm_install(&pool, id, &mut watch).await;
    assert_eq!(
        outcome(&pool, id).await.0,
        "installing",
        "the silence is counted from the last answer"
    );

    tokio::time::sleep(past_limit).await;
    agent.reports_as("another-host");
    confirm_install(&pool, id, &mut watch).await;
    let (status, reason) = outcome(&pool, id).await;
    assert_eq!(status, "failed");
    let reason = reason.expect("reason");
    assert!(reason.contains("no answer from the host agent"), "{reason}");
}

// --- outcomes owed to the fleet, and a person's two ways out ------------------

/// Every running fleet hears every update outcome, so two tests with fleets up at
/// once would answer for each other's rows. The tests that run a fleet take turns.
static FLEET: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

type Progress<T> = Pin<Box<dyn tokio_stream::Stream<Item = Result<T, Status>> + Send>>;

/// How the fake agent's `Install` goes.
#[derive(Clone, Copy, Default)]
enum Installs {
    #[default]
    Completes,
    /// The agent's last frame says it failed.
    Fails,
    /// The call is turned away.
    Refuses,
    /// The stream errors part way.
    BreaksOff,
    /// The stream closes cleanly with no last word.
    EndsWordless,
    /// The stream errors after the frame that says it completed.
    CompletesThenBreaks,
}

/// A host agent that stages anything and installs as `installs` says.
/// `GetStatus` answers `status`, and errors while that is `None`.
#[derive(Clone, Default)]
struct FakeAgent {
    installs: Arc<Mutex<Installs>>,
    status: Arc<Mutex<Option<agent_pb::AgentStatus>>>,
}

/// A status from the agent `agent_id` managing `managed`.
fn status_of(agent_id: &str, managed: Vec<agent_pb::ManagedSoftware>) -> agent_pb::AgentStatus {
    agent_pb::AgentStatus {
        identity: Some(agent_pb::AgentAnnouncement {
            agent_id: agent_id.to_owned(),
            ..Default::default()
        }),
        managed,
        ..Default::default()
    }
}

impl FakeAgent {
    fn installs(&self, how: Installs) {
        *self.installs.lock().unwrap() = how;
    }

    fn goes_silent(&self) {
        *self.status.lock().unwrap() = None;
    }

    /// Answers `GetStatus` as before, its software done being worked on and
    /// running `version`.
    fn finishes(&self, version: &str) {
        let mut status = self.status.lock().unwrap();
        for software in &mut status.as_mut().expect("a status to change").managed {
            software.busy_with.clear();
            version.clone_into(&mut software.version);
            software.state = agent_pb::SoftwareState::SoftwareRunning as i32;
        }
    }

    /// Answers `GetStatus` as some other agent with nothing to report.
    fn reports_as(&self, agent_id: &str) {
        *self.status.lock().unwrap() = Some(status_of(agent_id, Vec::new()));
    }

    /// Answers `GetStatus` as this robot's agent, with `work` going on for its
    /// software (empty = none), which does not run.
    async fn reports(&self, pool: &PgPool, robot_id: Uuid, work: &str) {
        let stopped = agent_pb::SoftwareState::SoftwareStopped;
        self.reports_software(pool, robot_id, work, "1.0.0", stopped)
            .await;
    }

    /// [`Self::reports`] with the version and state of the software.
    async fn reports_software(
        &self,
        pool: &PgPool,
        robot_id: Uuid,
        work: &str,
        version: &str,
        state: agent_pb::SoftwareState,
    ) {
        let (agent_id, package_name): (String, String) = sqlx::query_as(
            "SELECT si.agent_id, p.name
               FROM sw_instances si
               JOIN sw_release_artifacts a ON a.id = si.artifact_id
               JOIN sw_releases r ON r.id = a.release_id
               JOIN sw_packages p ON p.id = r.package_id
              WHERE si.robot_instance_id = $1",
        )
        .bind(robot_id)
        .fetch_one(pool)
        .await
        .expect("the robot's agent and package");
        let managed = vec![agent_pb::ManagedSoftware {
            package_name,
            version: version.to_owned(),
            state: state as i32,
            busy_with: work.to_owned(),
            ..Default::default()
        }];
        *self.status.lock().unwrap() = Some(status_of(&agent_id, managed));
    }
}

#[tonic::async_trait]
impl AgentControlService for FakeAgent {
    type StageStream = Progress<agent_pb::TransferProgress>;
    type InstallStream = Progress<agent_pb::InstallProgress>;
    type RollbackStream = Progress<agent_pb::InstallProgress>;
    type ExecStream = Progress<agent_pb::ExecOutput>;

    async fn stage(
        &self,
        _: Request<agent_pb::StageCommand>,
    ) -> Result<Response<Self::StageStream>, Status> {
        Ok(Response::new(Box::pin(tokio_stream::iter(Vec::new()))))
    }
    async fn install(
        &self,
        _: Request<agent_pb::InstallCommand>,
    ) -> Result<Response<Self::InstallStream>, Status> {
        let frame = |state: agent_pb::InstallState| agent_pb::InstallProgress {
            state: state as i32,
            message: "post script exited 3, rolled back".to_owned(),
            ..Default::default()
        };
        let working = agent_pb::InstallState::InstallExtracting;
        let frames = match *self.installs.lock().unwrap() {
            Installs::Completes => vec![Ok(frame(agent_pb::InstallState::InstallCompleted))],
            Installs::Fails => vec![Ok(frame(agent_pb::InstallState::InstallFailed))],
            Installs::Refuses => {
                return Err(Status::failed_precondition(
                    "the package is busy with an install",
                ));
            }
            Installs::BreaksOff => vec![Ok(frame(working)), Err(Status::unavailable("link lost"))],
            Installs::EndsWordless => vec![Ok(frame(working))],
            Installs::CompletesThenBreaks => vec![
                Ok(frame(agent_pb::InstallState::InstallCompleted)),
                Err(Status::unavailable("link lost")),
            ],
        };
        Ok(Response::new(Box::pin(tokio_stream::iter(frames))))
    }
    async fn exec(
        &self,
        _: Request<agent_pb::ExecCommand>,
    ) -> Result<Response<Self::ExecStream>, Status> {
        Err(Status::unimplemented("fake"))
    }
    async fn get_status(
        &self,
        _: Request<agent_pb::GetStatusRequest>,
    ) -> Result<Response<agent_pb::AgentStatus>, Status> {
        self.status
            .lock()
            .unwrap()
            .clone()
            .map(Response::new)
            .ok_or_else(|| Status::unavailable("silent"))
    }
    async fn get_host_info(
        &self,
        _: Request<agent_pb::GetHostInfoRequest>,
    ) -> Result<Response<agent_pb::HostInfo>, Status> {
        Err(Status::unimplemented("fake"))
    }
    async fn control(
        &self,
        _: Request<agent_pb::ControlCommand>,
    ) -> Result<Response<agent_pb::ControlAck>, Status> {
        Err(Status::unimplemented("fake"))
    }
    async fn rollback(
        &self,
        _: Request<agent_pb::RollbackCommand>,
    ) -> Result<Response<Self::RollbackStream>, Status> {
        Err(Status::unimplemented("fake"))
    }
    async fn configure(
        &self,
        _: Request<agent_pb::ConfigureCommand>,
    ) -> Result<Response<agent_pb::ControlAck>, Status> {
        Err(Status::unimplemented("fake"))
    }
    async fn read_clock(
        &self,
        _: Request<agent_pb::ReadClockRequest>,
    ) -> Result<Response<agent_pb::ClockReading>, Status> {
        Err(Status::unimplemented("fake"))
    }
    async fn enroll(
        &self,
        _: Request<agent_pb::EnrollRequest>,
    ) -> Result<Response<agent_pb::EnrollReply>, Status> {
        Err(Status::unimplemented("fake"))
    }
    async fn leave(
        &self,
        _: Request<agent_pb::LeaveRequest>,
    ) -> Result<Response<agent_pb::ControlAck>, Status> {
        Err(Status::unimplemented("fake"))
    }
    async fn set_time_role(
        &self,
        _: Request<agent_pb::TimeRoleRequest>,
    ) -> Result<Response<agent_pb::TimeReply>, Status> {
        Err(Status::unimplemented("fake"))
    }
    async fn resync_time(
        &self,
        _: Request<agent_pb::ResyncTimeRequest>,
    ) -> Result<Response<agent_pb::TimeReply>, Status> {
        Err(Status::unimplemented("fake"))
    }
    async fn get_time_status(
        &self,
        _: Request<agent_pb::GetTimeStatusRequest>,
    ) -> Result<Response<agent_pb::TimeReply>, Status> {
        Err(Status::unimplemented("fake"))
    }
}

/// The fake agent on a free port, and its address.
async fn spawn_agent() -> (FakeAgent, String) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let fake = FakeAgent::default();
    let service = AgentControlServiceServer::new(fake.clone());
    tokio::spawn(async move {
        let _ = tonic::transport::Server::builder()
            .add_service(service)
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
            .await;
    });
    (fake, address)
}

/// A robot that runs v1 of a package through a host agent at `agent`, and the
/// v2 release to update it to: `(robot_id, serial, v2_release_id)`.
async fn robot_on_agent(pool: &PgPool, agent: &str) -> (Uuid, String, String) {
    let (robot_id, serial) = seed_robot(pool).await;
    let package_id: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_packages (name, target_device_type) VALUES ($1, 'robot') RETURNING id",
    )
    .bind(name("family"))
    .fetch_one(pool)
    .await
    .expect("seed package");
    let (_, v1_artifact) = seed_release(pool, package_id, "1.0.0").await;
    let (v2_release, _) = seed_release(pool, package_id, "2.0.0").await;
    sqlx::query(
        "INSERT INTO sw_instances
            (artifact_id, host_name, host_address, host_kind, robot_instance_id, agent_id, state)
         VALUES ($1, $2, $3, 'Robot', $4, $5, 'Running')",
    )
    .bind(v1_artifact)
    .bind(name("host"))
    .bind(agent)
    .bind(robot_id)
    .bind(name("agt"))
    .execute(pool)
    .await
    .expect("seed the robot's host agent instance");
    (robot_id, serial, v2_release.to_string())
}

/// Stops every solution this suite left running, so only the fleet a test starts
/// answers for its rows.
async fn stop_suite_fleets(pool: &PgPool) {
    sqlx::query("UPDATE solutions SET state = 'Stopped' WHERE name LIKE $1")
        .bind(format!("t-{}-%", common::SUITE))
        .execute(pool)
        .await
        .expect("stop the suite's solutions");
}

/// A running solution whose fleet is a stand-in, answering updates as `updates`.
async fn running_fleet(pool: &PgPool, updates: Updates) -> StandIn {
    stop_suite_fleets(pool).await;
    let map_id: Uuid = sqlx::query_scalar("INSERT INTO maps (name) VALUES ($1) RETURNING id")
        .bind(name("map"))
        .fetch_one(pool)
        .await
        .expect("seed map");
    let (fleet, url) = spawn_fleet().await;
    fleet.updates(updates);
    let install = common::seed_sw_instance(pool, "fleet").await;
    sqlx::query("UPDATE sw_instances SET service_url = $2 WHERE id = $1")
        .bind(install)
        .bind(&url)
        .execute(pool)
        .await
        .expect("fleet install");
    sqlx::query(
        "INSERT INTO solutions (name, map_id, robot_assignments, state, fleet_sw_instance_id)
         VALUES ($1, $2, '[]', 'Running(Live)', $3)",
    )
    .bind(name("sol"))
    .bind(map_id)
    .bind(install)
    .execute(pool)
    .await
    .expect("running solution");
    fleet
}

/// `(status, failure_reason, fleet answered)` of one signal.
async fn delivery(pool: &PgPool, id: Uuid) -> (String, Option<String>, bool) {
    sqlx::query_as(
        "SELECT status, failure_reason, fleet_reported_at IS NOT NULL
           FROM sw_update_signals WHERE id = $1",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .expect("read signal delivery")
}

/// The outcomes the fleet heard about this robot.
fn heard_for(fleet: &StandIn, robot_id: &str) -> Vec<String> {
    fleet
        .outcomes()
        .into_iter()
        .filter(|h| h.contains(&format!(" {robot_id} ")))
        .collect()
}

/// `POST /sw-update-signals/{id}/{action}` as `token`.
async fn act(fx: &common::Fixture, token: &str, id: Uuid, action: &str) -> (StatusCode, Value) {
    let reply = request(
        &fx.app,
        "POST",
        &format!("/api/v1/sw-update-signals/{id}/{action}"),
        None,
        Opts {
            token: Some(token),
            ..Opts::default()
        },
    )
    .await;
    (reply.status, reply.body)
}

#[tokio::test]
async fn a_failed_install_tells_the_fleet_why() {
    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let pool = fx.pool.clone();
    let _turn = FLEET.lock().await;
    let fleet = running_fleet(&pool, Updates::Holds).await;
    let (agent, address) = spawn_agent().await;
    agent.installs(Installs::Fails);
    let (robot_id, serial, release) = robot_on_agent(&pool, &address).await;
    let id = seed_signal(&pool, &serial, robot_id, &release).await;

    // The agent's own word settles it, without asking what it is doing.
    assert!(install_signal(&pool, id, &mut InstallWatch::default()).await);

    let (status, reason, reported) = delivery(&pool, id).await;
    assert_eq!(status, "failed");
    let reason = reason.expect("a failure records why");
    assert!(reason.contains("rolled back"), "{reason}");
    assert!(
        reported,
        "the fleet answered, so the failure is no longer owed"
    );
    assert_eq!(
        heard_for(&fleet, &robot_id.to_string()),
        vec![format!("settled {robot_id} {release} FAILED {reason}")],
        "the fleet hears FAILED with the reason, once"
    );
    assert!(
        !report_outcome(&pool, id).await,
        "an outcome the fleet answered for is not sent again"
    );
    stop_suite_fleets(&pool).await;
}

/// A fleet that takes an outcome and never answers holds the send only until
/// the deadline: the outcome stays owed, and the worker goes on to the next
/// install.
#[tokio::test]
async fn a_fleet_that_never_answers_an_outcome_does_not_hold_the_worker() {
    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let pool = fx.pool.clone();
    let _turn = FLEET.lock().await;
    let fleet = running_fleet(&pool, Updates::Mute).await;
    let (first_robot, first_serial) = seed_robot(&pool).await;
    let first = seed_signal(&pool, &first_serial, first_robot, "not-a-release").await;
    let (second_robot, second_serial) = seed_robot(&pool).await;
    let second = seed_signal(&pool, &second_serial, second_robot, "not-a-release").await;
    // Fleets other suites left running may be unreachable and take their own
    // connect timeouts first, so each bound starts once the outcome reached
    // the mute fleet.
    let reach = SYNC_DEADLINE * 6;
    let bound = SYNC_DEADLINE + std::time::Duration::from_secs(5);
    let install_while_mute = |id: Uuid| {
        let pool = pool.clone();
        let fleet = fleet.clone();
        async move {
            let installing = tokio::spawn({
                let pool = pool.clone();
                async move { install_signal(&pool, id, &mut InstallWatch::default()).await }
            });
            tokio::time::timeout(reach, fleet.outcome_entered())
                .await
                .expect("the outcome reached the fleet");
            tokio::time::timeout(bound, installing).await
        }
    };

    let ended = install_while_mute(first).await;
    assert!(
        ended.is_ok(),
        "one outcome send ends within a bound though the fleet never answers"
    );
    let (status, _, reported) = delivery(&pool, first).await;
    assert_eq!(status, "failed");
    assert!(!reported, "an outcome the fleet never answered stays owed");

    let next = install_while_mute(second).await;
    assert!(
        matches!(next, Ok(Ok(true))),
        "the worker goes on to the next install"
    );
    assert_eq!(delivery(&pool, second).await.0, "failed");
    assert!(!delivery(&pool, second).await.2);

    fleet.updates(Updates::Down);
    stop_suite_fleets(&pool).await;
}

#[tokio::test]
async fn an_outcome_the_fleet_missed_is_sent_by_the_next_tick() {
    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let pool = fx.pool.clone();
    let _turn = FLEET.lock().await;
    let fleet = running_fleet(&pool, Updates::Down).await;
    let (robot_id, serial) = seed_robot(&pool).await;
    let id = seed_signal(&pool, &serial, robot_id, "not-a-release").await;

    // The fleet is down when the install fails: the failure stays owed.
    assert!(install_signal(&pool, id, &mut InstallWatch::default()).await);
    let (status, _, reported) = delivery(&pool, id).await;
    assert_eq!(status, "failed");
    assert!(!reported, "an unreachable fleet did not hear the failure");
    assert!(!report_outcome(&pool, id).await);
    assert!(
        !delivery(&pool, id).await.2,
        "still owed while the fleet is down"
    );

    // The fleet comes back: one worker step sends what it missed.
    fleet.updates(Updates::Holds);
    report_unreported(&pool).await;
    assert!(
        delivery(&pool, id).await.2,
        "the fleet answered for the failure"
    );
    let heard = heard_for(&fleet, &robot_id.to_string());
    assert_eq!(heard.len(), 1, "{heard:?}");
    assert!(
        heard[0].starts_with(&format!("settled {robot_id} not-a-release FAILED ")),
        "{heard:?}"
    );

    // No fleet at all is not an answer either.
    stop_suite_fleets(&pool).await;
    sqlx::query("UPDATE sw_update_signals SET fleet_reported_at = NULL WHERE id = $1")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    report_outcome(&pool, id).await;
    // Other suites may have a fleet running; only with none is the row sure to stay owed.
    let running: i64 =
        sqlx::query_scalar("SELECT count(*) FROM solutions WHERE state LIKE 'Running%'")
            .fetch_one(&pool)
            .await
            .unwrap();
    if running == 0 {
        assert!(
            !delivery(&pool, id).await.2,
            "with no fleet the outcome stays owed"
        );
    }
}

#[tokio::test]
async fn install_again_puts_a_failed_update_back_and_installs_it() {
    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let pool = fx.pool.clone();
    let _turn = FLEET.lock().await;
    let fleet = running_fleet(&pool, Updates::Holds).await;
    let (agent, address) = spawn_agent().await;
    agent.installs(Installs::Fails);
    let (robot_id, serial, release) = robot_on_agent(&pool, &address).await;
    let id = seed_signal(&pool, &serial, robot_id, &release).await;
    let mut watch = InstallWatch::default();
    assert!(install_signal(&pool, id, &mut watch).await);
    assert_eq!(delivery(&pool, id).await.0, "failed");

    // A Manager runs the line but does not install on hosts.
    let manager = role_token(&fx, "manager", "Manager").await;
    let (status, body) = act(&fx, &manager, id, "retry").await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(
        delivery(&pool, id).await.0,
        "failed",
        "a refused retry changes nothing"
    );

    let admin = role_token(&fx, "admin", "Administrator").await;
    let (status, body) = act(&fx, &admin, id, "retry").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], json!("pending"), "{body}");
    assert_eq!(body["failure_reason"], json!(null), "{body}");
    assert_eq!(body["completed_at"], json!(null), "{body}");
    assert_eq!(body["fleet_reported_at"], json!(null), "{body}");
    assert_eq!(body["release_version"], json!("2.0.0"), "{body}");

    // Only a failed update is installed again.
    let (status, body) = act(&fx, &admin, id, "retry").await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");

    // The worker picks it up again; this time the agent installs it.
    agent.installs(Installs::Completes);
    assert!(
        install_signal(&pool, id, &mut watch).await,
        "the pending row is claimed again"
    );
    let (status, reason, reported) = delivery(&pool, id).await;
    assert_eq!(status, "installed");
    assert_eq!(reason, None);
    assert!(reported, "the fleet answered for the install");
    let heard = heard_for(&fleet, &robot_id.to_string());
    assert_eq!(heard.len(), 2, "{heard:?}");
    assert!(heard[0].starts_with(&format!("settled {robot_id} {release} FAILED ")));
    assert_eq!(heard[1], format!("installed {robot_id} {release}"));

    // The history shows it, newest first, to every role.
    let operator = role_token(&fx, "operator", "Operator").await;
    let reply = request(
        &fx.app,
        "GET",
        &format!("/api/v1/sw-update-signals?filter[robot_instance_id]={robot_id}"),
        None,
        Opts {
            token: Some(&operator),
            ..Opts::default()
        },
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["total"], json!(1), "{}", reply.body);
    let row = &reply.body["items"][0];
    assert_eq!(row["id"], json!(id.to_string()));
    assert_eq!(row["status"], json!("installed"));
    assert!(row["package_name"].is_string(), "{row}");
    assert!(row["fleet_reported_at"].is_string(), "{row}");
    stop_suite_fleets(&pool).await;
}

#[tokio::test]
async fn cancelling_tells_the_fleet_and_spares_an_install_in_progress() {
    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let pool = fx.pool.clone();
    let _turn = FLEET.lock().await;
    let fleet = running_fleet(&pool, Updates::Holds).await;
    let (robot_id, serial) = seed_robot(&pool).await;
    let manager = role_token(&fx, "manager", "Manager").await;
    let admin = role_token(&fx, "admin", "Administrator").await;

    // A waiting update is cancelled: closed, and the fleet hears CANCELLED.
    let waiting = seed_signal(&pool, &serial, robot_id, "rel-waiting").await;
    let (status, _) = act(&fx, &manager, waiting, "cancel").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, body) = act(&fx, &admin, waiting, "cancel").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], json!("cancelled"), "{body}");
    assert!(body["completed_at"].is_string(), "{body}");
    assert_eq!(
        body["fleet_reported_at"],
        json!(null),
        "owed until the worker sends it"
    );
    assert!(report_outcome(&pool, waiting).await, "the worker sends it");
    assert_eq!(
        heard_for(&fleet, &robot_id.to_string()),
        vec![format!("settled {robot_id} rel-waiting CANCELLED ")]
    );
    let (status, _) = act(&fx, &admin, waiting, "cancel").await;
    assert_eq!(status, StatusCode::CONFLICT, "a cancelled update is closed");
    let (status, _) = act(&fx, &admin, waiting, "retry").await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "a cancelled update is not installed again"
    );

    // A failed update can be cancelled too.
    let failed = seed_signal(&pool, &serial, robot_id, "not-a-release").await;
    assert!(install_signal(&pool, failed, &mut InstallWatch::default()).await);
    let (status, body) = act(&fx, &admin, failed, "cancel").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(delivery(&pool, failed).await.0, "cancelled");

    // An install in progress is neither cancelled nor started again.
    let installing = seed_signal(&pool, &serial, robot_id, "rel-installing").await;
    sqlx::query(
        "UPDATE sw_update_signals SET status = 'installing', attempted_at = now() WHERE id = $1",
    )
    .bind(installing)
    .execute(&pool)
    .await
    .unwrap();
    let (status, body) = act(&fx, &admin, installing, "cancel").await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    let (status, _) = act(&fx, &admin, installing, "retry").await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(delivery(&pool, installing).await.0, "installing");

    // An unknown update is 404, after the gate.
    let (status, _) = act(&fx, &admin, Uuid::new_v4(), "cancel").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    stop_suite_fleets(&pool).await;
}

/// Gives a seeded signal the fleet's hold ticket.
async fn set_ticket(pool: &PgPool, id: Uuid, ticket: Uuid) {
    sqlx::query("UPDATE sw_update_signals SET hold_ticket = $2 WHERE id = $1")
        .bind(id)
        .bind(ticket)
        .execute(pool)
        .await
        .expect("set the hold ticket");
}

/// Every outcome names the fleet's hold it ends: the row's ticket rides in the
/// envelope's `correlation_id`.
#[tokio::test]
async fn an_outcome_carries_the_hold_ticket_it_ends() {
    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let pool = fx.pool.clone();
    let _turn = FLEET.lock().await;
    let fleet = running_fleet(&pool, Updates::Holds).await;
    let (robot_id, serial) = seed_robot(&pool).await;

    // A failed install, told at once.
    let failed_ticket = Uuid::new_v4();
    let failed = seed_signal(&pool, &serial, robot_id, "not-a-release").await;
    set_ticket(&pool, failed, failed_ticket).await;
    assert!(install_signal(&pool, failed, &mut InstallWatch::default()).await);
    assert!(delivery(&pool, failed).await.2, "the fleet answered");

    // A cancelled update, sent by the worker.
    let cancelled_ticket = Uuid::new_v4();
    let cancelled = seed_signal(&pool, &serial, robot_id, "rel-cancelled").await;
    set_ticket(&pool, cancelled, cancelled_ticket).await;
    sqlx::query(
        "UPDATE sw_update_signals SET status = 'cancelled', completed_at = now() WHERE id = $1",
    )
    .bind(cancelled)
    .execute(&pool)
    .await
    .unwrap();
    assert!(report_outcome(&pool, cancelled).await);

    assert_eq!(
        fleet.tickets_for(&robot_id.to_string()),
        vec![failed_ticket.to_string(), cancelled_ticket.to_string()],
        "{:?}",
        heard_for(&fleet, &robot_id.to_string())
    );
    stop_suite_fleets(&pool).await;
}

/// A solution being stopped waits for its fleet to let the robots go, so the
/// outcome that ends a hold reaches that fleet too.
#[tokio::test]
async fn a_stopping_solutions_fleet_hears_how_an_update_ended() {
    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let pool = fx.pool.clone();
    let _turn = FLEET.lock().await;
    let fleet = running_fleet(&pool, Updates::Holds).await;
    sqlx::query(
        "UPDATE solutions SET state = 'Stopping' WHERE name LIKE $1 AND state LIKE 'Running%'",
    )
    .bind(format!("t-{}-%", common::SUITE))
    .execute(&pool)
    .await
    .expect("ask the solution to stop");
    let (agent, address) = spawn_agent().await;
    agent.installs(Installs::Completes);
    let (robot_id, serial, release) = robot_on_agent(&pool, &address).await;
    let id = seed_signal(&pool, &serial, robot_id, &release).await;

    assert!(install_signal(&pool, id, &mut InstallWatch::default()).await);

    assert_eq!(
        delivery(&pool, id).await,
        ("installed".to_owned(), None, true)
    );
    assert_eq!(
        heard_for(&fleet, &robot_id.to_string()),
        vec![format!("installed {robot_id} {release}")]
    );
    stop_suite_fleets(&pool).await;
}

/// An install is asked after where it was sent. The robot's software tied to
/// another host agent meanwhile, one that already runs the release, ends
/// nothing: the first agent may still be at it.
#[tokio::test]
async fn an_install_is_asked_after_at_the_agent_it_was_sent_to() {
    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let pool = fx.pool.clone();
    let _turn = FLEET.lock().await;
    let fleet = running_fleet(&pool, Updates::Holds).await;
    let (first, address) = spawn_agent().await;
    first.installs(Installs::BreaksOff);
    let (robot_id, serial, release) = robot_on_agent(&pool, &address).await;
    first.reports(&pool, robot_id, "an install").await;
    let id = seed_signal(&pool, &serial, robot_id, &release).await;
    let mut watch = InstallWatch::default();
    assert!(install_signal(&pool, id, &mut watch).await);
    assert_eq!(delivery(&pool, id).await.0, "installing");

    // The robot's software moves to an install that another agent manages.
    let (second, elsewhere) = spawn_agent().await;
    let other: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_instances
            (artifact_id, host_name, host_address, host_kind, agent_id, state)
         SELECT artifact_id, $2, $3, 'Robot', $4, 'Running'
           FROM sw_instances WHERE robot_instance_id = $1
         RETURNING id",
    )
    .bind(robot_id)
    .bind(name("host"))
    .bind(&elsewhere)
    .bind(name("agt"))
    .fetch_one(&pool)
    .await
    .expect("seed the second agent");
    sqlx::query(
        "UPDATE sw_instances SET robot_instance_id = CASE WHEN id = $2 THEN $1 END
          WHERE robot_instance_id = $1 OR id = $2",
    )
    .bind(robot_id)
    .bind(other)
    .execute(&pool)
    .await
    .expect("tie the robot to the second agent");
    second
        .reports_software(
            &pool,
            robot_id,
            "",
            "2.0.0",
            agent_pb::SoftwareState::SoftwareRunning,
        )
        .await;

    confirm_install(&pool, id, &mut watch).await;
    assert_eq!(delivery(&pool, id).await.0, "installing");
    assert!(heard_for(&fleet, &robot_id.to_string()).is_empty());

    first.finishes("2.0.0");
    confirm_install(&pool, id, &mut watch).await;
    assert_eq!(delivery(&pool, id).await.0, "installed");
    stop_suite_fleets(&pool).await;
}

/// A release id is a UUID in whatever form the order wrote it: what the install
/// takes, the question after it reads the same.
#[tokio::test]
async fn an_install_is_asked_after_whatever_form_its_release_id_has() {
    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let pool = fx.pool.clone();
    let _turn = FLEET.lock().await;
    stop_suite_fleets(&pool).await;
    let (agent, address) = spawn_agent().await;
    agent.installs(Installs::BreaksOff);
    let (robot_id, serial, release) = robot_on_agent(&pool, &address).await;
    agent.reports(&pool, robot_id, "an install").await;
    let unhyphenated = release.replace('-', "");
    let id = seed_signal(&pool, &serial, robot_id, &unhyphenated).await;
    let mut watch = InstallWatch::with_silent_limit(Duration::ZERO);
    assert!(install_signal(&pool, id, &mut watch).await);

    confirm_install(&pool, id, &mut watch).await;
    assert_eq!(outcome(&pool, id).await, ("installing".to_owned(), None));

    agent.finishes("2.0.0");
    confirm_install(&pool, id, &mut watch).await;
    assert_eq!(outcome(&pool, id).await, ("installed".to_owned(), None));
}

/// A solution whose fleet has no address keeps no other fleet from hearing how
/// an update ended. Where no fleet took it in, the outcome stays owed: the one
/// without an address may be the one that holds the robot.
#[tokio::test]
async fn a_fleet_without_an_address_keeps_no_other_from_an_outcome() {
    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let pool = fx.pool.clone();
    let _turn = FLEET.lock().await;
    let fleet = running_fleet(&pool, Updates::Holds).await;
    let unreachable = common::seed_sw_instance(&pool, "fleet").await;
    sqlx::query("UPDATE sw_instances SET service_url = NULL, host_address = NULL WHERE id = $1")
        .bind(unreachable)
        .execute(&pool)
        .await
        .expect("a fleet install with no address");
    sqlx::query(
        "INSERT INTO solutions (name, map_id, robot_assignments, state, fleet_sw_instance_id)
         SELECT $1, map_id, '[]', 'Stopping', $2 FROM solutions
          WHERE name LIKE $3 AND state LIKE 'Running%' LIMIT 1",
    )
    .bind(name("sol"))
    .bind(unreachable)
    .bind(format!("t-{}-%", common::SUITE))
    .execute(&pool)
    .await
    .expect("a stopping solution on it");
    let (robot_id, serial) = seed_robot(&pool).await;

    let taken = seed_signal(&pool, &serial, robot_id, "not-a-release").await;
    assert!(install_signal(&pool, taken, &mut InstallWatch::default()).await);
    assert_eq!(heard_for(&fleet, &robot_id.to_string()).len(), 1);
    assert!(delivery(&pool, taken).await.2, "the fleet took it in");

    fleet.updates(Updates::HoldsNothing);
    let not_taken = seed_signal(&pool, &serial, robot_id, "not-a-release").await;
    assert!(install_signal(&pool, not_taken, &mut InstallWatch::default()).await);
    assert_eq!(heard_for(&fleet, &robot_id.to_string()).len(), 2);
    assert!(!delivery(&pool, not_taken).await.2, "still owed");
    stop_suite_fleets(&pool).await;
}

/// A resend goes out as the row stands when its turn comes: one put back and
/// failed again while the resend waited on another row is not sent as it was.
#[tokio::test]
async fn a_resend_that_waited_sends_the_outcome_that_stands_now() {
    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let pool = fx.pool.clone();
    let _turn = FLEET.lock().await;
    let fleet = running_fleet(&pool, Updates::Mute).await;
    let owed = |reason: &'static str, settled: &'static str| {
        let pool = pool.clone();
        async move {
            let (robot_id, serial) = seed_robot(&pool).await;
            let id = seed_signal(&pool, &serial, robot_id, "rel-owed").await;
            sqlx::query(
                "UPDATE sw_update_signals SET status = 'failed', failure_reason = $2,
                        completed_at = $3::timestamptz WHERE id = $1",
            )
            .bind(id)
            .bind(reason)
            .bind(settled)
            .execute(&pool)
            .await
            .expect("an outcome owed");
            (id, robot_id)
        }
    };
    // Older than what any other suite owes, so the resend begins with them.
    let (_, _) = owed("ahead", "2000-01-01T00:00:00Z").await;
    let (id, robot_id) = owed("the first try", "2000-01-02T00:00:00Z").await;

    let resending = tokio::spawn({
        let pool = pool.clone();
        async move { report_unreported(&pool).await }
    });
    tokio::time::timeout(SYNC_DEADLINE * 6, fleet.outcome_entered())
        .await
        .expect("the row ahead reached the fleet");
    sqlx::query(
        "UPDATE sw_update_signals SET failure_reason = 'the second try', completed_at = now()
          WHERE id = $1",
    )
    .bind(id)
    .execute(&pool)
    .await
    .expect("installed again, failed again");
    fleet.updates(Updates::Holds);
    resending.await.expect("the resend ends");

    let heard = heard_for(&fleet, &robot_id.to_string());
    assert_eq!(heard.len(), 1, "{heard:?}");
    assert!(heard[0].contains("the second try"), "{heard:?}");
    assert!(delivery(&pool, id).await.2, "the fleet answered for it");
    stop_suite_fleets(&pool).await;
}

/// A restart before anything was sent leaves no agent to ask: the update fails
/// at once.
#[tokio::test]
async fn an_install_cut_off_before_it_was_sent_fails_at_once() {
    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let pool = fx.pool.clone();
    let _turn = FLEET.lock().await;
    stop_suite_fleets(&pool).await;
    let (_agent, address) = spawn_agent().await;
    let (robot_id, serial, release) = robot_on_agent(&pool, &address).await;
    let id = seed_signal(&pool, &serial, robot_id, &release).await;
    sqlx::query("UPDATE sw_update_signals SET status = 'installing' WHERE id = $1")
        .bind(id)
        .execute(&pool)
        .await
        .expect("claimed, not sent");

    confirm_install(&pool, id, &mut InstallWatch::default()).await;

    let (status, reason) = outcome(&pool, id).await;
    assert_eq!(status, "failed");
    let reason = reason.expect("reason");
    assert!(reason.contains("Solution restart"), "{reason}");
}

/// The agent's word that the install completed stands, whatever becomes of the
/// stream after it.
#[tokio::test]
async fn an_install_said_completed_is_installed_though_the_stream_breaks() {
    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let pool = fx.pool.clone();
    let _turn = FLEET.lock().await;
    stop_suite_fleets(&pool).await;
    let (agent, address) = spawn_agent().await;
    agent.installs(Installs::CompletesThenBreaks);
    let (robot_id, serial, release) = robot_on_agent(&pool, &address).await;
    let id = seed_signal(&pool, &serial, robot_id, &release).await;

    assert!(install_signal(&pool, id, &mut InstallWatch::default()).await);

    assert_eq!(outcome(&pool, id).await, ("installed".to_owned(), None));
}

/// A robot deleted before its first readiness arrived is held by a fleet no
/// person can answer through the update history, so Solution ends that hold
/// itself. No install can run on it: a robot with an unfinished update is not
/// deleted.
#[tokio::test]
async fn readiness_of_a_robot_no_longer_known_ends_its_hold() {
    use probe_proto::fleetsignal::RobotReadyForUpdateRequest;
    use probe_proto::fleetsignal::fleet_signal_service_server::FleetSignalService;

    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let pool = fx.pool.clone();
    let _turn = FLEET.lock().await;
    let fleet = running_fleet(&pool, Updates::Holds).await;
    let gone = Uuid::new_v4();
    let ticket = Uuid::new_v4();

    let answer = probe_solution_server::fleet_signal::FleetSignal::new(pool.clone())
        .robot_ready_for_update(Request::new(RobotReadyForUpdateRequest {
            envelope: Some(probe_proto::common::MessageEnvelope {
                correlation_id: ticket.to_string(),
                ..Default::default()
            }),
            robot_id: gone.to_string(),
            release_id: "rel-gone".to_owned(),
        }))
        .await
        .expect("answered")
        .into_inner();
    assert!(!answer.accepted);

    let told = async {
        while heard_for(&fleet, &gone.to_string()).is_empty() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(SYNC_DEADLINE, told)
        .await
        .expect("the fleet is told");
    assert_eq!(
        heard_for(&fleet, &gone.to_string()),
        vec![format!("settled {gone} rel-gone CANCELLED ")]
    );
    assert_eq!(
        fleet.tickets_for(&gone.to_string()),
        vec![ticket.to_string()]
    );
    stop_suite_fleets(&pool).await;
}
