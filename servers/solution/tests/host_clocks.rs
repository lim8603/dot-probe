//! Agent host clocks against this server's.
//!
//! **A real agent is served.** Solution reads its clock over the control surface,
//! stores the reading and judges it against the tolerance setting. The agent
//! shares this machine's clock, so its offset is near zero and the level is
//! `ok`; the warning path is reached by narrowing the tolerance, not by faking
//! a clock.
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution_test
//! cargo test -p probe-solution-server --test host_clocks
//! ```
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::path::Path;

use probe_agent_server::control::AgentControl;
use probe_agent_server::identity::AgentIdentity;
use probe_agent_server::supervise::{Registry, Supervisor};
use probe_proto::agent::agent_control_service_server::AgentControlServiceServer;
use probe_solution_server::clock_watch::{self, Reading};
use uuid::Uuid;

mod common;
use common::{Fixture, fixture, name};

/// Serves a real agent control surface on a free port and returns `host:port`.
async fn spawn_agent() -> String {
    let registry = Registry::from_entries(Vec::new(), Path::new("test")).expect("registry");
    let identity = AgentIdentity::new(Uuid::new_v4(), name("host"), 0);
    let data_dir = std::env::temp_dir().join(format!("probe-clock-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&data_dir).expect("data dir");
    let agent = AgentControl::new(identity, Supervisor::new(registry, &data_dir));

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind agent surface");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        let _ = tonic::transport::Server::builder()
            .add_service(AgentControlServiceServer::new(agent))
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
            .await;
    });
    addr.to_string()
}

/// One approved agent row reachable at `address`; returns its id.
async fn seed_agent(fx: &Fixture, address: &str) -> Uuid {
    let package_id: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_packages (name, target_device_type) VALUES ($1, 'server') RETURNING id",
    )
    .bind(name("probe-agent"))
    .fetch_one(&fx.pool)
    .await
    .expect("seed package");
    let release_id: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_releases (package_id, version) VALUES ($1, '1.0.0') RETURNING id",
    )
    .bind(package_id)
    .fetch_one(&fx.pool)
    .await
    .expect("seed release");
    let artifact_id: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_release_artifacts (release_id, os, package_hash, signature, storage_path)
         VALUES ($1, 'linux', $2, 'sig', '/dev/null') RETURNING id",
    )
    .bind(release_id)
    .bind(Uuid::new_v4().simple().to_string())
    .fetch_one(&fx.pool)
    .await
    .expect("seed artifact");
    sqlx::query_scalar(
        "INSERT INTO sw_instances (artifact_id, host_name, host_kind, agent_id, host_address)
         VALUES ($1, $2, 'Server', $3, $4) RETURNING id",
    )
    .bind(artifact_id)
    .bind(name("host"))
    .bind(name("agent"))
    .bind(address)
    .fetch_one(&fx.pool)
    .await
    .expect("seed agent row")
}

async fn stored(fx: &Fixture, id: Uuid) -> Option<(f64, f64, String)> {
    sqlx::query_as(
        "SELECT offset_ms, rtt_ms, level FROM host_clock_readings WHERE instance_id = $1",
    )
    .bind(id)
    .fetch_optional(&fx.pool)
    .await
    .expect("read reading")
}

#[tokio::test]
async fn a_real_agent_is_read_and_its_reading_lands_on_the_ledger() {
    let Some(fx) = fixture().await else { return };
    let address = spawn_agent().await;

    let reading = clock_watch::read_host(&address)
        .await
        .expect("the agent answers");
    assert!(
        reading.offset_ms.abs() < 500.0,
        "same machine, same clock: {reading:?}"
    );
    assert!(reading.rtt_ms >= 0.0, "{reading:?}");

    let id = seed_agent(&fx, &address).await;
    let answered = clock_watch::measure_all(&fx.pool).await.expect("measure");
    assert!(answered >= 1, "our agent answered");
    let (offset, _, level) = stored(&fx, id).await.expect("a row for our agent");
    assert!(offset.abs() < 500.0, "{offset}");
    assert_eq!(level, "ok");

    let (status, body) = common::send(&fx.app, "GET", "/api/v1/host-clocks", None).await;
    assert_eq!(status, 200, "{body}");
    let row = body["hosts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|h| h["instance_id"] == id.to_string())
        .expect("our host in the list");
    assert_eq!(row["level"], "ok");
    assert!(body["warn_ms"].as_u64().is_some() && body["error_ms"].as_u64().is_some());
}

#[tokio::test]
async fn a_host_that_does_not_answer_keeps_no_new_reading() {
    let Some(fx) = fixture().await else { return };
    // A privileged port no test can listen on. A port bound and dropped is not
    // dead: a parallel test's agent can take it and answer.
    let dead = "127.0.0.1:1";
    assert_eq!(clock_watch::read_host(dead).await, None);

    let id = seed_agent(&fx, dead).await;
    clock_watch::measure_all(&fx.pool).await.expect("measure");
    assert_eq!(stored(&fx, id).await, None, "no reading is invented");
}

#[tokio::test]
async fn the_level_since_moves_only_when_the_level_changes() {
    let Some(fx) = fixture().await else { return };
    let id = seed_agent(&fx, "127.0.0.1:1").await;
    let r = |offset_ms| Reading {
        offset_ms,
        rtt_ms: 1.0,
    };
    let since = |fx: &Fixture| {
        let pool = fx.pool.clone();
        async move {
            sqlx::query_scalar::<_, chrono::DateTime<chrono::Utc>>(
                "SELECT level_since FROM host_clock_readings WHERE instance_id = $1",
            )
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };

    assert_eq!(
        clock_watch::record(&fx.pool, id, r(10.0), "ok")
            .await
            .unwrap(),
        None,
        "the first reading has nothing before it"
    );
    let first = since(&fx).await;
    assert_eq!(
        clock_watch::record(&fx.pool, id, r(20.0), "ok")
            .await
            .unwrap(),
        Some("ok".to_owned())
    );
    assert_eq!(since(&fx).await, first, "same level, same since");
    assert_eq!(
        clock_watch::record(&fx.pool, id, r(1500.0), "warn")
            .await
            .unwrap(),
        Some("ok".to_owned())
    );
    assert!(since(&fx).await >= first);
    assert_eq!(
        stored(&fx, id).await,
        Some((1500.0, 1.0, "warn".to_owned()))
    );
}

#[tokio::test]
async fn who_keeps_a_host_clock_is_set_per_host_and_the_source_is_a_setting() {
    let Some(fx) = fixture().await else { return };
    let id = seed_agent(&fx, "127.0.0.1:1").await;
    clock_watch::record(
        &fx.pool,
        id,
        Reading {
            offset_ms: 1.0,
            rtt_ms: 1.0,
        },
        "ok",
    )
    .await
    .unwrap();

    let uri = format!("/api/v1/host-clocks/{id}/management");
    let (status, body) = common::send(
        &fx.app,
        "PUT",
        &uri,
        Some(serde_json::json!({ "mode": "site_it" })),
    )
    .await;
    assert_eq!(status, 204, "{body}");
    let (status, _) = common::send(
        &fx.app,
        "PUT",
        &uri,
        Some(serde_json::json!({ "mode": "gpo" })),
    )
    .await;
    assert_eq!(status, 422);
    let (status, _) = common::send(
        &fx.app,
        "PUT",
        &format!("/api/v1/host-clocks/{}/management", Uuid::new_v4()),
        Some(serde_json::json!({ "mode": "site_it" })),
    )
    .await;
    assert_eq!(status, 404);

    let (_, list) = common::send(&fx.app, "GET", "/api/v1/host-clocks", None).await;
    let row = list["hosts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|h| h["instance_id"] == id.to_string())
        .expect("our host");
    assert_eq!(row["clock_management"], "site_it");
    assert!(
        list["source"] == "ntp" || list["source"] == "self",
        "{list}"
    );
    assert!(list["ntp_servers"].is_array());

    let (status, body) = common::send(
        &fx.app,
        "PUT",
        "/api/v1/settings/clock.ntp_servers",
        Some(serde_json::json!({ "value": ["10.0.0.1", "a b"] })),
    )
    .await;
    assert_eq!(status, 422, "a host with a space is refused: {body}");
}

#[tokio::test]
async fn a_reading_not_renewed_for_three_rounds_is_stale() {
    let Some(fx) = fixture().await else { return };
    let id = seed_agent(&fx, "127.0.0.1:1").await;
    let reading = Reading {
        offset_ms: 1.0,
        rtt_ms: 1.0,
    };
    clock_watch::record(&fx.pool, id, reading, "ok")
        .await
        .unwrap();
    let stale = |list: &serde_json::Value| {
        list["hosts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|h| h["instance_id"] == id.to_string())
            .expect("our host")["stale"]
            .clone()
    };

    let (_, list) = common::send(&fx.app, "GET", "/api/v1/host-clocks", None).await;
    assert_eq!(list["stale_after_ms"], 180_000, "{list}");
    assert_eq!(stale(&list), false, "a fresh reading");

    sqlx::query(
        "UPDATE host_clock_readings SET measured_at = now() - interval '4 minutes'
          WHERE instance_id = $1",
    )
    .bind(id)
    .execute(&fx.pool)
    .await
    .unwrap();
    let (_, list) = common::send(&fx.app, "GET", "/api/v1/host-clocks", None).await;
    assert_eq!(stale(&list), true, "the host stopped answering");

    clock_watch::record(&fx.pool, id, reading, "ok")
        .await
        .unwrap();
    let (_, list) = common::send(&fx.app, "GET", "/api/v1/host-clocks", None).await;
    assert_eq!(stale(&list), false, "answering again");
}

#[tokio::test]
async fn a_host_never_measured_is_listed_stale_with_its_time_role_fault() {
    let Some(fx) = fixture().await else { return };
    let id = seed_agent(&fx, "127.0.0.1:1").await;
    sqlx::query(
        "UPDATE sw_instances SET time_role_error = 'the agent cannot be reached',
                time_role_error_code = 'agent_unreachable'
          WHERE id = $1",
    )
    .bind(id)
    .execute(&fx.pool)
    .await
    .unwrap();
    let ours = |list: &serde_json::Value| {
        list["hosts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|h| h["instance_id"] == id.to_string())
            .unwrap_or_else(|| panic!("our host is listed: {list}"))
            .clone()
    };

    let (_, list) = common::send(&fx.app, "GET", "/api/v1/host-clocks", None).await;
    let row = ours(&list);
    assert_eq!(row["stale"], true);
    assert!(
        row["level"].is_null() && row["measured_at"].is_null(),
        "{row}"
    );
    assert_eq!(row["time_role_error_code"], "agent_unreachable");

    // Handed to the site's IT, the host has no time role and so no fault in one.
    let uri = format!("/api/v1/host-clocks/{id}/management");
    let (status, body) = common::send(
        &fx.app,
        "PUT",
        &uri,
        Some(serde_json::json!({ "mode": "site_it" })),
    )
    .await;
    assert_eq!(status, 204, "{body}");
    let (_, list) = common::send(&fx.app, "GET", "/api/v1/host-clocks", None).await;
    let row = ours(&list);
    assert!(row["time_role_error"].is_null(), "{row}");
    assert!(row["time_role_error_code"].is_null(), "{row}");
}
