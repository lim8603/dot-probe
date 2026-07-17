//! Solution lifecycle + promotion gate integration test (TASK-016).
//!
//! Gated on `TEST_DATABASE_URL` (skips when unset, like `crud.rs`).
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution
//! cargo test -p probe-solution-server --test lifecycle
//! ```

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt as _;
use probe_solution_server::app::{AppState, build_router};
use probe_solution_server::config::OtaConfig;
use probe_solution_server::connect_and_migrate;
use serde_json::{Value, json};
use sqlx::PgPool;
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

async fn send(app: &Router, method: &str, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
    let token = common::auth_token().await;
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header("authorization", format!("Bearer {token}"));
    let request = match body {
        Some(v) => request
            .header("content-type", "application/json")
            .body(Body::from(v.to_string()))
            .unwrap(),
        None => request.body(Body::empty()).unwrap(),
    };
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let value = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    };
    (status, value)
}

/// Insert a layout + immutable `world_pack` directly (those CRUD paths belong to
/// other tasks) and return the `world_pack_hash` a solution can reference.
async fn seed_world_pack(pool: &PgPool) -> String {
    let layout_id: Uuid =
        sqlx::query_scalar("INSERT INTO layouts (name) VALUES ('lifecycle-test') RETURNING id")
            .fetch_one(pool)
            .await
            .unwrap();
    let hash = format!("test-{}", Uuid::new_v4().simple());
    sqlx::query(
        "INSERT INTO world_packs (layout_id, world_pack_hash, manifest, world_ir)
         VALUES ($1, $2, '{}', '{}')",
    )
    .bind(layout_id)
    .bind(&hash)
    .execute(pool)
    .await
    .unwrap();
    hash
}

/// A created solution plus the seed it owns, so the test can tear everything down.
struct Sol {
    id: String,
    hash: String,
}

async fn create_solution(fx: &Fixture, profile: &str) -> Sol {
    let hash = seed_world_pack(&fx.pool).await;
    let layout_id: Uuid =
        sqlx::query_scalar("SELECT layout_id FROM world_packs WHERE world_pack_hash = $1")
            .bind(&hash)
            .fetch_one(&fx.pool)
            .await
            .unwrap();
    let (status, sol) = send(
        &fx.app,
        "POST",
        "/api/v1/solutions",
        Some(json!({
            "name": "lifecycle-sol",
            "layout_id": layout_id,
            "world_pack_hash": hash,
            "environment_profile": profile,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {sol}");
    assert_eq!(sol["state"], "Created");
    Sol {
        id: sol["id"].as_str().unwrap().to_owned(),
        hash,
    }
}

/// Remove the seeded `world_pack` + layout (the solution must already be deleted).
async fn teardown_seed(pool: &PgPool, hash: &str) {
    let layout_id: Option<Uuid> = sqlx::query_scalar(
        "DELETE FROM world_packs WHERE world_pack_hash = $1 RETURNING layout_id",
    )
    .bind(hash)
    .fetch_optional(pool)
    .await
    .unwrap();
    if let Some(layout_id) = layout_id {
        sqlx::query("DELETE FROM layouts WHERE id = $1")
            .bind(layout_id)
            .execute(pool)
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn start_stop_simulation_cycle() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let sol = create_solution(&fx, "SIMULATION").await;
    let id = &sol.id;

    // Start -> Running(Simulation).
    let (status, started) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/start"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(started["state"], "Running(Simulation)");

    // Starting again while running -> 409.
    let (status, _) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/start"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Profile change blocked while running (BR-SOL-02) -> 409.
    let (status, _) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{id}/environment-profile"),
        Some(json!({ "profile": "LIVE" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Delete blocked while running (BR-SOL-01) -> 409.
    let (status, _) = send(&fx.app, "DELETE", &format!("/api/v1/solutions/{id}"), None).await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Stop -> Stopped.
    let (status, stopped) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/stop"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(stopped["state"], "Stopped");

    // Now profile change is allowed.
    let (status, _) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{id}/environment-profile"),
        Some(json!({ "profile": "CANARY" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // And delete succeeds once stopped.
    let (status, _) = send(&fx.app, "DELETE", &format!("/api/v1/solutions/{id}"), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    teardown_seed(&fx.pool, &sol.hash).await;
}

#[tokio::test]
async fn live_start_requires_live_lifecycle() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let sol = create_solution(&fx, "LIVE").await;
    let id = &sol.id;

    // A LIVE-profile draft cannot start — promotion is the only path to
    // Running(Live) (gate rows are audit records, not an authorization bit).
    let (status, _) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/start"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // Even a manually recorded all-green gate does not unblock start.
    let (status, _) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/promotion-gates"),
        Some(json!({
            "replay_passed": true,
            "benchmark_passed": true,
            "contract_test_passed": true,
            "compatibility_passed": true,
            "layout_integrity_passed": true
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, _) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/start"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // Promote -> live -> Running(Live).
    let (status, outcome) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/promote"),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {outcome}");
    assert_eq!(outcome["promoted"], true);
    let (status, started) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/start"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(started["state"], "Running(Live)");

    // A failed later promote attempt on some other draft must not affect this
    // one; and stopping + restarting live still works (no gate re-check).
    send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/stop"),
        None,
    )
    .await;
    let (status, restarted) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/start"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(restarted["state"], "Running(Live)");

    // Cleanup (live refuses API delete by design).
    send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/stop"),
        None,
    )
    .await;
    sql_cleanup(&fx.pool, &[id]).await;
    teardown_seed(&fx.pool, &sol.hash).await;
}

/// Create a second solution on the same layout/world-pack as `hash`.
async fn create_solution_on(fx: &Fixture, hash: &str, name: &str) -> String {
    let layout_id: Uuid =
        sqlx::query_scalar("SELECT layout_id FROM world_packs WHERE world_pack_hash = $1")
            .bind(hash)
            .fetch_one(&fx.pool)
            .await
            .unwrap();
    let (status, sol) = send(
        &fx.app,
        "POST",
        "/api/v1/solutions",
        Some(json!({
            "name": name,
            "layout_id": layout_id,
            "world_pack_hash": hash,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {sol}");
    sol["id"].as_str().unwrap().to_owned()
}

/// Raw-SQL teardown for promotion tests — live solutions refuse API deletion
/// by design, so tests clean their rows (gates, audit trail, solution) directly.
async fn sql_cleanup(pool: &PgPool, solution_ids: &[&str]) {
    for id in solution_ids {
        let id = Uuid::parse_str(id).unwrap();
        sqlx::query("DELETE FROM promotion_gates WHERE solution_id = $1")
            .bind(id)
            .execute(pool)
            .await
            .unwrap();
        sqlx::query("DELETE FROM audit_log WHERE target_type = 'solution' AND target_id = $1")
            .bind(id)
            .execute(pool)
            .await
            .unwrap();
        sqlx::query("DELETE FROM solutions WHERE id = $1")
            .bind(id)
            .execute(pool)
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn promote_switches_the_single_live_solution() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let sol_a = create_solution(&fx, "SIMULATION").await;
    let a = &sol_a.id;
    let b = create_solution_on(&fx, &sol_a.hash, "lifecycle-sol-b").await;

    // Fresh solutions are drafts.
    let (_, row) = send(&fx.app, "GET", &format!("/api/v1/solutions/{a}"), None).await;
    assert_eq!(row["lifecycle"], "draft");

    // Promote A — server-evaluated checks pass (pack belongs to layout, no SW
    // pins), so it goes live and the profile flips to LIVE.
    let (status, outcome) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{a}/promote"),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {outcome}");
    assert_eq!(outcome["promoted"], true);
    assert_eq!(outcome["solution"]["lifecycle"], "live");
    assert_eq!(outcome["solution"]["environment_profile"], "LIVE");
    assert_eq!(outcome["gate"]["layout_integrity_passed"], true);
    assert_eq!(outcome["gate"]["force_approved"], false);

    // Promoting A again -> 409 (already live).
    let (status, _) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{a}/promote"),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Promote B on the same layout — the switch retires A atomically.
    let (status, outcome) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{b}/promote"),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {outcome}");
    assert_eq!(outcome["promoted"], true);
    let (_, row_a) = send(&fx.app, "GET", &format!("/api/v1/solutions/{a}"), None).await;
    assert_eq!(row_a["lifecycle"], "retired");

    // A retired solution cannot start...
    let (status, _) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{a}/start"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // ...while B (the current live) is RUNNING, the switch is refused — a
    // running live must be stopped before it can be displaced.
    let (status, _) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{b}/start"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{a}/promote"),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{b}/stop"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // ...but promoting it again is the rollback path: B retires, A is live.
    let (status, outcome) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{a}/promote"),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {outcome}");
    assert_eq!(outcome["solution"]["lifecycle"], "live");
    let (_, row_b) = send(&fx.app, "GET", &format!("/api/v1/solutions/{b}"), None).await;
    assert_eq!(row_b["lifecycle"], "retired");

    // Deleting the live solution is refused (ADR-022 single live connection).
    let (status, _) = send(&fx.app, "DELETE", &format!("/api/v1/solutions/{a}"), None).await;
    assert_eq!(status, StatusCode::CONFLICT);

    sql_cleanup(&fx.pool, &[a, &b]).await;
    teardown_seed(&fx.pool, &sol_a.hash).await;
}

#[tokio::test]
async fn promote_integrity_failure_persists_gate_and_allows_force() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    // Pack from one layout pinned against a *different* layout — the layout
    // integrity check must fail.
    let hash_a = seed_world_pack(&fx.pool).await;
    let hash_b = seed_world_pack(&fx.pool).await;
    let layout_b: Uuid =
        sqlx::query_scalar("SELECT layout_id FROM world_packs WHERE world_pack_hash = $1")
            .bind(&hash_b)
            .fetch_one(&fx.pool)
            .await
            .unwrap();
    let (status, sol) = send(
        &fx.app,
        "POST",
        "/api/v1/solutions",
        Some(json!({
            "name": "integrity-mismatch",
            "layout_id": layout_b,
            "world_pack_hash": hash_a,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {sol}");
    let id = sol["id"].as_str().unwrap().to_owned();

    // Not forced -> outcome carries the failing gate, no transition.
    let (status, outcome) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/promote"),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {outcome}");
    assert_eq!(outcome["promoted"], false);
    assert_eq!(outcome["gate"]["layout_integrity_passed"], false);
    assert_eq!(outcome["solution"]["lifecycle"], "draft");

    // Force without a reason -> 422 (BR-SOL-03).
    let (status, _) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/promote"),
        Some(json!({ "force_approved": true })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // Re-pin to a pack of a *different* layout is refused at write time (422)
    // — the integrity invariant is enforced where the pin changes, not only
    // at the gate. (The solution's layout is layout_b; hash_a is layout_a's.)
    let (status, _) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{id}"),
        Some(json!({ "name": "integrity-mismatch", "world_pack_hash": hash_a })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // Force with a reason -> promoted despite the failing check.
    let (status, outcome) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/promote"),
        Some(json!({ "force_approved": true, "force_reason": "override for test" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {outcome}");
    assert_eq!(outcome["promoted"], true);
    assert_eq!(outcome["gate"]["force_approved"], true);
    assert_eq!(outcome["solution"]["lifecycle"], "live");

    sql_cleanup(&fx.pool, &[&id]).await;
    teardown_seed(&fx.pool, &hash_a).await;
    teardown_seed(&fx.pool, &hash_b).await;
}

#[tokio::test]
async fn live_definition_is_immutable_except_assignments() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let sol = create_solution(&fx, "SIMULATION").await;
    let id = &sol.id;
    let (status, _) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/promote"),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // Definition update on a live solution -> 409 (clone to modify).
    let (status, _) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{id}"),
        Some(json!({ "name": "renamed" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Robot assignments stay writable on live (operational mapping).
    let (status, row) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{id}/robot-assignments"),
        Some(json!({ "robot_assignments": [{ "model": "AMR-L200", "instances": ["R-1"] }] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {row}");
    assert_eq!(row["robot_assignments"][0]["model"], "AMR-L200");

    // The environment profile is promotion-managed after draft -> 409.
    let (status, _) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{id}/environment-profile"),
        Some(json!({ "profile": "SIMULATION" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Clone keeps the pins and comes back as an editable draft.
    let (status, copy) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/clone"),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {copy}");
    assert_eq!(copy["lifecycle"], "draft");
    assert_eq!(copy["state"], "Created");
    assert_eq!(copy["world_pack_hash"], sol.hash);
    assert_eq!(copy["name"], "lifecycle-sol (copy)");
    let copy_id = copy["id"].as_str().unwrap().to_owned();
    let (status, _) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{copy_id}"),
        Some(json!({ "name": "renamed-copy" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    sql_cleanup(&fx.pool, &[id, &copy_id]).await;
    teardown_seed(&fx.pool, &sol.hash).await;
}

#[tokio::test]
async fn history_records_lifecycle_transitions() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let sol = create_solution(&fx, "SIMULATION").await;
    let id = &sol.id;

    send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/start"),
        None,
    )
    .await;
    send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/stop"),
        None,
    )
    .await;
    let (status, _) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/promote"),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, entries) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/solutions/{id}/history"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {entries}");
    let actions: Vec<&str> = entries
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["action"].as_str().unwrap())
        .collect();
    // Newest first.
    assert_eq!(
        actions,
        vec!["solution.promote", "solution.stop", "solution.start"]
    );
    assert!(entries[0]["user_id"].is_string(), "actor recorded");

    // Unknown solution -> 404 rather than an empty list.
    let (status, _) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/solutions/{}/history", Uuid::new_v4()),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    sql_cleanup(&fx.pool, &[id]).await;
    teardown_seed(&fx.pool, &sol.hash).await;
}

#[tokio::test]
async fn promote_requires_administrator_role() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let sol = create_solution(&fx, "SIMULATION").await;
    let id = &sol.id;

    // Seed an Operator and log in as them.
    let hash = bcrypt::hash("operator-pw", 4).unwrap();
    sqlx::query(
        "INSERT INTO users (username, password_hash, role)
         VALUES ('test-operator', $1, 'Operator')
         ON CONFLICT (username) DO UPDATE
           SET password_hash = EXCLUDED.password_hash, state = 'Active',
               failed_login_count = 0, locked_until = NULL",
    )
    .bind(&hash)
    .execute(&fx.pool)
    .await
    .unwrap();
    let request = Request::builder()
        .method("POST")
        .uri("/api/v1/auth/login")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({ "username": "test-operator", "password": "operator-pw" }).to_string(),
        ))
        .unwrap();
    let response = fx.app.clone().oneshot(request).await.unwrap();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let token: Value = serde_json::from_slice(&bytes).unwrap();
    let operator_token = token["access_token"].as_str().unwrap();

    let request = Request::builder()
        .method("POST")
        .uri(format!("/api/v1/solutions/{id}/promote"))
        .header("authorization", format!("Bearer {operator_token}"))
        .header("content-type", "application/json")
        .body(Body::from(json!({}).to_string()))
        .unwrap();
    let response = fx.app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);

    // The manual gate record is equally Administrator-only — otherwise any
    // authenticated user could self-assert an all-green gate.
    let request = Request::builder()
        .method("POST")
        .uri(format!("/api/v1/solutions/{id}/promotion-gates"))
        .header("authorization", format!("Bearer {operator_token}"))
        .header("content-type", "application/json")
        .body(Body::from(json!({ "replay_passed": true }).to_string()))
        .unwrap();
    let response = fx.app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);

    sql_cleanup(&fx.pool, &[id]).await;
    teardown_seed(&fx.pool, &sol.hash).await;
}

#[tokio::test]
async fn force_approval_requires_reason() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let sol = create_solution(&fx, "SIMULATION").await;
    let id = &sol.id;

    // force_approved without a reason -> 422 (BR-SOL-03).
    let (status, _) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/promotion-gates"),
        Some(json!({ "force_approved": true })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // With a reason it is accepted and the gate passes.
    let (status, gate) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/promotion-gates"),
        Some(json!({ "force_approved": true, "force_reason": "manual override for demo" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(gate["force_approved"], true);
    assert!(gate["approved_at"].is_string());

    // Cleanup.
    send(&fx.app, "DELETE", &format!("/api/v1/solutions/{id}"), None).await;
    teardown_seed(&fx.pool, &sol.hash).await;
}
