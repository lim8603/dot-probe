//! Governance sweep integration test (#101 — TASK-153/154 + #097 B1/B2/B3/B4).
//!
//! Covers the server-side role tiers (write/operate mirror of the client RBAC
//! matrix), the users guards (self-delete), token-derived `maps.created_by`,
//! audit-trail coverage for user management and WI approval transitions
//! (including `ip_address`), transition If-Match/ETag, and
//! `robot_instances.seed_pose`.
//!
//! Gated on `TEST_DATABASE_URL` (skips when unset, like `crud.rs`).
//!
//! Not covered here: the "last admin-capable account" delete/demote guard —
//! triggering it needs a users table with exactly one admin, which a shared
//! test database cannot safely reach. The atomic SQL predicate is exercised
//! implicitly (deletes of non-last admins still match rows).

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt as _;
use probe_solution_server::app::{AppState, build_router};
use probe_solution_server::config::OtaConfig;
use probe_solution_server::connect_and_migrate;
use serde_json::{Value, json};
use sqlx::PgPool;
use tokio::sync::OnceCell;
use tower::ServiceExt as _;
use uuid::Uuid;

mod common;

struct Fixture {
    app: Router,
    pool: PgPool,
}

async fn fixture() -> Option<Fixture> {
    let url = std::env::var("TEST_DATABASE_URL").ok()?;
    let pool = connect_and_migrate(&url)
        .await
        .expect("connect + migrate test database");
    let ota = OtaConfig::for_tests(std::env::temp_dir());
    let app = build_router(AppState {
        pool: pool.clone(),
        ota,
        auth: probe_solution_server::config::AuthConfig::for_tests(),
    });
    Some(Fixture { app, pool })
}

// --- role tokens -----------------------------------------------------------

static OPERATOR_TOKEN: OnceCell<String> = OnceCell::const_new();
static MANAGER_TOKEN: OnceCell<String> = OnceCell::const_new();

/// Seed a user with `role` directly (the gated create endpoint is what we are
/// testing) and log in, mirroring `common::auth_token` for non-admin roles.
async fn role_token(fx: &Fixture, username: &str, role: &str) -> String {
    let hash = bcrypt::hash("test-role-pw", 4).expect("hash pw");
    sqlx::query(
        "INSERT INTO users (username, password_hash, role)
         VALUES ($1, $2, $3)
         ON CONFLICT (username) DO UPDATE
           SET password_hash = EXCLUDED.password_hash, role = EXCLUDED.role,
               state = 'Active', failed_login_count = 0, locked_until = NULL",
    )
    .bind(username)
    .bind(&hash)
    .bind(role)
    .execute(&fx.pool)
    .await
    .expect("seed role user");
    let request = Request::builder()
        .method("POST")
        .uri("/api/v1/auth/login")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({ "username": username, "password": "test-role-pw" }).to_string(),
        ))
        .unwrap();
    let response = fx.app.clone().oneshot(request).await.unwrap();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let value: Value = serde_json::from_slice(&bytes).expect("login json");
    value["access_token"].as_str().expect("token").to_owned()
}

async fn operator_token(fx: &Fixture) -> String {
    OPERATOR_TOKEN
        .get_or_init(|| role_token(fx, "test-gov-operator", "Operator"))
        .await
        .clone()
}

async fn manager_token(fx: &Fixture) -> String {
    MANAGER_TOKEN
        .get_or_init(|| role_token(fx, "test-gov-manager", "Manager"))
        .await
        .clone()
}

// --- request helper --------------------------------------------------------

struct Reply {
    status: StatusCode,
    etag: Option<String>,
    body: Value,
}

/// Like the other suites' `send`, plus: explicit token, optional `If-Match`,
/// optional `X-Forwarded-For` (audit ip), and the response `ETag` header.
async fn send_as(
    app: &Router,
    token: &str,
    method: &str,
    uri: &str,
    body: Option<Value>,
    if_match: Option<&str>,
    forwarded_for: Option<&str>,
) -> Reply {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header("authorization", format!("Bearer {token}"));
    if let Some(tag) = if_match {
        request = request.header("if-match", tag);
    }
    if let Some(ip) = forwarded_for {
        request = request.header("x-forwarded-for", ip);
    }
    let request = match body {
        Some(v) => request
            .header("content-type", "application/json")
            .body(Body::from(v.to_string()))
            .unwrap(),
        None => request.body(Body::empty()).unwrap(),
    };
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let etag = response
        .headers()
        .get("etag")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let body = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    };
    Reply { status, etag, body }
}

async fn admin(app: &Router, method: &str, uri: &str, body: Option<Value>) -> Reply {
    let token = common::auth_token().await;
    send_as(app, &token, method, uri, body, None, None).await
}

/// The seeded admin's user id (for `created_by` / self-delete assertions).
async fn admin_user_id(pool: &PgPool) -> Uuid {
    sqlx::query_scalar("SELECT id FROM users WHERE username = 'test-admin'")
        .fetch_one(pool)
        .await
        .expect("test-admin exists")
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
/// every authenticated role (#101 tier middleware).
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
/// definition writes stay write-tier; transition responses carry an `ETag`
/// (TASK-154 ⑥) and honor If-Match (#097 B4).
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

    // Seed a map + world pack directly (same idiom as lifecycle.rs).
    let map_id: Uuid =
        sqlx::query_scalar("INSERT INTO maps (name) VALUES ('gov-tier-map') RETURNING id")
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

    // Manager cannot create a solution (definition write)...
    let body = json!({ "name": "gov-sol", "map_id": map_id, "world_pack_hash": hash });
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
    let start_etag = started.etag.expect("transition response carries an ETag");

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
    assert!(stopped.etag.is_some());
    assert_ne!(stopped.etag, Some(start_etag));

    // Idempotent no-op: stopping again must not bump the version (a semantic
    // no-op would invalidate every other client's cached ETag — #101 Sage).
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
    assert_eq!(noop.etag, stopped.etag, "no-op stop must keep the version");

    let gone = admin(&fx.app, "DELETE", &format!("/api/v1/solutions/{id}"), None).await;
    assert_eq!(gone.status, StatusCode::NO_CONTENT, "body = {}", gone.body);
}

/// `maps.created_by` derives from the caller's token; a body-supplied value is
/// ignored and updates never touch it (#097 B2).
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

/// Self-delete is refused server-side (#088 carry-over), and user management
/// writes an audit trail with the forwarded client ip (#097 B1 + B3).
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
            "username": format!("gov-audit-{}", &Uuid::new_v4().simple().to_string()[..8]),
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

    // A garbage/oversized X-Forwarded-For must never break the mutation —
    // the hop is dropped unless it parses as a real IP (#101 Sage: an
    // unvalidated 50-char value aborted the audited transaction with a 500).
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

/// WI approval transitions honor If-Match (#097 B4) and land in the audit
/// trail (#097 B1).
#[tokio::test]
async fn wi_transitions_if_match_and_audit() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    let created = admin(
        &fx.app,
        "POST",
        "/api/v1/work-instructions",
        Some(json!({ "name": "gov-wi", "steps": [] })),
    )
    .await;
    assert_eq!(
        created.status,
        StatusCode::CREATED,
        "body = {}",
        created.body
    );
    let id = created.body["pack"]["id"].as_str().unwrap().to_owned();
    let pack_id: Uuid = id.parse().unwrap();

    // Fetch the current ETag, then submit with it.
    let fetched = admin(
        &fx.app,
        "GET",
        &format!("/api/v1/work-instructions/{id}"),
        None,
    )
    .await;
    let etag = fetched.etag.expect("pack ETag");
    let token = common::auth_token().await;
    let submitted = send_as(
        &fx.app,
        &token,
        "POST",
        &format!("/api/v1/work-instructions/{id}/submit"),
        None,
        Some(&etag),
        None,
    )
    .await;
    assert_eq!(
        submitted.status,
        StatusCode::OK,
        "body = {}",
        submitted.body
    );

    // The pre-submit ETag is now stale — approve with it = 412.
    let stale = send_as(
        &fx.app,
        &token,
        "POST",
        &format!("/api/v1/work-instructions/{id}/approve"),
        None,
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

    // Fresh ETag approves.
    let fresh = submitted.etag.expect("submit response carries an ETag");
    let approved = send_as(
        &fx.app,
        &token,
        "POST",
        &format!("/api/v1/work-instructions/{id}/approve"),
        None,
        Some(&fresh),
        None,
    )
    .await;
    assert_eq!(approved.status, StatusCode::OK, "body = {}", approved.body);

    let rows = audit_rows(&fx.pool, pack_id).await;
    let actions: Vec<&str> = rows.iter().map(|r| r.0.as_str()).collect();
    assert!(
        actions.contains(&"work_instruction.submit"),
        "actions = {actions:?}"
    );
    assert!(
        actions.contains(&"work_instruction.approve"),
        "actions = {actions:?}"
    );
}

/// `seed_pose` persists through create/update, validates shape (422), and
/// clears back to NULL (TASK-154 ②).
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
            "manufacturer": "probe",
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
