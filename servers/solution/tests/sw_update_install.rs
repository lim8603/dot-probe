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

use probe_solution_server::sw_update_installer::{install_signal, reclaim_orphaned};
use sqlx::PgPool;
use uuid::Uuid;

mod common;
use common::{fixture, name};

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
