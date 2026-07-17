//! Solution Server end-to-end integration test (TASK-019).
//!
//! The other suites (`crud`, `lifecycle`, `ota`, `world_packs`) each exercise one
//! slice. This drives a single realistic flow across all of them — layout ->
//! World Pack -> baseline data -> solution -> promotion gate -> start/stop ->
//! OTA — so cross-entity wiring (a solution referencing a freshly generated
//! `world_pack_hash`, the LIVE gate path, and an OTA deploy in one run) is
//! covered.
//!
//! Gated on `TEST_DATABASE_URL` (skips when unset, like `crud.rs`).
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution
//! cargo test -p probe-solution-server --test e2e
//! ```

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use ed25519_dalek::{Signer as _, SigningKey};
use http_body_util::BodyExt as _;
use probe_solution_server::app::{AppState, build_router};
use probe_solution_server::config::OtaConfig;
use probe_solution_server::connect_and_migrate;
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt as _;
use uuid::Uuid;

mod common;

/// Seed shared with [`OtaConfig::for_tests`] so OTA signatures verify.
const SEED: [u8; 32] = [7u8; 32];

struct Fixture {
    app: Router,
    pool: PgPool,
}

async fn fixture() -> Option<Fixture> {
    let url = std::env::var("TEST_DATABASE_URL").ok()?;
    let pool = connect_and_migrate(&url)
        .await
        .expect("connect + migrate test database");
    let ota = OtaConfig::for_tests(std::env::temp_dir().join("probe-e2e-ota"));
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
    response(app, request).await
}

async fn response(app: &Router, request: Request<Body>) -> (StatusCode, Value) {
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
        "semantic": { "zones": [], "equipments": [], "anchors": [] },
        "operational": { "state_variables": {}, "initial_state": {}, "reservations": [] },
        "navigation": {
            "route_nodes": [
                { "id": "N1", "position": { "x": 0.0, "y": 0.0, "theta": 0.0 }, "constraints": [] }
            ],
            "route_links": []
        }
    })
}

/// Upload an OTA package over multipart and return (status, body).
async fn upload_package(app: &Router, file: &[u8], target: &str) -> (StatusCode, Value) {
    let signature = hex::encode(SigningKey::from_bytes(&SEED).sign(file).to_bytes());
    let boundary = "probe-e2e-boundary";
    let mut body = Vec::new();
    for (name, value) in [
        ("name", "agent-fw"),
        ("version", "1.0.0"),
        ("target_device_type", target),
        ("signature", signature.as_str()),
    ] {
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        body.extend_from_slice(
            format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes(),
        );
        body.extend_from_slice(value.as_bytes());
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        b"Content-Disposition: form-data; name=\"file\"; filename=\"fw.bin\"\r\n",
    );
    body.extend_from_slice(b"Content-Type: application/octet-stream\r\n\r\n");
    body.extend_from_slice(file);
    body.extend_from_slice(b"\r\n");
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());

    let token = common::auth_token().await;
    let request = Request::builder()
        .method("POST")
        .uri("/api/v1/sw-packages")
        .header(
            "content-type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .header("authorization", format!("Bearer {token}"))
        .body(Body::from(body))
        .unwrap();
    response(app, request).await
}

// RATIONALE: a single end-to-end flow that walks every MS-003 entity in order
// is inherently long; splitting it into smaller fns would obscure the one
// linear scenario this test exists to document.
#[allow(clippy::too_many_lines)]
#[tokio::test]
async fn full_solution_lifecycle_flow() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let api = "/api/v1";

    // 1. Register a layout.
    let (status, layout) = send(
        &fx.app,
        "POST",
        &format!("{api}/layouts"),
        Some(json!({ "name": format!("e2e-{}", Uuid::new_v4().simple()) })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "layout: {layout}");
    let layout_id = layout["id"].as_str().unwrap().to_owned();

    // 2. Generate the World Pack for that layout.
    let (status, pack) = send(
        &fx.app,
        "POST",
        &format!("{api}/layouts/{layout_id}/world-packs"),
        Some(json!({ "world_ir": sample_ir() })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "world pack: {pack}");
    let world_pack_hash = pack["world_pack_hash"].as_str().unwrap().to_owned();

    // 3. Register a robot model the solution will reference.
    let (status, model) = send(
        &fx.app,
        "POST",
        &format!("{api}/robot-models"),
        Some(json!({
            "name": "e2e-amr",
            "manufacturer": "probe",
            "robot_type": "AMR",
            "capabilities": ["NAVIGATION"]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "model: {model}");
    let model_id = model["id"].as_str().unwrap().to_owned();

    // 4. Create a LIVE solution referencing the generated World Pack.
    let (status, sol) = send(
        &fx.app,
        "POST",
        &format!("{api}/solutions"),
        Some(json!({
            "name": "e2e-solution",
            "layout_id": layout_id,
            "world_pack_hash": world_pack_hash,
            "robot_assignments": [{ "model_id": model_id, "count": 1 }],
            "environment_profile": "LIVE"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "solution: {sol}");
    let solution_id = sol["id"].as_str().unwrap().to_owned();
    assert_eq!(sol["state"], "Created");

    // 5. Starting a LIVE-profile draft is refused (422) — promotion is the
    //    only path to Running(Live).
    let (status, _) = send(
        &fx.app,
        "POST",
        &format!("{api}/solutions/{solution_id}/start"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // 6. Promote — the server evaluates the ADR-020 gate checks and switches
    //    the solution live atomically.
    let (status, outcome) = send(
        &fx.app,
        "POST",
        &format!("{api}/solutions/{solution_id}/promote"),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "promote: {outcome}");
    assert_eq!(outcome["promoted"], true);
    assert_eq!(outcome["solution"]["lifecycle"], "live");

    // 7. Now LIVE start succeeds, then stop.
    let (status, started) = send(
        &fx.app,
        "POST",
        &format!("{api}/solutions/{solution_id}/start"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(started["state"], "Running(Live)");

    let (status, stopped) = send(
        &fx.app,
        "POST",
        &format!("{api}/solutions/{solution_id}/stop"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(stopped["state"], "Stopped");

    // 8. OTA: upload a signed package and validate a deploy to the same type.
    let file = format!("e2e-fw-{}", Uuid::new_v4()).into_bytes();
    let (status, sw) = upload_package(&fx.app, &file, "agv-x").await;
    assert_eq!(status, StatusCode::CREATED, "sw package: {sw}");
    let sw_id = sw["id"].as_str().unwrap().to_owned();
    let sw_hash = sw["package_hash"].as_str().unwrap().to_owned();

    let (status, descriptor) = send(
        &fx.app,
        "POST",
        &format!("{api}/sw-packages/{sw_id}/deploy"),
        Some(json!({ "target_device_type": "agv-x" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "deploy: {descriptor}");
    assert_eq!(descriptor["status"], "validated");

    // 9. Teardown — the solution is live (delete-refused by design), so clean
    //    its rows directly; the rest via API where possible, then FK roots.
    let solution_uuid = Uuid::parse_str(&solution_id).unwrap();
    sqlx::query("DELETE FROM promotion_gates WHERE solution_id = $1")
        .bind(solution_uuid)
        .execute(&fx.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM audit_log WHERE target_type = 'solution' AND target_id = $1")
        .bind(solution_uuid)
        .execute(&fx.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM solutions WHERE id = $1")
        .bind(solution_uuid)
        .execute(&fx.pool)
        .await
        .unwrap();
    let (status, _) = send(
        &fx.app,
        "DELETE",
        &format!("{api}/sw-packages/{sw_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = send(
        &fx.app,
        "DELETE",
        &format!("{api}/robot-models/{model_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    // World Packs are immutable (no delete route) — clean directly, then layout.
    cleanup_sql(&fx.pool, &world_pack_hash, &layout_id, &sw_hash).await;
}

/// Remove the rows without a delete endpoint (World Pack is immutable) plus the
/// layout FK root, and belt-and-suspenders the OTA row in case a step bailed.
async fn cleanup_sql(pool: &PgPool, world_pack_hash: &str, layout_id: &str, sw_hash: &str) {
    let layout_uuid = Uuid::parse_str(layout_id).unwrap();
    sqlx::query("DELETE FROM sw_packages WHERE package_hash = $1")
        .bind(sw_hash)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM world_packs WHERE world_pack_hash = $1")
        .bind(world_pack_hash)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM layouts WHERE id = $1")
        .bind(layout_uuid)
        .execute(pool)
        .await
        .unwrap();
}
