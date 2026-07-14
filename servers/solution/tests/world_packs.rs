//! World Pack generation pipeline integration test (TASK-018).
//!
//! Gated on `TEST_DATABASE_URL` (skips when unset, like `crud.rs`).
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution
//! cargo test -p probe-solution-server --test world_packs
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

/// A minimal but valid world IR (`probe_world::WorldModel` shape).
fn sample_ir() -> Value {
    json!({
        "geometry": { "structures": [], "obstacles": [], "walkable_areas": [] },
        "semantic": {
            "zones": [],
            "equipments": [
                { "id": "charger-1", "equipment_type": "charger", "pose": { "x": 1.0, "y": 2.0, "theta": 0.0 } }
            ],
            "anchors": []
        },
        "operational": { "state_variables": {}, "initial_state": {}, "reservations": [] },
        "navigation": {
            "route_nodes": [
                { "id": "N1", "position": { "x": 0.0, "y": 0.0, "theta": 0.0 }, "constraints": [] },
                { "id": "N2", "position": { "x": 5.0, "y": 0.0, "theta": 0.0 }, "constraints": [] }
            ],
            "route_links": [
                { "id": "L1", "from": "N1", "to": "N2", "direction": "Bidirectional" }
            ]
        }
    })
}

async fn seed_layout(pool: &PgPool) -> Uuid {
    let name = format!("wp-test-{}", Uuid::new_v4().simple());
    sqlx::query_scalar("INSERT INTO layouts (name) VALUES ($1) RETURNING id")
        .bind(name)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn teardown(pool: &PgPool, layout_id: Uuid) {
    sqlx::query("DELETE FROM world_packs WHERE layout_id = $1")
        .bind(layout_id)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM layouts WHERE id = $1")
        .bind(layout_id)
        .execute(pool)
        .await
        .unwrap();
}

#[tokio::test]
async fn generate_then_fetch_and_reproducible_hash() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let layout_id = seed_layout(&fx.pool).await;
    let base = format!("/api/v1/layouts/{layout_id}/world-packs");

    // Generate -> 201 with a 64-char content hash.
    let (status, pack) = send(
        &fx.app,
        "POST",
        &base,
        Some(json!({ "world_ir": sample_ir() })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {pack}");
    let hash = pack["world_pack_hash"].as_str().unwrap().to_owned();
    assert_eq!(hash.len(), 64);
    let id = pack["id"].as_str().unwrap().to_owned();

    // Fetch by id.
    let (status, fetched) = send(&fx.app, "GET", &format!("/api/v1/world-packs/{id}"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(fetched["world_pack_hash"], hash);

    // Listed under the layout (paged envelope, TASK-058A).
    let (status, list) = send(&fx.app, "GET", &base, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list["items"].as_array().unwrap().len(), 1);
    assert_eq!(list["total"], 1);

    // Same IR + same layout -> same hash -> 409 (immutable, BR-SOL-07).
    let (status, _) = send(
        &fx.app,
        "POST",
        &base,
        Some(json!({ "world_ir": sample_ir() })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    teardown(&fx.pool, layout_id).await;
}

#[tokio::test]
async fn invalid_ir_is_rejected() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let layout_id = seed_layout(&fx.pool).await;
    let base = format!("/api/v1/layouts/{layout_id}/world-packs");

    // Duplicate equipment id -> world-model validation failure -> 422.
    let bad_ir = json!({
        "geometry": { "structures": [], "obstacles": [], "walkable_areas": [] },
        "semantic": {
            "zones": [],
            "equipments": [
                { "id": "dup", "equipment_type": "charger", "pose": { "x": 0.0, "y": 0.0, "theta": 0.0 } },
                { "id": "dup", "equipment_type": "door", "pose": { "x": 1.0, "y": 1.0, "theta": 0.0 } }
            ],
            "anchors": []
        },
        "operational": { "state_variables": {}, "initial_state": {}, "reservations": [] },
        "navigation": { "route_nodes": [], "route_links": [] }
    });
    let (status, _) = send(&fx.app, "POST", &base, Some(json!({ "world_ir": bad_ir }))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // Nothing was persisted.
    let (status, list) = send(&fx.app, "GET", &base, None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(list["items"].as_array().unwrap().is_empty());

    teardown(&fx.pool, layout_id).await;
}

#[tokio::test]
async fn unknown_layout_is_404() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let missing = Uuid::new_v4();
    let (status, _) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/layouts/{missing}/world-packs"),
        Some(json!({ "world_ir": sample_ir() })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
