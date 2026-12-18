//! Governance integration test.
//!
//! Covers the server-side role tiers (write/operate mirror of the client RBAC
//! matrix), the self-delete guard, token-derived `maps.created_by`, the audit
//! trail for user management with its client ip (forwarded header, trusted-proxy
//! boundary, real-socket peer), If-Match/ETag on solution transitions and work
//! instruction saves, and `robot_instances.seed_pose`.
//!
//! Gated on `TEST_DATABASE_URL` (skips when unset, like `crud.rs`).
//!
//! Not covered here: the "last Administrator" delete/role-change guard.
//! Triggering it needs a users table with exactly one admin, which a shared test
//! database cannot safely reach. The ordinary user deletes here still run through
//! the guarded delete statement.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use axum::Router;
use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;
use tokio::sync::OnceCell;
use uuid::Uuid;

mod common;
use common::{Fixture, Reply, fixture};

// --- role tokens -----------------------------------------------------------

static OPERATOR_TOKEN: OnceCell<String> = OnceCell::const_new();
static MANAGER_TOKEN: OnceCell<String> = OnceCell::const_new();

async fn operator_token(fx: &Fixture) -> String {
    OPERATOR_TOKEN
        .get_or_init(|| common::role_token(fx, "operator", "Operator"))
        .await
        .clone()
}

async fn manager_token(fx: &Fixture) -> String {
    MANAGER_TOKEN
        .get_or_init(|| common::role_token(fx, "manager", "Manager"))
        .await
        .clone()
}

// --- request helper --------------------------------------------------------

/// Like `common::send`, plus: explicit token, optional `If-Match`, optional
/// `X-Forwarded-For` (audit ip), and the response `ETag` header.
async fn send_as(
    app: &Router,
    token: &str,
    method: &str,
    uri: &str,
    body: Option<Value>,
    if_match: Option<&str>,
    forwarded_for: Option<&str>,
) -> Reply {
    common::request(
        app,
        method,
        uri,
        body,
        common::Opts {
            token: Some(token),
            if_match,
            forwarded_for,
        },
    )
    .await
}

async fn admin(app: &Router, method: &str, uri: &str, body: Option<Value>) -> Reply {
    common::admin_request(app, method, uri, body, None).await
}

/// The seeded admin's user id (for `created_by` / self-delete assertions).
///
/// Takes the token first so the seed is guaranteed to have run: tests in a
/// binary execute concurrently, and this one may reach the lookup before any
/// admin request has minted it.
async fn admin_user_id(pool: &PgPool) -> Uuid {
    let _seeded = common::auth_token().await;
    sqlx::query_scalar(&format!(
        "SELECT id FROM users WHERE username = '{}'",
        common::admin_username()
    ))
    .fetch_one(pool)
    .await
    .expect("suite admin is seeded")
}

/// Newest audit actions recorded for one target id.
async fn audit_rows(pool: &PgPool, target_id: Uuid) -> Vec<(String, Option<String>)> {
    sqlx::query_as(
        "SELECT action, ip_address FROM audit_log
         WHERE target_id = $1 ORDER BY created_at DESC, id DESC",
    )
    .bind(target_id)
    .fetch_all(pool)
    .await
    .expect("audit query")
}

// --- tests -----------------------------------------------------------------

/// Master-data mutations are Developer/Administrator only; reads stay open to
/// every authenticated role.
#[tokio::test]
async fn master_write_requires_write_tier() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let operator = operator_token(&fx).await;
    let manager = manager_token(&fx).await;
    // Unique code per run — the unique index would 409 a rerun after a failed
    // teardown on a shared test database.
    let body = json!({
        "name": "gov-org",
        "code": format!("gov-{}", &Uuid::new_v4().simple().to_string()[..8])
    });

    for token in [&operator, &manager] {
        let reply = send_as(
            &fx.app,
            token,
            "POST",
            "/api/v1/organizations",
            Some(body.clone()),
            None,
            None,
        )
        .await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "body = {}", reply.body);
    }
    // Reads pass for the lowest tier.
    let reply = send_as(
        &fx.app,
        &operator,
        "GET",
        "/api/v1/organizations",
        None,
        None,
        None,
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK);

    // The write tier still works end-to-end.
    let created = admin(&fx.app, "POST", "/api/v1/organizations", Some(body)).await;
    assert_eq!(
        created.status,
        StatusCode::CREATED,
        "body = {}",
        created.body
    );
    let id = created.body["id"].as_str().unwrap().to_owned();
    let gone = admin(
        &fx.app,
        "DELETE",
        &format!("/api/v1/organizations/{id}"),
        None,
    )
    .await;
    assert_eq!(gone.status, StatusCode::NO_CONTENT);
}

/// start/stop = operate tier (Manager allowed, Operator not); solution
/// definition writes stay write-tier; transition responses carry an `ETag` and
/// honor If-Match, and an idempotent no-op keeps it.
#[tokio::test]
// One linear scenario — splitting would hide the tier story.
#[allow(clippy::too_many_lines)]
async fn solution_operate_tier_and_transition_etag() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let operator = operator_token(&fx).await;
    let manager = manager_token(&fx).await;

    // Seed a map + world pack directly.
    let map_id: Uuid = sqlx::query_scalar(&format!(
        "INSERT INTO maps (name) VALUES ('{}') RETURNING id",
        common::name("tier-map")
    ))
    .fetch_one(&fx.pool)
    .await
    .unwrap();
    let hash = format!("gov-{}", Uuid::new_v4().simple());
    sqlx::query(
        "INSERT INTO world_packs (map_id, world_pack_hash, manifest, world_ir)
         VALUES ($1, $2, '{}', '{}')",
    )
    .bind(map_id)
    .bind(&hash)
    .execute(&fx.pool)
    .await
    .unwrap();

    // A simulation-profile solution names its two simulators or it cannot start
    // (ADR-070). This suite is about the role tiers and the transition ETag, so the
    // simulators are fixture, not subject: seeded here so the starts below turn on
    // the role alone.
    let (order_sw, robot_sw) = common::seed_simulators(&fx.pool).await;

    // Manager cannot create a solution (definition write)...
    let body = json!({
        "name": common::name("sol"),
        "map_id": map_id,
        "sim_order_sw_instance_id": order_sw,
        "sim_robot_sw_instance_id": robot_sw,
    });
    let denied = send_as(
        &fx.app,
        &manager,
        "POST",
        "/api/v1/solutions",
        Some(body.clone()),
        None,
        None,
    )
    .await;
    assert_eq!(
        denied.status,
        StatusCode::FORBIDDEN,
        "body = {}",
        denied.body
    );

    // ...but the admin can, and the manager may then operate it.
    let created = admin(&fx.app, "POST", "/api/v1/solutions", Some(body)).await;
    assert_eq!(
        created.status,
        StatusCode::CREATED,
        "body = {}",
        created.body
    );
    let id = created.body["id"].as_str().unwrap().to_owned();

    common::retire_dead_live_addresses(&fx.pool).await;
    common::claim_solution_addresses(&fx.pool, &id).await;
    let denied = send_as(
        &fx.app,
        &operator,
        "POST",
        &format!("/api/v1/solutions/{id}/start"),
        None,
        None,
        None,
    )
    .await;
    assert_eq!(
        denied.status,
        StatusCode::FORBIDDEN,
        "body = {}",
        denied.body
    );

    common::retire_dead_live_addresses(&fx.pool).await;
    common::claim_solution_addresses(&fx.pool, &id).await;
    let started = send_as(
        &fx.app,
        &manager,
        "POST",
        &format!("/api/v1/solutions/{id}/start"),
        None,
        None,
        None,
    )
    .await;
    assert_eq!(started.status, StatusCode::OK, "body = {}", started.body);
    let start_etag = started.etag().expect("transition response carries an ETag");

    // Stale If-Match on the next transition = 412 (atomic predicate).
    let stale = send_as(
        &fx.app,
        &manager,
        "POST",
        &format!("/api/v1/solutions/{id}/stop"),
        None,
        Some("\"0\""),
        None,
    )
    .await;
    assert_eq!(
        stale.status,
        StatusCode::PRECONDITION_FAILED,
        "body = {}",
        stale.body
    );

    // Fresh If-Match passes and returns the next ETag.
    let stopped = send_as(
        &fx.app,
        &manager,
        "POST",
        &format!("/api/v1/solutions/{id}/stop"),
        None,
        Some(&start_etag),
        None,
    )
    .await;
    assert_eq!(stopped.status, StatusCode::OK, "body = {}", stopped.body);
    assert!(stopped.etag().is_some());
    assert_ne!(stopped.etag(), Some(start_etag));

    // Idempotent no-op: stopping again must not bump the version (a semantic
    // no-op would invalidate every other client's cached ETag).
    let noop = send_as(
        &fx.app,
        &manager,
        "POST",
        &format!("/api/v1/solutions/{id}/stop"),
        None,
        None,
        None,
    )
    .await;
    assert_eq!(noop.status, StatusCode::OK, "body = {}", noop.body);
    assert_eq!(
        noop.etag(),
        stopped.etag(),
        "no-op stop must keep the version"
    );

    let gone = admin(&fx.app, "DELETE", &format!("/api/v1/solutions/{id}"), None).await;
    assert_eq!(gone.status, StatusCode::NO_CONTENT, "body = {}", gone.body);
}

/// `maps.created_by` derives from the caller's token; a body-supplied value is
/// ignored and updates never touch it.
#[tokio::test]
async fn map_created_by_comes_from_token() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let admin_id = admin_user_id(&fx.pool).await;

    // The body smuggles a created_by — serde drops the unknown field.
    let forged = Uuid::new_v4();
    let created = admin(
        &fx.app,
        "POST",
        "/api/v1/maps",
        Some(json!({ "name": "gov-map", "created_by": forged })),
    )
    .await;
    assert_eq!(
        created.status,
        StatusCode::CREATED,
        "body = {}",
        created.body
    );
    assert_eq!(created.body["created_by"], json!(admin_id));
    let id = created.body["id"].as_str().unwrap().to_owned();

    let updated = admin(
        &fx.app,
        "PUT",
        &format!("/api/v1/maps/{id}"),
        Some(json!({ "name": "gov-map-v2" })),
    )
    .await;
    assert_eq!(updated.status, StatusCode::OK, "body = {}", updated.body);
    assert_eq!(
        updated.body["created_by"],
        json!(admin_id),
        "update must not touch created_by"
    );

    let gone = admin(&fx.app, "DELETE", &format!("/api/v1/maps/{id}"), None).await;
    assert_eq!(gone.status, StatusCode::NO_CONTENT);
}

/// Self-delete is refused server-side, and user management writes an audit trail
/// with the forwarded client ip; a forwarded value that is not an IP is dropped.
#[tokio::test]
async fn user_guards_and_audit_trail() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let admin_id = admin_user_id(&fx.pool).await;

    let denied = admin(
        &fx.app,
        "DELETE",
        &format!("/api/v1/users/{admin_id}"),
        None,
    )
    .await;
    assert_eq!(
        denied.status,
        StatusCode::CONFLICT,
        "body = {}",
        denied.body
    );

    // Create → audit user.create with the forwarded ip.
    let token = common::auth_token().await;
    let created = send_as(
        &fx.app,
        &token,
        "POST",
        "/api/v1/users",
        Some(json!({
            "username": common::name("audit"),
            "password": "gov-audit-pw",
            "role": "Operator"
        })),
        None,
        Some("203.0.113.9"),
    )
    .await;
    assert_eq!(
        created.status,
        StatusCode::CREATED,
        "body = {}",
        created.body
    );
    let user_id: Uuid = created.body["id"].as_str().unwrap().parse().unwrap();

    let rows = audit_rows(&fx.pool, user_id).await;
    assert_eq!(rows.first().map(|r| r.0.as_str()), Some("user.create"));
    assert_eq!(
        rows.first().and_then(|r| r.1.as_deref()),
        Some("203.0.113.9")
    );

    // A garbage or oversized X-Forwarded-For must never break the mutation: the
    // hop is dropped unless it parses as an IP (an unvalidated value longer than the
    // audit column would abort the audited transaction with a 500).
    let updated = send_as(
        &fx.app,
        &token,
        "PUT",
        &format!("/api/v1/users/{user_id}"),
        Some(json!({ "username": created.body["username"], "role": "Manager" })),
        None,
        Some("definitely-not-an-ip-address-and-much-longer-than-45-chars"),
    )
    .await;
    assert_eq!(updated.status, StatusCode::OK, "body = {}", updated.body);
    let rows = audit_rows(&fx.pool, user_id).await;
    assert_eq!(rows.first().map(|r| r.0.as_str()), Some("user.update"));
    assert_eq!(rows.first().and_then(|r| r.1.as_deref()), None);

    // Delete → audit user.delete.
    let gone = admin(&fx.app, "DELETE", &format!("/api/v1/users/{user_id}"), None).await;
    assert_eq!(gone.status, StatusCode::NO_CONTENT, "body = {}", gone.body);
    let rows = audit_rows(&fx.pool, user_id).await;
    assert_eq!(rows.first().map(|r| r.0.as_str()), Some("user.delete"));
}

/// Work instruction head saves honor If-Match under the version model (ADR-065):
/// a stale `ETag` is refused with 412, a fresh one lands in place, and the
/// approval routes are gone.
#[tokio::test]
async fn wi_saves_honor_if_match() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    let name = common::name("wi");
    let created = admin(
        &fx.app,
        "POST",
        "/api/v1/work-instructions",
        Some(json!({ "name": name, "steps": [] })),
    )
    .await;
    assert_eq!(
        created.status,
        StatusCode::CREATED,
        "body = {}",
        created.body
    );
    let id = created.body["pack"]["id"].as_str().unwrap().to_owned();
    let path = format!("/api/v1/work-instructions/{id}");

    // Fetch the current ETag, then save with it.
    let fetched = admin(&fx.app, "GET", &path, None).await;
    let etag = fetched.etag().expect("pack ETag");
    let token = common::auth_token().await;
    let body = json!({ "name": name, "steps": [ { "step_type": "move", "parameters": { "body": "go" } } ] });
    let first = send_as(
        &fx.app,
        &token,
        "PUT",
        &path,
        Some(body.clone()),
        Some(&etag),
        None,
    )
    .await;
    assert_eq!(first.status, StatusCode::OK, "body = {}", first.body);
    assert_eq!(first.body["pack"]["version"], 1, "no pin ⇒ in place");

    // The pre-save ETag is now stale — saving with it = 412.
    let stale = send_as(
        &fx.app,
        &token,
        "PUT",
        &path,
        Some(body.clone()),
        Some(&etag),
        None,
    )
    .await;
    assert_eq!(
        stale.status,
        StatusCode::PRECONDITION_FAILED,
        "body = {}",
        stale.body
    );

    // Fresh ETag saves.
    let fresh = first.etag().expect("save response carries an ETag");
    let again = send_as(
        &fx.app,
        &token,
        "PUT",
        &path,
        Some(body),
        Some(&fresh),
        None,
    )
    .await;
    assert_eq!(again.status, StatusCode::OK, "body = {}", again.body);

    // The approval workflow is gone (ADR-065).
    let submit = send_as(
        &fx.app,
        &token,
        "POST",
        &format!("{path}/submit"),
        None,
        None,
        None,
    )
    .await;
    assert_eq!(submit.status, StatusCode::NOT_FOUND);

    let gone = admin(&fx.app, "DELETE", &path, None).await;
    assert_eq!(gone.status, StatusCode::NO_CONTENT, "body = {}", gone.body);
}

/// `seed_pose` persists through create/update, validates shape (422), and
/// clears back to NULL.
#[tokio::test]
async fn robot_instance_seed_pose_roundtrip() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    let model = admin(
        &fx.app,
        "POST",
        "/api/v1/robot-models",
        Some(json!({
            "name": "gov-seed-model",
            "robot_type": "AMR",
            "capabilities": []
        })),
    )
    .await;
    assert_eq!(model.status, StatusCode::CREATED, "body = {}", model.body);
    let model_id = model.body["id"].as_str().unwrap().to_owned();

    // Malformed pose → 422.
    let bad = admin(
        &fx.app,
        "POST",
        "/api/v1/robot-instances",
        Some(json!({
            "model_id": model_id,
            "serial_number": "gov-seed-bad",
            "seed_pose": { "x": "one", "y": 2 }
        })),
    )
    .await;
    assert_eq!(
        bad.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "body = {}",
        bad.body
    );

    // Valid pose persists.
    let created = admin(
        &fx.app,
        "POST",
        "/api/v1/robot-instances",
        Some(json!({
            "model_id": model_id,
            "serial_number": "gov-seed-ok",
            "seed_pose": { "x": 12.5, "y": 3.25, "theta": 1.57 }
        })),
    )
    .await;
    assert_eq!(
        created.status,
        StatusCode::CREATED,
        "body = {}",
        created.body
    );
    assert_eq!(created.body["seed_pose"]["x"], json!(12.5));
    let id = created.body["id"].as_str().unwrap().to_owned();

    // Clearing back to unset (null) is a legal update.
    let cleared = admin(
        &fx.app,
        "PUT",
        &format!("/api/v1/robot-instances/{id}"),
        Some(json!({
            "model_id": model_id,
            "serial_number": "gov-seed-ok",
            "seed_pose": null
        })),
    )
    .await;
    assert_eq!(cleared.status, StatusCode::OK, "body = {}", cleared.body);
    assert_eq!(cleared.body["seed_pose"], Value::Null);

    let gone = admin(
        &fx.app,
        "DELETE",
        &format!("/api/v1/robot-instances/{id}"),
        None,
    )
    .await;
    assert_eq!(gone.status, StatusCode::NO_CONTENT);
    let gone = admin(
        &fx.app,
        "DELETE",
        &format!("/api/v1/robot-models/{model_id}"),
        None,
    )
    .await;
    assert_eq!(gone.status, StatusCode::NO_CONTENT);
}

/// `ClientIp` end to end through `audit_log`.
///
/// The `resolve_client_ip` unit tests do not reach the extractor's `ConnectInfo`
/// lookup or the trust-boundary wiring. Real requests carrying a peer show that a
/// trusted peer records the rightmost untrusted `X-Forwarded-For` hop and an
/// untrusted peer ignores the header and records the peer. The `serve.rs`
/// `into_make_service_with_connect_info` wiring needs a real socket; see
/// `connect_info_wiring_records_real_socket_peer`.
#[tokio::test]
async fn audit_ip_honors_trusted_proxy_boundary() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    // A dedicated app trusting only 127.0.0.1 (`for_tests` trusts no proxy).
    let mut auth = probe_solution_server::config::AuthConfig::for_tests();
    auth.trusted_proxies =
        probe_solution_server::config::parse_trusted_proxies("127.0.0.1").expect("cidr");
    let app = probe_solution_server::app::build_router(probe_solution_server::app::AppState {
        pool: fx.pool.clone(),
        ota: probe_solution_server::config::OtaConfig::for_tests(std::env::temp_dir()),
        auth,
        maps: probe_solution_server::config::MapConfig::for_tests(common::map_storage_root()),
        agents: probe_solution_server::entities::agent_discovery::CandidateStore::new(),
    });
    let token = common::auth_token().await;

    let create_as = |peer: std::net::SocketAddr, username: String| {
        let app = app.clone();
        let token = token.clone();
        async move {
            let body = json!({
                "username": username,
                "password": "ipwire-pw-123",
                "role": "Operator",
            });
            let mut request = axum::http::Request::builder()
                .method("POST")
                .uri("/api/v1/users")
                .header("authorization", format!("Bearer {token}"))
                .header("content-type", "application/json")
                .header("x-forwarded-for", "203.0.113.77")
                .body(axum::body::Body::from(body.to_string()))
                .unwrap();
            // `PeerAddr`, not `SocketAddr`: the `ClientIp` extractor reads that type
            // (ADR-041). With the wrong type the peer is `None`, the harness path honors
            // X-Forwarded-For every time, and this test would miss the very spoofing it
            // guards against.
            request
                .extensions_mut()
                .insert(axum::extract::ConnectInfo(probe_tls::PeerAddr(peer)));
            common::raw(&app, request).await
        }
    };

    // Trusted peer (127.0.0.1): the untrusted hop in X-Forwarded-For is recorded.
    let trusted_peer = std::net::SocketAddr::from(([127, 0, 0, 1], 5000));
    let name = common::name("ipwire-t");
    let created = create_as(trusted_peer, name).await;
    assert_eq!(
        created.status,
        StatusCode::CREATED,
        "body = {}",
        created.body
    );
    let id = Uuid::parse_str(created.body["id"].as_str().unwrap()).unwrap();
    let rows = audit_rows(&fx.pool, id).await;
    assert_eq!(
        rows.first().map(|(_, ip)| ip.as_deref()),
        Some(Some("203.0.113.77")),
        "trusted peer must surface the forwarded client hop: {rows:?}"
    );

    // Untrusted peer: the same header is ignored and the peer is recorded.
    let untrusted_peer = std::net::SocketAddr::from(([198, 51, 100, 7], 6000));
    let name = common::name("ipwire-u");
    let created = create_as(untrusted_peer, name).await;
    assert_eq!(
        created.status,
        StatusCode::CREATED,
        "body = {}",
        created.body
    );
    let id = Uuid::parse_str(created.body["id"].as_str().unwrap()).unwrap();
    let rows = audit_rows(&fx.pool, id).await;
    assert_eq!(
        rows.first().map(|(_, ip)| ip.as_deref()),
        Some(Some("198.51.100.7")),
        "untrusted peer must ignore X-Forwarded-For: {rows:?}"
    );
}

/// `serve.rs` wiring smoke over a real socket.
///
/// The in-process harness has no peer, so it never passes through
/// `into_make_service_with_connect_info`. Serving over a real socket pins that
/// `ConnectInfo` carries the real peer address all the way to the audit
/// `ip_address`. `for_tests` trusts no proxy, so X-Forwarded-For is ignored and
/// the peer (127.0.0.1) must be recorded.
#[tokio::test]
async fn connect_info_wiring_records_real_socket_peer() {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let token = common::auth_token().await;

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind ephemeral port");
    let addr = listener.local_addr().expect("local addr");
    let app = fx.app.clone();
    // Wire it with the same peer type as `serve.rs`; that is what this test is
    // worth. With another type the extractor finds no peer and the forwarded header
    // would be recorded instead.
    tokio::spawn(async move {
        axum::serve(
            listener,
            app.into_make_service_with_connect_info::<probe_tls::PeerAddr>(),
        )
        .await
        .expect("serve");
    });

    let username = common::name("ipsock");
    let body = json!({
        "username": username,
        "password": "ipsock-pw-123",
        "role": "Operator",
    })
    .to_string();
    let request = format!(
        "POST /api/v1/users HTTP/1.1\r\n\
         Host: {addr}\r\n\
         Authorization: Bearer {token}\r\n\
         Content-Type: application/json\r\n\
         X-Forwarded-For: 203.0.113.99\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\r\n{body}",
        body.len()
    );

    // The timeout is required: a regression where the server stops honoring
    // `Connection: close` would leave `read_to_end` waiting forever and hang CI
    // instead of failing.
    let response = tokio::time::timeout(std::time::Duration::from_secs(10), async {
        let mut stream = tokio::net::TcpStream::connect(addr)
            .await
            .expect("connect to test server");
        stream.write_all(request.as_bytes()).await.expect("write");
        let mut response = Vec::new();
        stream.read_to_end(&mut response).await.expect("read");
        response
    })
    .await
    .expect("real-socket round-trip timed out (server no longer honors Connection: close?)");
    let response = String::from_utf8(response).expect("utf8 response");

    let (head, json_body) = response.split_once("\r\n\r\n").expect("header/body split");
    assert!(
        head.starts_with("HTTP/1.1 201"),
        "expected 201 Created over the real socket: {head}"
    );
    let created: Value = serde_json::from_str(json_body.trim()).expect("json body");
    let id = Uuid::parse_str(created["id"].as_str().expect("id")).expect("uuid");

    let rows = audit_rows(&fx.pool, id).await;
    assert_eq!(
        rows.first().map(|(_, ip)| ip.as_deref()),
        Some(Some("127.0.0.1")),
        "real-socket peer must reach the audit trail: {rows:?}"
    );
}
