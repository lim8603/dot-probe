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
async fn live_start_requires_passing_gate() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let sol = create_solution(&fx, "LIVE").await;
    let id = &sol.id;

    // No gate yet -> LIVE start refused (422).
    let (status, _) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/start"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // A gate that does not pass keeps it refused.
    let (status, _) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/promotion-gates"),
        Some(json!({ "replay_passed": true, "benchmark_passed": true })),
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

    // A fully-passing gate unblocks LIVE start.
    let (status, _) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/promotion-gates"),
        Some(json!({
            "replay_passed": true,
            "benchmark_passed": true,
            "contract_test_passed": true,
            "compatibility_passed": true
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, started) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/start"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(started["state"], "Running(Live)");

    // Cleanup.
    send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/stop"),
        None,
    )
    .await;
    send(&fx.app, "DELETE", &format!("/api/v1/solutions/{id}"), None).await;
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
