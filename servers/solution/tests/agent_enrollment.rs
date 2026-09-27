//! Approval enrolls the host with this server (ADR-047 Amendment 2).
//!
//! **A real agent is served** — discovery and the control surface sharing one
//! enrollment, as the agent binary wires them. The scan targets `127.0.0.1`, so
//! the agent also sees the call come from its own host: that is the server's
//! machine (ADR-080).
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution_test
//! cargo test -p probe-solution-server --test agent_enrollment
//! ```
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::path::Path;
use std::sync::Arc;

use axum::http::StatusCode;
use probe_agent_server::control::AgentControl;
use probe_agent_server::enrollment::{Enrollment, Owner};
use probe_agent_server::identity::AgentIdentity;
use probe_agent_server::net::serve_discovery_enrolled;
use probe_agent_server::supervise::{Registry, Supervisor};
use probe_proto::agent::agent_control_service_server::AgentControlServiceServer;
use serde_json::json;
use uuid::Uuid;

mod common;
use common::{Fixture, fixture, name, send};

/// A round enrolls every pending row in the database, so two tests running rounds at
/// once would enroll each other's agents twice over. They take turns.
static ROUND: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

struct Agent {
    id: String,
    discovery_port: u16,
    control_address: String,
    enrollment: Arc<Enrollment>,
    host_name: String,
}

/// A real agent: UDP discovery and the control surface over one enrollment.
async fn spawn_agent() -> Agent {
    let control = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let control_port = control.local_addr().unwrap().port();
    let host_name = name("host");
    let agent_id = Uuid::new_v4();
    let identity = AgentIdentity::new(agent_id, host_name.clone(), control_port);
    let enrollment = Arc::new(Enrollment::in_memory());

    let registry = Registry::from_entries(Vec::new(), Path::new("test")).unwrap();
    let data_dir = std::env::temp_dir().join(format!("probe-enroll-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&data_dir).unwrap();
    let surface = AgentControl::new(identity.clone(), Supervisor::new(registry, &data_dir))
        .with_enrollment(Arc::clone(&enrollment));
    tokio::spawn(async move {
        let _ = tonic::transport::Server::builder()
            .add_service(AgentControlServiceServer::new(surface))
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(control))
            .await;
    });

    let socket = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let discovery_port = socket.local_addr().unwrap().port();
    let shared = Arc::clone(&enrollment);
    tokio::spawn(async move {
        let _ = serve_discovery_enrolled(socket, identity, shared).await;
    });

    Agent {
        id: agent_id.to_string(),
        discovery_port,
        control_address: format!("127.0.0.1:{control_port}"),
        enrollment,
        host_name,
    }
}

async fn candidate(fx: &Fixture, agent: &Agent) -> serde_json::Value {
    let (status, body) = send(
        &fx.app,
        "POST",
        "/api/v1/agent-discovery/scan",
        Some(json!({ "targets": ["127.0.0.1"], "window_ms": 400,
                     "port": agent.discovery_port, "mdns": false })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "scan: {body}");
    body.as_array()
        .unwrap()
        .iter()
        .find(|c| c["host_name"] == agent.host_name.as_str())
        .cloned()
        .unwrap_or_else(|| panic!("the agent did not answer: {body}"))
}

/// A release with a build for this OS, which approval picks from.
async fn seed_release(fx: &Fixture) -> Uuid {
    let package_id: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_packages (name, target_device_type) VALUES ($1, 'server') RETURNING id",
    )
    .bind(name("agent-rel"))
    .fetch_one(&fx.pool)
    .await
    .unwrap();
    let release_id: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_releases (package_id, version) VALUES ($1, '1.0.0') RETURNING id",
    )
    .bind(package_id)
    .fetch_one(&fx.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO sw_release_artifacts (release_id, os, package_hash, signature, storage_path)
         VALUES ($1, $2, $3, 'sig', '/dev/null')",
    )
    .bind(release_id)
    .bind(std::env::consts::OS)
    .bind(Uuid::new_v4().simple().to_string())
    .execute(&fx.pool)
    .await
    .unwrap();
    release_id
}

async fn approve(fx: &Fixture, agent_id: &str, take_over: bool) -> (StatusCode, serde_json::Value) {
    let release_id = seed_release(fx).await;
    send(
        &fx.app,
        "POST",
        &format!("/api/v1/agent-discovery/candidates/{agent_id}/approve"),
        Some(json!({ "release_id": release_id, "host_kind": "Server", "take_over": take_over })),
    )
    .await
}

async fn server_id(fx: &Fixture) -> String {
    probe_solution_server::entities::settings::server_identity(&fx.pool)
        .await
        .unwrap()
        .0
}

/// `(enrolled, held by)`. Which row is the server's own host is asserted in `time_roles.rs`
/// on a database of its own: here every agent is on loopback and they would take the mark from
/// each other.
async fn enrollment_row(fx: &Fixture, agent_id: &str) -> (bool, Option<String>) {
    sqlx::query_as(
        "SELECT enrolled_at IS NOT NULL, held_by_server
           FROM sw_instances WHERE agent_id = $1",
    )
    .bind(agent_id)
    .fetch_one(&fx.pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn approval_enrolls_the_host_and_the_next_scan_shows_whose_it_is() {
    let Some(fx) = fixture().await else { return };
    let agent = spawn_agent().await;
    let found = candidate(&fx, &agent).await;
    assert!(found["owner_server_id"].is_null(), "nobody's yet: {found}");
    let agent_id = found["agent_id"].as_str().unwrap().to_owned();

    let (status, body) = approve(&fx, &agent_id, false).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");

    let ours = server_id(&fx).await;
    assert_eq!(
        agent.enrollment.owner().map(|o| o.server_id),
        Some(ours.clone())
    );
    assert_eq!(enrollment_row(&fx, &agent_id).await, (true, None),);
    let token: Option<String> =
        sqlx::query_scalar("SELECT agent_owner_token FROM sw_instances WHERE agent_id = $1")
            .bind(&agent_id)
            .fetch_one(&fx.pool)
            .await
            .unwrap();
    assert!(
        token.is_some_and(|t| !t.is_empty()),
        "the server keeps the token the agent handed it"
    );

    let again = candidate(&fx, &agent).await;
    assert_eq!(again["owner_server_id"], ours.as_str());
    assert_eq!(again["owned_elsewhere"], false);
}

#[tokio::test]
async fn a_host_another_server_holds_is_refused_until_the_approver_takes_it_over() {
    let Some(fx) = fixture().await else { return };
    let agent = spawn_agent().await;
    agent
        .enrollment
        .enroll(
            Owner {
                server_id: Uuid::new_v4().to_string(),
                server_name: "the other site".to_owned(),
            },
            false,
            None,
        )
        .unwrap();

    let found = candidate(&fx, &agent).await;
    assert_eq!(found["owned_elsewhere"], true, "{found}");
    assert_eq!(found["owner_server_name"], "the other site");
    let agent_id = found["agent_id"].as_str().unwrap().to_owned();

    let (status, body) = approve(&fx, &agent_id, false).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body.to_string().contains("the other site"), "{body}");
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM sw_instances WHERE agent_id = $1")
        .bind(&agent_id)
        .fetch_one(&fx.pool)
        .await
        .unwrap();
    assert_eq!(rows, 0, "a refused approval writes nothing");

    let (status, body) = approve(&fx, &agent_id, true).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(
        agent.enrollment.owner().map(|o| o.server_id),
        Some(server_id(&fx).await)
    );
}

/// The agent hands its token once. An approval refused after enrolling would leave the host
/// enrolled here with no row holding the token, and every later approval refused.
#[tokio::test]
async fn an_approval_that_fails_its_checks_leaves_the_agent_untouched() {
    let Some(fx) = fixture().await else { return };
    let agent = spawn_agent().await;
    let other = Owner {
        server_id: Uuid::new_v4().to_string(),
        server_name: "the other site".to_owned(),
    };
    agent.enrollment.enroll(other.clone(), false, None).unwrap();
    let agent_id = candidate(&fx, &agent).await["agent_id"]
        .as_str()
        .unwrap()
        .to_owned();

    // A release with no build for this OS, then a kind that disagrees with its binding.
    let no_build: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_releases (package_id, version)
         SELECT package_id, '9.9.9' FROM sw_releases WHERE id = $1 RETURNING id",
    )
    .bind(seed_release(&fx).await)
    .fetch_one(&fx.pool)
    .await
    .unwrap();
    for body in [
        json!({ "release_id": no_build, "host_kind": "Server", "take_over": true }),
        json!({ "release_id": seed_release(&fx).await, "host_kind": "Server",
                "robot_instance_id": Uuid::new_v4(), "take_over": true }),
    ] {
        let (status, reply) = send(
            &fx.app,
            "POST",
            &format!("/api/v1/agent-discovery/candidates/{agent_id}/approve"),
            Some(body),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{reply}");
        assert_eq!(
            agent.enrollment.owner(),
            Some(other.clone()),
            "a refused take-over leaves the host with its server"
        );
    }

    let (status, body) = approve(&fx, &agent_id, true).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(
        agent.enrollment.owner().map(|o| o.server_id),
        Some(server_id(&fx).await)
    );
    let token: Option<String> =
        sqlx::query_scalar("SELECT agent_owner_token FROM sw_instances WHERE agent_id = $1")
            .bind(&agent_id)
            .fetch_one(&fx.pool)
            .await
            .unwrap();
    assert!(token.is_some_and(|t| !t.is_empty()));
}

#[tokio::test]
async fn a_row_approved_before_enrollment_is_enrolled_on_the_next_round_and_let_go_on_delete() {
    let Some(fx) = fixture().await else { return };
    let agent = spawn_agent().await;
    let release_id = seed_release(&fx).await;
    let artifact_id: Uuid =
        sqlx::query_scalar("SELECT id FROM sw_release_artifacts WHERE release_id = $1")
            .bind(release_id)
            .fetch_one(&fx.pool)
            .await
            .unwrap();
    let agent_id = agent.id.clone();
    let row: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_instances (artifact_id, host_name, host_kind, agent_id, host_address)
         VALUES ($1, $2, 'Server', $3, $4) RETURNING id",
    )
    .bind(artifact_id)
    .bind(&agent.host_name)
    .bind(&agent_id)
    .bind(&agent.control_address)
    .fetch_one(&fx.pool)
    .await
    .unwrap();

    let round = ROUND.lock().await;
    probe_solution_server::enrollment::enroll_pending(&fx.pool)
        .await
        .unwrap();
    drop(round);
    assert_eq!(enrollment_row(&fx, &agent_id).await, (true, None));
    assert!(agent.enrollment.owner().is_some());

    let (status, body) = send(
        &fx.app,
        "DELETE",
        &format!("/api/v1/sw-instances/{row}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    for _ in 0..50 {
        if agent.enrollment.owner().is_none() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("deleting the row did not let the host go");
}

/// A row whose address another agent answers on now (a new DHCP lease, a reused port)
/// enrolls nobody: the agent there is not the one approved.
#[tokio::test]
async fn a_round_does_not_enroll_another_agent_at_a_rows_address() {
    let Some(fx) = fixture().await else { return };
    let agent = spawn_agent().await;
    let release_id = seed_release(&fx).await;
    let artifact_id: Uuid =
        sqlx::query_scalar("SELECT id FROM sw_release_artifacts WHERE release_id = $1")
            .bind(release_id)
            .fetch_one(&fx.pool)
            .await
            .unwrap();
    let gone = Uuid::new_v4().to_string();
    sqlx::query(
        "INSERT INTO sw_instances (artifact_id, host_name, host_kind, agent_id, host_address)
         VALUES ($1, $2, 'Server', $3, $4)",
    )
    .bind(artifact_id)
    .bind(name("gone-host"))
    .bind(&gone)
    .bind(&agent.control_address)
    .execute(&fx.pool)
    .await
    .unwrap();

    let round = ROUND.lock().await;
    probe_solution_server::enrollment::enroll_pending(&fx.pool)
        .await
        .unwrap();
    drop(round);
    assert_eq!(enrollment_row(&fx, &gone).await, (false, None));
    assert!(
        agent.enrollment.owner().is_none(),
        "the agent now at that address is nobody's"
    );
}
