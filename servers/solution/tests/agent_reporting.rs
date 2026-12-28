//! Does a health frame actually reach the ledger?
//!
//! `apply_frame` updates the ledger with raw SQL, so a column that no longer
//! exists still compiles. A failed frame is swallowed by `report_health` as one
//! log line (not cutting the stream is right), so the screen only shows *"no
//! response"*. Only a run against a real database catches that drift.
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution_test
//! cargo test -p probe-solution-server --test agent_reporting
//! ```
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use probe_proto::agent as pb;
use probe_solution_server::agent_reporting::{apply_frame, fingerprint_is_stale, option_drift};

mod common;
use common::{Fixture, fixture, name};

/// One package, release and build. A frame finds this row by name and version.
async fn seed_artifact(fx: &Fixture, package: &str, version: &str) -> uuid::Uuid {
    let package_id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO sw_packages (name, target_device_type) VALUES ($1, 'server') RETURNING id",
    )
    .bind(package)
    .fetch_one(&fx.pool)
    .await
    .expect("seed package");

    let release_id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO sw_releases (package_id, version) VALUES ($1, $2) RETURNING id",
    )
    .bind(package_id)
    .bind(version)
    .fetch_one(&fx.pool)
    .await
    .expect("seed release");

    sqlx::query_scalar(
        "INSERT INTO sw_release_artifacts (release_id, os, package_hash, signature, storage_path)
         VALUES ($1, 'linux', $2, 'sig', '/dev/null') RETURNING id",
    )
    .bind(release_id)
    .bind(uuid::Uuid::new_v4().simple().to_string())
    .fetch_one(&fx.pool)
    .await
    .expect("seed artifact")
}

fn frame(agent_id: &str, host_name: &str, managed: Vec<pb::ManagedSoftware>) -> pb::HealthReport {
    pb::HealthReport {
        envelope: None,
        agent_id: agent_id.to_owned(),
        host_name: host_name.to_owned(),
        host: None,
        managed,
        agent_uptime_secs: 1,
    }
}

/// One frame leaves both **the contact** and **the state** on the ledger, for the
/// supervisor row and every install on that host.
#[tokio::test]
async fn a_frame_lands_on_the_agent_row_and_everything_it_supervises() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    let agent_pkg = name("probe-agent");
    let other_pkg = name("order-sim");
    let agent_artifact = seed_artifact(&fx, &agent_pkg, "1.0.0").await;
    let other_artifact = seed_artifact(&fx, &other_pkg, "2.3.4").await;

    let agent_key = format!("agent-{}", uuid::Uuid::new_v4().simple());
    let host = name("host");

    let agent_row: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO sw_instances (artifact_id, host_name, host_kind, agent_id)
         VALUES ($1, $2, 'Server', $3) RETURNING id",
    )
    .bind(agent_artifact)
    .bind(&host)
    .bind(&agent_key)
    .fetch_one(&fx.pool)
    .await
    .expect("seed agent row");

    let child: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO sw_instances (artifact_id, host_name, host_kind, agent_instance_id)
         VALUES ($1, $2, 'Server', $3) RETURNING id",
    )
    .bind(other_artifact)
    .bind(&host)
    .bind(agent_row)
    .fetch_one(&fx.pool)
    .await
    .expect("seed supervised row");

    let applied = apply_frame(
        &fx.pool,
        &frame(
            &agent_key,
            &host,
            vec![
                pb::ManagedSoftware {
                    package_name: agent_pkg.clone(),
                    version: "1.0.0".to_owned(),
                    state: pb::SoftwareState::SoftwareRunning as i32,
                    ..Default::default()
                },
                pb::ManagedSoftware {
                    package_name: other_pkg.clone(),
                    version: "2.3.4".to_owned(),
                    state: pb::SoftwareState::SoftwareStopped as i32,
                    ..Default::default()
                },
            ],
        ),
    )
    .await
    .expect("the frame applies");

    assert_eq!(applied, 2, "both rows were named");

    let rows: Vec<(uuid::Uuid, String, Option<chrono::DateTime<chrono::Utc>>)> = sqlx::query_as(
        "SELECT id, state, last_seen_at FROM sw_instances WHERE id = ANY($1) ORDER BY id",
    )
    .bind(vec![agent_row, child])
    .fetch_all(&fx.pool)
    .await
    .expect("read back");

    for (id, state, last_seen) in &rows {
        assert!(last_seen.is_some(), "the contact must be recorded: {id}");
        let expected = if *id == agent_row {
            "Running"
        } else {
            "Stopped"
        };
        assert_eq!(state, expected, "the state must be applied: {id}");
    }
}

/// A frame carries no spec, only **one hash**: comparing it with the ledger's
/// fingerprint tells *"the hardware changed meanwhile"* without a round trip.
///
/// **An empty value means "unknown", not "changed"**, on either side.
#[tokio::test]
async fn a_changed_revision_marks_the_stored_fingerprint_stale() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    let pkg = name("probe-agent");
    let artifact = seed_artifact(&fx, &pkg, "1.0.0").await;
    let agent_key = format!("agent-{}", uuid::Uuid::new_v4().simple());
    let host = name("host");

    sqlx::query(
        "INSERT INTO sw_instances (artifact_id, host_name, host_kind, agent_id,
                                   host_info, host_info_revision, host_info_seen_at)
         VALUES ($1, $2, 'Server', $3, '{}'::jsonb, 'aaaaaaaaaaaaaaaa', now())",
    )
    .bind(artifact)
    .bind(&host)
    .bind(&agent_key)
    .execute(&fx.pool)
    .await
    .expect("seed a fingerprinted agent row");

    assert!(
        !fingerprint_is_stale(&fx.pool, &agent_key, "aaaaaaaaaaaaaaaa")
            .await
            .expect("compare"),
        "the same revision is not stale"
    );

    assert!(
        fingerprint_is_stale(&fx.pool, &agent_key, "bbbbbbbbbbbbbbbb")
            .await
            .expect("compare"),
        "after a RAM upgrade the stored fingerprint no longer describes the machine"
    );

    assert!(
        !fingerprint_is_stale(&fx.pool, &agent_key, "")
            .await
            .expect("compare"),
        "a frame where the agent could not describe itself must not cast doubt on a sound cache"
    );

    // A host with an empty ledger side: never asked yet, not stale.
    let never_asked = format!("agent-{}", uuid::Uuid::new_v4().simple());
    sqlx::query(
        "INSERT INTO sw_instances (artifact_id, host_name, host_kind, agent_id)
         VALUES ($1, $2, 'Server', $3)",
    )
    .bind(artifact)
    .bind(name("host"))
    .bind(&never_asked)
    .execute(&fx.pool)
    .await
    .expect("seed an un-fingerprinted agent row");

    assert!(
        !fingerprint_is_stale(&fx.pool, &never_asked, "bbbbbbbbbbbbbbbb")
            .await
            .expect("compare"),
        "no fingerprint means \"never asked\", not \"stale\""
    );
}

/// **Matched by `agent_id`, not by name.** Whatever the ledger's host name is,
/// a matching key lands and a different key does not.
#[tokio::test]
async fn the_key_is_the_agent_id_not_the_host_name() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    let package = name("probe-agent");
    let artifact = seed_artifact(&fx, &package, "1.0.0").await;
    let agent_key = format!("agent-{}", uuid::Uuid::new_v4().simple());

    let row: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO sw_instances (artifact_id, host_name, agent_id)
         VALUES ($1, $2, $3) RETURNING id",
    )
    .bind(artifact)
    .bind(name("ledger-name"))
    .bind(&agent_key)
    .fetch_one(&fx.pool)
    .await
    .expect("seed");

    let managed = vec![pb::ManagedSoftware {
        package_name: package.clone(),
        version: "1.0.0".to_owned(),
        state: pb::SoftwareState::SoftwareRunning as i32,
        ..Default::default()
    }];

    // The frame's host name differs from the ledger's; it must land anyway.
    let applied = apply_frame(
        &fx.pool,
        &frame(&agent_key, "DESKTOP-A1B2C3D", managed.clone()),
    )
    .await
    .expect("applies");
    assert_eq!(applied, 1, "the key matches, so a new name still lands");

    // Positive control: the same name with a different key does not land.
    let applied = apply_frame(
        &fx.pool,
        &frame("agent-someone-else", "ledger-name", managed),
    )
    .await
    .expect("applies");
    assert_eq!(applied, 0, "another agent's key cannot touch this row");

    let state: String = sqlx::query_scalar("SELECT state FROM sw_instances WHERE id = $1")
        .bind(row)
        .fetch_one(&fx.pool)
        .await
        .expect("read back");
    assert_eq!(state, "Running");
}

/// A host agent with one supervised family released twice; returns
/// `(agent key, host, family, supervised row, artifact of 1.9.0, artifact of 2.0.0)`, the row on
/// 2.0.0.
async fn two_versions(
    fx: &Fixture,
) -> (String, String, String, uuid::Uuid, uuid::Uuid, uuid::Uuid) {
    let agent_artifact = seed_artifact(fx, &name("probe-agent"), "1.0.0").await;
    let family = name("fleet");
    let newer = seed_artifact(fx, &family, "2.0.0").await;
    let package_id: uuid::Uuid = sqlx::query_scalar(
        "SELECT r.package_id FROM sw_release_artifacts a JOIN sw_releases r ON r.id = a.release_id WHERE a.id = $1",
    )
    .bind(newer)
    .fetch_one(&fx.pool)
    .await
    .unwrap();
    let older_release: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO sw_releases (package_id, version) VALUES ($1, '1.9.0') RETURNING id",
    )
    .bind(package_id)
    .fetch_one(&fx.pool)
    .await
    .unwrap();
    let older: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO sw_release_artifacts (release_id, os, package_hash, signature, storage_path)
         VALUES ($1, 'linux', $2, 'sig', '/dev/null') RETURNING id",
    )
    .bind(older_release)
    .bind(uuid::Uuid::new_v4().simple().to_string())
    .fetch_one(&fx.pool)
    .await
    .unwrap();

    let agent_key = format!("agent-{}", uuid::Uuid::new_v4().simple());
    let host = name("host");
    let agent_row: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO sw_instances (artifact_id, host_name, host_kind, agent_id)
         VALUES ($1, $2, 'Server', $3) RETURNING id",
    )
    .bind(agent_artifact)
    .bind(&host)
    .bind(&agent_key)
    .fetch_one(&fx.pool)
    .await
    .unwrap();
    let row: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO sw_instances (artifact_id, host_name, host_kind, agent_instance_id)
         VALUES ($1, $2, 'Server', $3) RETURNING id",
    )
    .bind(newer)
    .bind(&host)
    .bind(agent_row)
    .fetch_one(&fx.pool)
    .await
    .unwrap();
    (agent_key, host, family, row, older, newer)
}

/// An agent that went back a version on its own reports the older version: the
/// row follows to that release's build instead of leaving the ledger on the version that no
/// longer runs. A crash loop is a state the ledger holds.
#[tokio::test]
async fn a_version_the_agent_moved_to_and_a_crash_loop_land_on_the_row() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let (agent_key, host, family, row, older, _) = two_versions(&fx).await;
    let report = |state: pb::SoftwareState| {
        frame(
            &agent_key,
            &host,
            vec![pb::ManagedSoftware {
                package_name: family.clone(),
                version: "1.9.0".to_owned(),
                state: state as i32,
                ..Default::default()
            }],
        )
    };

    apply_frame(&fx.pool, &report(pb::SoftwareState::SoftwareRunning))
        .await
        .unwrap();
    let (artifact, state): (uuid::Uuid, String) =
        sqlx::query_as("SELECT artifact_id, state FROM sw_instances WHERE id = $1")
            .bind(row)
            .fetch_one(&fx.pool)
            .await
            .unwrap();
    assert_eq!((artifact, state.as_str()), (older, "Running"));

    apply_frame(&fx.pool, &report(pb::SoftwareState::SoftwareCrashLoop))
        .await
        .unwrap();
    let state: String = sqlx::query_scalar("SELECT state FROM sw_instances WHERE id = $1")
        .bind(row)
        .fetch_one(&fx.pool)
        .await
        .unwrap();
    assert_eq!(state, "CrashLoop");
}

/// The ledger owns the restart option and the install's id; an agent holding another option,
/// or not this id, is found so they can be sent again. An agent reports its options on every
/// frame, so one it leaves out is drift too.
#[tokio::test]
async fn an_agent_holding_another_restart_option_is_a_drift() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let (agent_key, host, family, row, _, _) = two_versions(&fx).await;
    let holding_id = |policy: pb::RestartPolicy, id: String| {
        frame(
            &agent_key,
            &host,
            vec![pb::ManagedSoftware {
                package_name: family.clone(),
                version: "2.0.0".to_owned(),
                state: pb::SoftwareState::SoftwareRunning as i32,
                restart_policy: policy as i32,
                sw_instance_id: id,
                autostart: Some(pb::AutostartOptions::default()),
                ..Default::default()
            }],
        )
    };
    let holding = |policy: pb::RestartPolicy| holding_id(policy, row.to_string());

    assert_eq!(
        option_drift(&fx.pool, &holding(pb::RestartPolicy::RestartOff))
            .await
            .unwrap(),
        vec![(row, "on_failure".to_owned())]
    );
    assert!(
        option_drift(&fx.pool, &holding(pb::RestartPolicy::RestartOnFailure))
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        option_drift(&fx.pool, &holding(pb::RestartPolicy::Unspecified))
            .await
            .unwrap(),
        vec![(row, "on_failure".to_owned())],
        "an agent that states no restart option holds none"
    );
    assert_eq!(
        option_drift(
            &fx.pool,
            &holding_id(pb::RestartPolicy::RestartOnFailure, String::new())
        )
        .await
        .unwrap(),
        vec![(row, "on_failure".to_owned())],
        "an agent without the install's id"
    );
}

/// Software an approved agent runs that the ledger lacks gets its row under that agent: the
/// catalog build for the agent's OS, the agent's host, an inherited organization and the
/// option the agent runs with. A second frame adds nothing more, and software that is no
/// catalog build stays out.
#[tokio::test]
async fn software_an_approved_agent_runs_gets_its_row() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let (agent_key, host, _, _, _, _) = two_versions(&fx).await;
    let family = name("order-sim");
    let build = seed_artifact(&fx, &family, "3.1.0").await;
    let report = frame(
        &agent_key,
        &host,
        vec![
            pb::ManagedSoftware {
                package_name: family.clone(),
                version: "3.1.0".to_owned(),
                state: pb::SoftwareState::SoftwareRunning as i32,
                restart_policy: pb::RestartPolicy::RestartOff as i32,
                ..Default::default()
            },
            pb::ManagedSoftware {
                package_name: name("not-in-catalog"),
                version: "0.0.1".to_owned(),
                state: pb::SoftwareState::SoftwareRunning as i32,
                ..Default::default()
            },
        ],
    );

    apply_frame(&fx.pool, &report).await.unwrap();
    apply_frame(&fx.pool, &report).await.unwrap();

    let rows: Vec<(uuid::Uuid, String, String, String, bool)> = sqlx::query_as(
        "SELECT i.artifact_id, i.host_name, i.state, i.restart_policy,
                i.agent_instance_id = ag.id AND i.organization_id IS NULL
           FROM sw_instances i
           JOIN sw_instances ag ON ag.agent_id = $1
          WHERE i.agent_instance_id = ag.id AND i.artifact_id = $2",
    )
    .bind(&agent_key)
    .bind(build)
    .fetch_all(&fx.pool)
    .await
    .unwrap();
    assert_eq!(
        rows,
        vec![(
            build,
            host.clone(),
            "Running".to_owned(),
            "off".to_owned(),
            true
        )]
    );

    let outsiders: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM sw_instances i
           JOIN sw_instances ag ON ag.id = i.agent_instance_id
          WHERE ag.agent_id = $1",
    )
    .bind(&agent_key)
    .fetch_one(&fx.pool)
    .await
    .unwrap();
    assert_eq!(
        outsiders, 2,
        "the fleet row and the added one, nothing for the unknown family"
    );
}

/// A host no person approved adds nothing, however valid the build it reports.
#[tokio::test]
async fn an_unapproved_agent_adds_no_rows() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let family = name("order-sim");
    let build = seed_artifact(&fx, &family, "3.1.0").await;
    let stranger = format!("agent-{}", uuid::Uuid::new_v4().simple());
    apply_frame(
        &fx.pool,
        &frame(
            &stranger,
            &name("host"),
            vec![pb::ManagedSoftware {
                package_name: family,
                version: "3.1.0".to_owned(),
                state: pb::SoftwareState::SoftwareRunning as i32,
                ..Default::default()
            }],
        ),
    )
    .await
    .unwrap();
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM sw_instances WHERE artifact_id = $1")
        .bind(build)
        .fetch_one(&fx.pool)
        .await
        .unwrap();
    assert_eq!(rows, 0);
}

/// An agent holding other start options than the effective ones is a drift; one holding the
/// same, or reporting none (it predates them), is not. An install's override changes what is
/// effective.
#[tokio::test]
async fn an_agent_holding_other_start_options_is_a_drift() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let (agent_key, host, family, row, _, _) = two_versions(&fx).await;
    sqlx::query(
        "UPDATE sw_packages SET autostart_enabled = true, autostart_delay_secs = 5,
                autostart_order = 10
          WHERE name = $1",
    )
    .bind(&family)
    .execute(&fx.pool)
    .await
    .unwrap();
    let wide = pb::AutostartOptions {
        enabled: true,
        start_delay_secs: 5,
        start_order: 10,
        after_agent_restart: false,
        ask_first: false,
    };
    let holding = |autostart: Option<pb::AutostartOptions>| {
        frame(
            &agent_key,
            &host,
            vec![pb::ManagedSoftware {
                package_name: family.clone(),
                version: "2.0.0".to_owned(),
                state: pb::SoftwareState::SoftwareRunning as i32,
                restart_policy: pb::RestartPolicy::RestartOnFailure as i32,
                sw_instance_id: row.to_string(),
                autostart,
                ..Default::default()
            }],
        )
    };
    let pool = &fx.pool;
    let drift = |f: pb::HealthReport| async move { option_drift(pool, &f).await.unwrap() };

    assert!(drift(holding(Some(wide))).await.is_empty());
    assert_eq!(
        drift(holding(None)).await,
        vec![(row, "on_failure".to_owned())],
        "an agent that leaves the options out holds none"
    );
    assert_eq!(
        drift(holding(Some(pb::AutostartOptions::default()))).await,
        vec![(row, "on_failure".to_owned())]
    );

    sqlx::query("UPDATE sw_instances SET autostart_delay_secs = 30 WHERE id = $1")
        .bind(row)
        .execute(&fx.pool)
        .await
        .unwrap();
    assert_eq!(
        drift(holding(Some(wide))).await,
        vec![(row, "on_failure".to_owned())],
        "the install's override is what the agent must hold"
    );
    assert!(
        drift(holding(Some(pb::AutostartOptions {
            start_delay_secs: 30,
            ..wide
        })))
        .await
        .is_empty()
    );
}
