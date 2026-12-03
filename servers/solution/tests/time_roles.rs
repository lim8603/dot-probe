//! Each host told what to do for time, and "sync all" (ADR-080).
//!
//! Real agents with a recording time backend: nothing here touches this machine's clock
//! settings. One test on a database of its own: the server id rides every agent call from a
//! process-wide cache, and which host is the server's own is a single mark per database.
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution_test
//! cargo test -p probe-solution-server --test time_roles
//! ```
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::path::Path;
use std::sync::{Arc, Mutex};

use probe_agent_server::control::AgentControl;
use probe_agent_server::enrollment::{Enrollment, Owner};
use probe_agent_server::identity::AgentIdentity;
use probe_agent_server::supervise::{Registry, Supervisor};
use probe_agent_server::timesvc::{Backend, Role, Status, TimeError};
use probe_proto::agent::agent_control_service_server::AgentControlServiceServer;
use probe_solution_server::{enrollment, time_roles};
use sqlx::PgPool;
use uuid::Uuid;

mod common;

/// Records every role and resync instead of touching the OS, and reports itself
/// synchronised to what the last role named.
#[derive(Default)]
struct Recorder {
    roles: Mutex<Vec<Role>>,
    resyncs: Mutex<u32>,
}

impl Backend for Recorder {
    fn apply(&self, role: &Role) -> Result<(), TimeError> {
        self.roles.lock().unwrap().push(role.clone());
        Ok(())
    }
    fn resync(&self) -> Result<(), TimeError> {
        *self.resyncs.lock().unwrap() += 1;
        Ok(())
    }
    fn status(&self) -> Result<Status, TimeError> {
        let source = match self.roles.lock().unwrap().last() {
            Some(Role::Follow { server }) => server.clone(),
            Some(Role::Serve { upstream }) => upstream.first().cloned().unwrap_or_default(),
            None => String::new(),
        };
        Ok(Status {
            synced: true,
            source,
            stratum: Some(3),
            offset_ms: Some(0.5),
        })
    }
    fn settle_within(&self) -> std::time::Duration {
        std::time::Duration::ZERO
    }
}

struct Agent {
    id: String,
    address: String,
    enrollment: Arc<Enrollment>,
    time: Arc<Recorder>,
}

impl Agent {
    fn last_role(&self) -> Option<Role> {
        self.time.roles.lock().unwrap().last().cloned()
    }
}

async fn spawn_agent() -> Agent {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let id = Uuid::new_v4();
    let enrollment = Arc::new(Enrollment::in_memory());
    let time = Arc::new(Recorder::default());
    let registry = Registry::from_entries(Vec::new(), Path::new("test")).unwrap();
    let data_dir = std::env::temp_dir().join(format!("probe-time-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&data_dir).unwrap();
    let surface = AgentControl::new(
        AgentIdentity::new(id, "h".to_owned(), port),
        Supervisor::new(registry, &data_dir),
    )
    .with_enrollment(Arc::clone(&enrollment))
    .with_time_backend(Arc::clone(&time) as Arc<dyn Backend>);
    tokio::spawn(async move {
        let _ = tonic::transport::Server::builder()
            .add_service(AgentControlServiceServer::new(surface))
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
            .await;
    });
    Agent {
        id: id.to_string(),
        address: format!("127.0.0.1:{port}"),
        enrollment,
        time,
    }
}

async fn artifact(pool: &PgPool) -> Uuid {
    let package: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_packages (name, target_device_type) VALUES ('probe-agent', 'server') RETURNING id",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    let release: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_releases (package_id, version) VALUES ($1, '1.0.0') RETURNING id",
    )
    .bind(package)
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query_scalar(
        "INSERT INTO sw_release_artifacts (release_id, os, package_hash, signature, storage_path)
         VALUES ($1, 'linux', 'h', 'sig', '/dev/null') RETURNING id",
    )
    .bind(release)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// A ledger row for agent `agent_id` at `address`.
async fn row(pool: &PgPool, artifact: Uuid, name: &str, agent_id: &str, address: &str) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO sw_instances (artifact_id, host_name, host_kind, agent_id, host_address)
         VALUES ($1, $2, 'Server', $3, $4) RETURNING id",
    )
    .bind(artifact)
    .bind(name)
    .bind(agent_id)
    .bind(address)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn role_error(pool: &PgPool, id: Uuid) -> Option<String> {
    sqlx::query_scalar("SELECT time_role_error FROM sw_instances WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn role_error_code(pool: &PgPool, id: Uuid) -> Option<String> {
    sqlx::query_scalar("SELECT time_role_error_code FROM sw_instances WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

// One scenario on one database: the server id and the server-host mark are per database.
#[allow(clippy::too_many_lines)]
#[tokio::test]
async fn the_server_host_serves_the_others_follow_it_and_sync_all_reaches_every_kept_host() {
    let Some(db) = common::scratch_database().await else {
        return;
    };
    let pool = &db.pool;
    let (a, b) = (spawn_agent().await, spawn_agent().await);
    let art = artifact(pool).await;
    let ra = row(pool, art, "host-a", &a.id, &a.address).await;
    let rb = row(pool, art, "host-b", &b.id, &b.address).await;

    // Both enroll, both over loopback: one server host stands.
    enrollment::enroll_pending(pool).await.unwrap();
    let marked: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM sw_instances WHERE solution_host")
        .fetch_all(pool)
        .await
        .unwrap();
    assert_eq!(marked.len(), 1, "the server runs on one machine");
    let (server, server_row, other, other_row) = if marked[0] == ra {
        (&a, ra, &b, rb)
    } else {
        (&b, rb, &a, ra)
    };

    // The site NTP: the server's host follows it and serves.
    sqlx::query(
        "UPDATE solution_settings SET value = CASE key
             WHEN 'clock.source' THEN '\"ntp\"'::jsonb
             WHEN 'clock.ntp_servers' THEN '[\"ntp.site\"]'::jsonb END
          WHERE key IN ('clock.source', 'clock.ntp_servers')",
    )
    .execute(pool)
    .await
    .unwrap();
    time_roles::push_roles(pool, false).await.unwrap();
    assert_eq!(
        server.last_role(),
        Some(Role::Serve {
            upstream: vec!["ntp.site".to_owned()]
        })
    );
    // Known only by loopback, the server's host cannot be followed; said, not guessed.
    assert!(other.last_role().is_none());
    assert!(
        role_error(pool, other_row)
            .await
            .unwrap()
            .contains("127.0.0.1"),
        "the reason names the unreachable address"
    );
    assert_eq!(
        role_error_code(pool, other_row).await.as_deref(),
        Some("server_host_loopback")
    );

    // A server host on the site network: the others follow it and only it.
    sqlx::query("UPDATE sw_instances SET solution_host = false WHERE id = $1")
        .bind(server_row)
        .execute(pool)
        .await
        .unwrap();
    let site = row(
        pool,
        art,
        "host-site",
        &Uuid::new_v4().to_string(),
        "10.255.255.1:1",
    )
    .await;
    sqlx::query("UPDATE sw_instances SET solution_host = true, enrolled_at = now() WHERE id = $1")
        .bind(site)
        .execute(pool)
        .await
        .unwrap();
    time_roles::push_roles(pool, false).await.unwrap();
    assert_eq!(
        other.last_role(),
        Some(Role::Follow {
            server: "10.255.255.1".to_owned()
        })
    );
    assert_eq!(role_error(pool, other_row).await, None);
    assert_eq!(role_error_code(pool, other_row).await, None);

    // A role already taken is not sent again; site IT's clock is never touched.
    let sent = other.time.roles.lock().unwrap().len();
    time_roles::push_roles(pool, false).await.unwrap();
    assert_eq!(
        other.time.roles.lock().unwrap().len(),
        sent,
        "nothing changed, nothing sent"
    );
    sqlx::query("UPDATE sw_instances SET clock_management = 'site_it' WHERE id = $1")
        .bind(server_row)
        .execute(pool)
        .await
        .unwrap();
    let before = server.time.roles.lock().unwrap().len();

    // The services' own state lands on the rows.
    time_roles::read_states(pool).await.unwrap();
    let (synced, source): (Option<bool>, Option<String>) =
        sqlx::query_as("SELECT time_synced, time_source FROM sw_instances WHERE id = $1")
            .bind(other_row)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(
        (synced, source.as_deref()),
        (Some(true), Some("10.255.255.1"))
    );

    // Sync all: every kept host again and resynced; the unreachable one says why.
    let run = time_roles::sync_all(pool, None, None).await.unwrap();
    assert_eq!(
        server.time.roles.lock().unwrap().len(),
        before,
        "site IT untouched"
    );
    assert_eq!(*other.time.resyncs.lock().unwrap(), 1);
    let of = |id: Uuid| run.results.iter().find(|r| r.instance_id == id);
    assert!(of(other_row).unwrap().ok);
    assert_eq!(of(other_row).unwrap().offset_ms, Some(0.5));
    assert!(!of(site).unwrap().ok, "unreachable is a result, not a gap");
    assert_eq!(of(other_row).unwrap().reason_code, None);
    assert_eq!(
        of(site).unwrap().reason_code.as_deref(),
        Some("agent_unreachable")
    );
    assert!(of(server_row).is_none(), "site IT is not part of it");
    assert_eq!(
        time_roles::latest_run(pool).await.unwrap().unwrap().id,
        run.id
    );

    // A host taken by another server refuses this one's commands.
    other
        .enrollment
        .enroll(
            Owner {
                server_id: Uuid::new_v4().to_string(),
                server_name: "the other site".to_owned(),
            },
            true,
            None,
        )
        .unwrap();
    time_roles::push_roles(pool, true).await.unwrap();
    assert!(
        role_error(pool, other_row)
            .await
            .unwrap()
            .contains("the other site"),
        "the command was refused by the host"
    );
    assert_eq!(
        role_error_code(pool, other_row).await.as_deref(),
        Some("agent_owned_elsewhere")
    );
}
