//! Resolution and state machine of the signal-to-install trigger.
//!
//! **What this suite can see is the state machine.** A real install that spawns an
//! agent and reaches `Alive` needs a robot-host agent process, so it is gated on
//! infrastructure. Everything before that (claiming the signal, **resolving**
//! robot serial + release into that robot's install, its host agent and the OS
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

use axum::http::StatusCode;
use probe_proto::agent as agent_pb;
use probe_proto::agent::agent_control_service_server::{
    AgentControlService, AgentControlServiceServer,
};
use probe_solution_server::fleet_client::SYNC_DEADLINE;
use probe_solution_server::sw_update_installer::{
    install_signal, reclaim_orphaned, report_outcome, report_unreported,
};
use serde_json::{Value, json};
use sqlx::PgPool;
use tonic::{Request, Response, Status};
use uuid::Uuid;

mod common;
use common::stand_in_fleet::{StandIn, Updates, spawn_fleet};
use common::{Opts, fixture, name, request, role_token};

/// Seeds one robot and returns `(instance_id, serial)`; a signal names the robot by serial.
async fn seed_robot(pool: &PgPool) -> (Uuid, String) {
    let model_id: Uuid = sqlx::query_scalar(
        "INSERT INTO robot_models (name, robot_type) VALUES ($1, 'amr') RETURNING id",
    )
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

/// Seeds one pending signal and returns its id.
async fn seed_signal(pool: &PgPool, serial: &str, robot_id: Uuid, release_id: &str) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO sw_update_signals (robot_serial, robot_instance_id, release_id)
         VALUES ($1, $2, $3) RETURNING id",
    )
    .bind(serial)
    .bind(robot_id)
    .bind(release_id)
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
    let ready = seed_signal(&pool, &serial, robot_id, &v2_release.to_string()).await;
    assert!(
        install_signal(&pool, ready).await,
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
    assert!(install_signal(&pool, not_running).await);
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
    assert!(install_signal(&pool, bad).await);
    let (status, reason) = outcome(&pool, bad).await;
    assert_eq!(status, "failed");
    assert!(reason.expect("reason").contains("not a valid release"));

    // 4. An unknown signal has nothing to claim.
    assert!(
        !install_signal(&pool, Uuid::new_v4()).await,
        "there is nothing to claim for an unknown id"
    );

    // 5. A signal already driven is not driven again (it is no longer pending).
    assert!(
        !install_signal(&pool, ready).await,
        "a signal already driven is not pending, so it is not claimed again"
    );
}

#[tokio::test]
async fn a_restart_closes_an_orphaned_install() {
    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let pool = fx.pool.clone();
    // The reclaim closes every `installing` row, so it waits for the tests that
    // hold one open.
    let _turn = FLEET.lock().await;

    // A signal that was driving an install just before the restart is a row left in
    // `installing`. The process driving it died, so it never moves again.
    let (robot_id, serial) = seed_robot(&pool).await;
    let orphan = seed_signal(&pool, &serial, robot_id, &Uuid::new_v4().to_string()).await;
    sqlx::query(
        "UPDATE sw_update_signals SET status = 'installing', attempted_at = now() WHERE id = $1",
    )
    .bind(orphan)
    .execute(&pool)
    .await
    .expect("mark the signal as mid-install");

    let closed = reclaim_orphaned(&pool).await.expect("reclaim runs");
    assert!(closed >= 1, "at least this suite's orphan is closed");

    let (status, reason) = outcome(&pool, orphan).await;
    assert_eq!(
        status, "failed",
        "an orphaned install is closed, not left hanging"
    );
    assert!(
        reason
            .expect("reason")
            .contains("interrupted by a Solution restart"),
        "the reason names the restart so an operator does not read it as a real install failure"
    );
}

// --- outcomes owed to the fleet, and a person's two ways out ------------------

/// Every running fleet hears every update outcome, so two tests with fleets up at
/// once would answer for each other's rows. The tests that run a fleet take turns.
static FLEET: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

type Progress<T> = Pin<Box<dyn tokio_stream::Stream<Item = Result<T, Status>> + Send>>;

/// A host agent that stages anything and installs it, or fails the install
/// while `fail` is set.
#[derive(Clone, Default)]
struct FakeAgent {
    fail: Arc<Mutex<bool>>,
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
        let state = if *self.fail.lock().unwrap() {
            agent_pb::InstallState::InstallFailed
        } else {
            agent_pb::InstallState::InstallCompleted
        };
        let frame = agent_pb::InstallProgress {
            state: state as i32,
            message: "post script exited 3, rolled back".to_owned(),
            ..Default::default()
        };
        Ok(Response::new(Box::pin(tokio_stream::iter(vec![Ok(frame)]))))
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
        Err(Status::unimplemented("fake"))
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
fn heard_for(fleet: &StandIn, serial: &str) -> Vec<String> {
    fleet
        .outcomes()
        .into_iter()
        .filter(|h| h.contains(&format!(" {serial} ")))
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
    *agent.fail.lock().unwrap() = true;
    let (robot_id, serial, release) = robot_on_agent(&pool, &address).await;
    let id = seed_signal(&pool, &serial, robot_id, &release).await;

    assert!(install_signal(&pool, id).await);

    let (status, reason, reported) = delivery(&pool, id).await;
    assert_eq!(status, "failed");
    let reason = reason.expect("a failure records why");
    assert!(reason.contains("rolled back"), "{reason}");
    assert!(
        reported,
        "the fleet answered, so the failure is no longer owed"
    );
    assert_eq!(
        heard_for(&fleet, &serial),
        vec![format!("settled {serial} {release} FAILED {reason}")],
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
                async move { install_signal(&pool, id).await }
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
    assert!(install_signal(&pool, id).await);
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
    let heard = heard_for(&fleet, &serial);
    assert_eq!(heard.len(), 1, "{heard:?}");
    assert!(
        heard[0].starts_with(&format!("settled {serial} not-a-release FAILED ")),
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
    *agent.fail.lock().unwrap() = true;
    let (robot_id, serial, release) = robot_on_agent(&pool, &address).await;
    let id = seed_signal(&pool, &serial, robot_id, &release).await;
    assert!(install_signal(&pool, id).await);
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
    *agent.fail.lock().unwrap() = false;
    assert!(
        install_signal(&pool, id).await,
        "the pending row is claimed again"
    );
    let (status, reason, reported) = delivery(&pool, id).await;
    assert_eq!(status, "installed");
    assert_eq!(reason, None);
    assert!(reported, "the fleet answered for the install");
    let heard = heard_for(&fleet, &serial);
    assert_eq!(heard.len(), 2, "{heard:?}");
    assert!(heard[0].starts_with(&format!("settled {serial} {release} FAILED ")));
    assert_eq!(heard[1], format!("installed {serial} {release}"));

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
        heard_for(&fleet, &serial),
        vec![format!("settled {serial} rel-waiting CANCELLED ")]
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
    assert!(install_signal(&pool, failed).await);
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

/// The migration that names a person's stop `cancelled` moves the rows recorded
/// under the old name, and the old name is no longer a status. Run in a
/// transaction over a schema that takes the old name (and the rows other tests
/// already wrote under the new one), then rolled back.
#[tokio::test]
async fn the_cancelled_migration_moves_rows_recorded_under_the_old_name() {
    use sqlx::Executor as _;

    let Some(fx) = fixture().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let pool = fx.pool.clone();
    let (robot_id, serial) = seed_robot(&pool).await;
    let mut tx = pool.begin().await.unwrap();
    tx.execute(
        "ALTER TABLE sw_update_signals DROP CONSTRAINT sw_update_signals_status;
         ALTER TABLE sw_update_signals ADD CONSTRAINT sw_update_signals_status
           CHECK (status IN ('pending', 'installing', 'installed', 'failed', 'abandoned',
                             'cancelled'));",
    )
    .await
    .unwrap();
    let old: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_update_signals (robot_serial, robot_instance_id, release_id, status, completed_at)
         VALUES ($1, $2, 'rel-old', 'abandoned', now()) RETURNING id",
    )
    .bind(&serial)
    .bind(robot_id)
    .fetch_one(&mut *tx)
    .await
    .unwrap();

    tx.execute(include_str!("../migrations/0098_sw_update_cancelled.sql"))
        .await
        .unwrap();

    let (status, owed): (String, bool) = sqlx::query_as(
        "SELECT status, fleet_reported_at IS NULL FROM sw_update_signals WHERE id = $1",
    )
    .bind(old)
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    assert_eq!(status, "cancelled");
    assert!(owed, "the outcome is still owed to the fleet");
    let refused = sqlx::query("UPDATE sw_update_signals SET status = 'abandoned' WHERE id = $1")
        .bind(old)
        .execute(&mut *tx)
        .await;
    assert!(refused.is_err(), "the old name is no longer a status");
    tx.rollback().await.unwrap();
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
/// envelope's `correlation_id`, and a row signalled without one goes out without
/// one, for the fleet to match on robot and release.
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
    assert!(install_signal(&pool, failed).await);
    assert!(delivery(&pool, failed).await.2, "the fleet answered");

    // A row from a fleet without tickets.
    let legacy = seed_signal(&pool, &serial, robot_id, "not-a-release-either").await;
    assert!(install_signal(&pool, legacy).await);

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
        fleet.tickets_for(&serial),
        vec![
            failed_ticket.to_string(),
            String::new(),
            cancelled_ticket.to_string()
        ],
        "{:?}",
        heard_for(&fleet, &serial)
    );
    stop_suite_fleets(&pool).await;
}
