//! Agent discovery to candidate to approval to ledger.
//!
//! **A real agent is spawned.** A hand-made responder would only prove that our
//! decoder matches our encoder, and would miss the moment the two crates drift.
//!
//! The scan targets `127.0.0.1`: broadcast depends on the container or CI network
//! shape and would test the network rather than the feature. Unicast walks the
//! same code path and is deterministic.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use serde_json::json;
use tokio::net::UdpSocket;
use uuid::Uuid;

use probe_agent_server::identity::AgentIdentity;
use probe_agent_server::net::serve_discovery_on;

mod common;
use common::{Fixture, fixture, name, send};

/// Package, release and **a build for this host's OS**. Approval picks the build
/// by `(release, OS the candidate reported)`, and the real agent reports
/// `std::env::consts::OS`, so a hard-coded OS would fail on any other OS.
async fn seed_release(fx: &Fixture) -> Uuid {
    let package_id: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_packages (name, target_device_type) VALUES ($1, 'server') RETURNING id",
    )
    .bind(name("agent-rel"))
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

    sqlx::query(
        "INSERT INTO sw_release_artifacts
            (release_id, os, package_hash, signature, storage_path)
         VALUES ($1, $2, $3, 'sig', '/dev/null')",
    )
    .bind(release_id)
    .bind(std::env::consts::OS)
    .bind(Uuid::new_v4().simple().to_string())
    .execute(&fx.pool)
    .await
    .expect("seed artifact");

    release_id
}

/// Spawns a real discovery responder on a free port and returns the port.
async fn spawn_agent(host_name: &str) -> u16 {
    let socket = UdpSocket::bind("127.0.0.1:0").await.expect("bind agent");
    let port = socket.local_addr().expect("addr").port();
    let identity = AgentIdentity::new(Uuid::new_v4(), host_name.to_owned(), 47412);
    tokio::spawn(async move {
        let _ = serve_discovery_on(socket, identity).await;
    });
    port
}

async fn scan(fx: &Fixture, port: u16) -> serde_json::Value {
    let (status, body) = send(
        &fx.app,
        "POST",
        "/api/v1/agent-discovery/scan",
        // Aim at loopback only and turn mDNS off: joining multicast triggers the host
        // firewall prompt, and every test build is a new binary, so it asks each time.
        Some(json!({ "targets": ["127.0.0.1"], "window_ms": 400, "port": port, "mdns": false })),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::OK, "scan: {body}");
    body
}

#[tokio::test]
async fn a_discovered_host_reaches_the_ledger_only_through_approval() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let host = name("host");
    let port = spawn_agent(&host).await;

    // Discovery.
    let found = scan(&fx, port).await;
    let mine = found
        .as_array()
        .expect("array")
        .iter()
        .find(|c| c["host_name"] == host.as_str())
        .unwrap_or_else(|| panic!("agent did not answer the probe: {found}"));
    assert_eq!(mine["os"], std::env::consts::OS);
    assert_eq!(
        mine["host_address"], "127.0.0.1",
        "the address is the observed source, not what the responder claims"
    );
    assert_eq!(mine["already_registered"], false);
    let agent_id = mine["agent_id"].as_str().expect("agent_id").to_owned();

    // A candidate is not a ledger row (ADR-047 §3).
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM sw_instances WHERE host_name = $1")
        .bind(&host)
        .fetch_one(&fx.pool)
        .await
        .expect("count");
    assert_eq!(rows, 0, "a scan alone must not put a row on the ledger");

    // Approval.
    let release_id = seed_release(&fx).await;
    let renamed = name("named-host");
    let (status, approved) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/agent-discovery/candidates/{agent_id}/approve"),
        // **Approval takes the name as a prefill and a human edits it.** OS host names
        // are not unique: machines cloned from one prepared SSD **report the same
        // name**, so there must be a place to tell them apart, and matching stays on
        // `agent_id`, so the edit breaks nothing.
        Some(json!({
            "release_id": release_id,
            "host_name": renamed,
            "host_kind": "Server",
        })),
    )
    .await;
    assert_eq!(
        status,
        axum::http::StatusCode::CREATED,
        "approve: {approved}"
    );
    assert_eq!(
        approved["host_name"],
        renamed.as_str(),
        "answers the stored name"
    );

    let (source, state, address, kind): (String, String, Option<String>, Option<String>) =
        sqlx::query_as(
            "SELECT source, state, host_address, host_kind FROM sw_instances WHERE host_name = $1",
        )
        .bind(&renamed)
        .fetch_one(&fx.pool)
        .await
        .expect("the approved host is on the ledger under the name the approver gave it");
    assert_eq!(kind.as_deref(), Some("Server"));
    assert_eq!(source, "Discovered");
    // The control surface is not running in this suite, so it is unreachable, yet
    // the row still stands: approval is a human decision and the network does not
    // cancel it.
    assert_eq!(state, "Unreachable");
    assert_eq!(address.as_deref(), Some("127.0.0.1:47412"));

    // Marked so it is not approved twice.
    //
    // **It must be recognized even after the rename.** The ledger holds `renamed`
    // while the candidate still reports the OS host name (`host`); matching by name
    // would treat the same machine as new and approve it twice. This assertion is
    // why the key is `agent_id`.
    let again = scan(&fx, port).await;
    let seen = again
        .as_array()
        .expect("array")
        .iter()
        .find(|c| c["host_name"] == host.as_str())
        .expect("still answering");
    assert_eq!(
        seen["already_registered"], true,
        "the same agent must show as already registered: {again}"
    );
}

#[tokio::test]
async fn an_unknown_candidate_cannot_be_approved() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let release_id = seed_release(&fx).await;
    let (status, _) = send(
        &fx.app,
        "POST",
        &format!(
            "/api/v1/agent-discovery/candidates/{}/approve",
            Uuid::new_v4()
        ),
        Some(json!({ "release_id": release_id })),
    )
    .await;
    assert_eq!(
        status,
        axum::http::StatusCode::NOT_FOUND,
        "approving what no scan has seen would grow the ledger without observation"
    );
}

/// The id of the **build for this host's OS** of a release this suite seeded.
async fn artifact_of(fx: &Fixture, release_id: Uuid) -> Uuid {
    sqlx::query_scalar("SELECT id FROM sw_release_artifacts WHERE release_id = $1 AND os = $2")
        .bind(release_id)
        .bind(std::env::consts::OS)
        .fetch_one(&fx.pool)
        .await
        .expect("the seeded build for this host's OS")
}

/// **Binds a host that lost its identity back to its old row.**
///
/// `agent_id` lives in the `<root>/agent-id` file, so replacing the disk loses it
/// and the agent mints a new id. Without rebinding the old row is a dead end: it
/// stays `Unreachable` forever, the installs under it point at it so their
/// operations die with it, and FK RESTRICT keeps it from being deleted.
#[tokio::test]
async fn a_host_that_lost_its_identity_can_be_bound_back_to_its_ledger_row() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    let release_id = seed_release(&fx).await;
    let artifact_id = artifact_of(&fx, release_id).await;
    let host = name("rebind-host");

    // The old row: the supervisor that stood before the identity was lost.
    let stale_id = format!("lost-{}", Uuid::new_v4().simple());
    let agent_row: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_instances (artifact_id, host_name, host_address, agent_id, state)
         VALUES ($1, $2, '10.0.0.9:47412', $3, 'Unreachable') RETURNING id",
    )
    .bind(artifact_id)
    .bind(&host)
    .bind(&stale_id)
    .fetch_one(&fx.pool)
    .await
    .expect("seed the stale supervisor row");

    // An install under it, which **must come back without being touched**.
    //
    // Its build must differ from the supervisor's: `(host_name, artifact_id)` is
    // unique, since one host cannot install the same build twice. The real shape
    // is the same (an agent plus the software on it).
    let other_release = seed_release(&fx).await;
    let child_artifact = artifact_of(&fx, other_release).await;
    let child: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_instances (artifact_id, host_name, agent_instance_id, state)
         VALUES ($1, $2, $3, 'Unreachable') RETURNING id",
    )
    .bind(child_artifact)
    .bind(&host)
    .bind(agent_row)
    .fetch_one(&fx.pool)
    .await
    .expect("seed the supervised row");

    // The same machine answers **with a new identity**.
    let port = spawn_agent(&host).await;
    let found = scan(&fx, port).await;
    // A scan does not return **only this machine**: it merges the UDP probe and
    // the mDNS browse and sorts by `agent_id`, so a candidate from the mDNS
    // advertising test running alongside in the same binary can come first. Taking
    // the first entry would **bind the ledger row to someone else's agent**. Pick by
    // the host name this test spawned.
    let fresh_id = found
        .as_array()
        .expect("array")
        .iter()
        .find(|c| c["host_name"] == host.as_str())
        .unwrap_or_else(|| panic!("agent did not answer the probe: {found}"))["agent_id"]
        .as_str()
        .expect("agent_id")
        .to_owned();
    assert_ne!(fresh_id, stale_id, "a fresh start mints a fresh id");

    // Not bound to a row that is not a supervisor.
    //
    // An inheriting install has no `agent_id` slot. Pretending it could bind would
    // answer 200 while nothing happens.
    let (status, refused) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/agent-discovery/candidates/{fresh_id}/rebind"),
        Some(json!({ "instance_id": child })),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::CONFLICT, "body = {refused}");
    assert!(
        refused.to_string().contains("not a host agent"),
        "the refusal must say why: {refused}"
    );

    // Bind.
    let (status, bound) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/agent-discovery/candidates/{fresh_id}/rebind"),
        Some(json!({ "instance_id": agent_row })),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::OK, "rebind: {bound}");

    let (now_id, address): (Option<String>, Option<String>) =
        sqlx::query_as("SELECT agent_id, host_address FROM sw_instances WHERE id = $1")
            .bind(agent_row)
            .fetch_one(&fx.pool)
            .await
            .expect("read back");
    assert_eq!(now_id.as_deref(), Some(fresh_id.as_str()));
    assert_eq!(
        address.as_deref(),
        Some("127.0.0.1:47412"),
        "the address must move to the observed one so the host can be reached again"
    );

    // **The install under it is connected without being touched**, because
    // `agent_instance_id` points at the row, not at the identity. That is the whole
    // reason rebinding beats a fresh approval.
    let still: Option<Uuid> =
        sqlx::query_scalar("SELECT agent_instance_id FROM sw_instances WHERE id = $1")
            .bind(child)
            .fetch_one(&fx.pool)
            .await
            .expect("read back");
    assert_eq!(still, Some(agent_row));

    // The same identity is not bound twice.
    let (status, again) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/agent-discovery/candidates/{fresh_id}/rebind"),
        Some(json!({ "instance_id": agent_row })),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::CONFLICT, "body = {again}");
    assert!(
        again.to_string().contains("nothing to rebind"),
        "the refusal must say the row already holds that identity: {again}"
    );

    // Cleanup: the child first (FK RESTRICT).
    for id in [child, agent_row] {
        sqlx::query("DELETE FROM sw_instances WHERE id = $1")
            .bind(id)
            .execute(&fx.pool)
            .await
            .expect("cleanup");
    }
}

/// **A different OS means a different machine, not a lost identity.**
///
/// Without this check an operator could revive the wrong row, and the ledger
/// would silently live with an installed build that does not match the actual
/// host.
#[tokio::test]
async fn a_host_running_another_os_is_a_different_machine_not_a_lost_identity() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    // A row holding a build for another OS: binding this machine to it is refused.
    let other_os = if std::env::consts::OS == "windows" {
        "linux"
    } else {
        "windows"
    };
    let package_id: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_packages (name, target_device_type) VALUES ($1, 'server') RETURNING id",
    )
    .bind(name("otheros"))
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
         VALUES ($1, $2, $3, 'sig', '/dev/null') RETURNING id",
    )
    .bind(release_id)
    .bind(other_os)
    .bind(Uuid::new_v4().simple().to_string())
    .fetch_one(&fx.pool)
    .await
    .expect("seed artifact");

    let host = name("otheros-host");
    let row: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_instances (artifact_id, host_name, agent_id, state)
         VALUES ($1, $2, $3, 'Unreachable') RETURNING id",
    )
    .bind(artifact_id)
    .bind(&host)
    .bind(format!("lost-{}", Uuid::new_v4().simple()))
    .fetch_one(&fx.pool)
    .await
    .expect("seed row");

    let port = spawn_agent(&host).await;
    let found = scan(&fx, port).await;
    // A scan does not return **only this machine**: it merges the UDP probe and
    // the mDNS browse and sorts by `agent_id`, so a candidate from the mDNS
    // advertising test running alongside in the same binary can come first. Taking
    // the first entry would **bind the ledger row to someone else's agent**. Pick by
    // the host name this test spawned.
    let fresh_id = found
        .as_array()
        .expect("array")
        .iter()
        .find(|c| c["host_name"] == host.as_str())
        .unwrap_or_else(|| panic!("agent did not answer the probe: {found}"))["agent_id"]
        .as_str()
        .expect("agent_id")
        .to_owned();

    let (status, refused) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/agent-discovery/candidates/{fresh_id}/rebind"),
        Some(json!({ "instance_id": row })),
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::CONFLICT, "body = {refused}");
    assert!(
        refused.to_string().contains("different machine"),
        "the refusal must tell a different machine from a lost identity: {refused}"
    );

    sqlx::query("DELETE FROM sw_instances WHERE id = $1")
        .bind(row)
        .execute(&fx.pool)
        .await
        .expect("cleanup");
}

#[tokio::test]
async fn a_target_that_is_not_an_address_is_reported_not_skipped() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let (status, body) = send(
        &fx.app,
        "POST",
        "/api/v1/agent-discovery/scan",
        Some(json!({ "targets": ["10.0.0.1", "typo-here"] })),
    )
    .await;
    assert_eq!(
        status,
        axum::http::StatusCode::UNPROCESSABLE_ENTITY,
        "a silent skip would pass off a mistyped address as \"nobody there\": {body}"
    );
}

/// The second branch: a host visible only over mDNS also becomes a candidate
/// (ADR-047 §1).
///
/// UDP is aimed at **an address nobody holds**, so this test clearly measures the
/// mDNS branch alone; with both open, UDP could find the host and let mDNS pass
/// untested.
///
/// **Multicast depends on the environment**, and the test is opt-in: joining
/// multicast triggers the host firewall prompt, and every test build is a new
/// binary, so a development machine asks each time. It runs when
/// `PROBE_TEST_MDNS` or `PROBE_REQUIRE_DB` (the no-skip full-run flag) is set;
/// CI sets both.
#[tokio::test]
async fn a_host_only_multicast_can_reach_still_becomes_a_candidate() {
    if std::env::var("PROBE_TEST_MDNS").is_err() && std::env::var("PROBE_REQUIRE_DB").is_err() {
        eprintln!(
            "skipping: neither PROBE_TEST_MDNS nor PROBE_REQUIRE_DB is set (multicast join prompts the host firewall)"
        );
        return;
    }
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let host = name("mdns-host");
    let identity = AgentIdentity::new(Uuid::new_v4(), host.clone(), 47412);
    let advert =
        probe_agent_server::mdns::advertise_service(&identity).expect("advertise over mDNS");

    // Time for the advertisement to settle on the network, separate from the browse window.
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;

    let (status, body) = send(
        &fx.app,
        "POST",
        "/api/v1/agent-discovery/scan",
        // 203.0.113.0/24 is the documentation range: nobody answers (RFC 5737).
        Some(json!({ "targets": ["203.0.113.1"], "window_ms": 2500, "port": 47411, "mdns": true })),
    )
    .await;
    advert.shutdown();

    assert_eq!(status, axum::http::StatusCode::OK, "scan: {body}");
    let mine = body
        .as_array()
        .expect("array")
        .iter()
        .find(|c| c["agent_id"] == identity.agent_id.to_string().as_str())
        .unwrap_or_else(|| panic!("mDNS advertisement was not seen: {body}"));

    assert_eq!(
        mine["via"],
        json!(["mdns"]),
        "UDP was aimed at an address nobody holds"
    );
    assert_eq!(mine["host_name"], host.as_str());
    assert_eq!(mine["os"], std::env::consts::OS);
    assert_eq!(mine["control_port"], 47412, "SRV carries the port");
}
