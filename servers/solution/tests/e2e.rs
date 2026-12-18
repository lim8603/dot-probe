//! Solution Server end-to-end integration test.
//!
//! The other suites (`crud`, `lifecycle`, `ota`, `world_packs`) each exercise one
//! area. This drives a single flow across them: map -> background version ->
//! baseline data -> solution -> overlay -> promotion -> start/stop -> OTA, so the
//! cross-entity wiring (promotion assembling the World Pack on the pinned version,
//! the LIVE start path, and an OTA deploy validation) is covered in one run.
//!
//! Gated on `TEST_DATABASE_URL` (skips when unset, like `crud.rs`).
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution_test
//! cargo test -p probe-solution-server --test e2e
//! ```
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use ed25519_dalek::{Signer as _, SigningKey};
use probe_solution_server::config::OtaConfig;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

mod common;
use common::{Fixture, send};

/// Seed shared with [`OtaConfig::for_tests`] so OTA signatures verify.
const SEED: [u8; 32] = [7u8; 32];

async fn fixture() -> Option<Fixture> {
    common::fixture_with_ota(OtaConfig::for_tests(
        std::env::temp_dir().join("probe-e2e-ota"),
    ))
    .await
}

/// Creates a software package, then uploads one signed OS build under it.
///
/// Returns the release detail; the package id is its `package_id`.
async fn upload_package(app: &Router, file: &[u8], target: &str) -> (StatusCode, Value) {
    let dev = common::developer_token().await;
    let pkg_request = Request::builder()
        .method("POST")
        .uri("/api/v1/sw-packages")
        .header("content-type", "application/json")
        .header("authorization", format!("Bearer {dev}"))
        .body(Body::from(
            json!({ "name": common::name("e2e-fw"), "target_device_type": target }).to_string(),
        ))
        .unwrap();
    let pkg = common::raw(app, pkg_request).await;
    assert_eq!(pkg.status, StatusCode::CREATED, "sw package: {}", pkg.body);
    let package_id = pkg.body["id"].as_str().unwrap().to_owned();

    let signature = hex::encode(SigningKey::from_bytes(&SEED).sign(file).to_bytes());
    let boundary = "probe-e2e-boundary";
    let mut body = Vec::new();
    for (name, value) in [
        ("package_id", package_id.as_str()),
        ("version", "1.0.0"),
        ("os", "linux"),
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

    // Catalog registration is Developer-only: the suite's Administrator identity
    // would be refused here.
    let token = common::developer_token().await;
    let request = Request::builder()
        .method("POST")
        .uri("/api/v1/sw-releases")
        .header(
            "content-type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .header("authorization", format!("Bearer {token}"))
        .body(Body::from(body))
        .unwrap();
    let reply = common::raw(app, request).await;
    (reply.status, reply.body)
}

// A single end-to-end flow is inherently long; splitting it into smaller fns
// would obscure the one linear scenario this test documents.
#[allow(clippy::too_many_lines)]
#[tokio::test]
async fn full_solution_lifecycle_flow() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let api = "/api/v1";

    // 1. Register a map.
    let (status, map) = send(
        &fx.app,
        "POST",
        &format!("{api}/maps"),
        Some(json!({ "name": format!("e2e-{}", Uuid::new_v4().simple()) })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "map: {map}");
    let map_id = map["id"].as_str().unwrap().to_owned();

    // 2. Publish one background version, seeded straight into the table (the
    //    import pipeline has its own suite in `map_versions`). Promotion assembles
    //    the World Pack on this version (ADR-067).
    let map_uuid = Uuid::parse_str(&map_id).unwrap();
    common::seed_map_version(&fx.pool, map_uuid, 1).await;

    // 3. Register a robot model the solution will reference.
    let (status, model) = send(
        &fx.app,
        "POST",
        &format!("{api}/robot-models"),
        Some(json!({
            "name": "e2e-amr",
            "robot_type": "AMR",
            "capabilities": ["navigation"],
            // A driving model without deviation limits does not promote.
            "path_deviation_mm": 500,
            "heading_deviation_deg": 45
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "model: {model}");
    let model_id = model["id"].as_str().unwrap().to_owned();
    let (status, unit) = send(
        &fx.app,
        "POST",
        &format!("{api}/robot-instances"),
        Some(json!({ "model_id": model_id, "serial_number": common::name("e2e-amr") })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "unit: {unit}");
    let unit_id = unit["id"].as_str().unwrap().to_owned();

    // 4. Create a LIVE solution on that map with the one robot assigned.
    let (status, sol) = send(
        &fx.app,
        "POST",
        &format!("{api}/solutions"),
        Some(json!({
            "name": common::name("solution"),
            "map_id": map_id,
            "robot_assignments": [{ "model_id": model_id, "instances": [unit_id] }],
            "environment_profile": "LIVE"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "solution: {sol}");
    let solution_id = sol["id"].as_str().unwrap().to_owned();
    assert_eq!(sol["state"], "Created");

    // 5. Starting a LIVE-profile draft is refused (422) — promotion is the
    //    only path to Running(Live).
    common::retire_dead_live_addresses(&fx.pool).await;
    common::claim_solution_addresses(&fx.pool, &solution_id).await;
    let (status, refused) = send(
        &fx.app,
        "POST",
        &format!("{api}/solutions/{solution_id}/start"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "start: {refused}");

    // 5b. Save an overlay: the layout gate requires a structurally valid layout
    //     before the solution can go live, with a node for the one robot to stand on.
    let (status, _) = send(
        &fx.app,
        "PUT",
        &format!("{api}/solutions/{solution_id}/overlay"),
        Some(json!({ "data": common::promotable_overlay() })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "seed overlay");

    // 6. Promote — the server evaluates the ADR-020 gate checks and switches
    //    the solution live atomically.
    common::ensure_live_fleet(&fx.pool, &solution_id).await;
    let (status, outcome) = send(
        &fx.app,
        "POST",
        &format!("{api}/solutions/{solution_id}/promote"),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "promote: {outcome}");
    assert_eq!(outcome["promoted"], true);
    // ADR-067: the live solution now carries the pack promotion assembled.
    let world_pack_hash = outcome["solution"]["world_pack_hash"]
        .as_str()
        .expect("promotion produces the world pack")
        .to_owned();
    assert_eq!(world_pack_hash.len(), 64, "{outcome}");
    assert_eq!(outcome["solution"]["lifecycle"], "live");

    // 7. Now LIVE start succeeds, then stop.
    common::retire_dead_live_addresses(&fx.pool).await;
    common::claim_solution_addresses(&fx.pool, &solution_id).await;
    let (status, started) = send(
        &fx.app,
        "POST",
        &format!("{api}/solutions/{solution_id}/start"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "start: {started}");
    assert_eq!(started["state"], "Running(Live)");

    let (status, stopped) = send(
        &fx.app,
        "POST",
        &format!("{api}/solutions/{solution_id}/stop"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "stop: {stopped}");
    assert_eq!(stopped["state"], "Stopped");

    // 8. OTA: upload a signed package and validate a deploy to the same type.
    let file = format!("e2e-fw-{}", Uuid::new_v4()).into_bytes();
    let (status, sw) = upload_package(&fx.app, &file, "robot_controller").await;
    assert_eq!(status, StatusCode::CREATED, "sw package: {sw}");
    let sw_id = sw["id"].as_str().unwrap().to_owned();
    let sw_package_id = sw["package_id"].as_str().unwrap().to_owned();
    let sw_hash = sw["artifacts"][0]["package_hash"]
        .as_str()
        .unwrap()
        .to_owned();

    let (status, descriptor) = send(
        &fx.app,
        "POST",
        &format!("{api}/sw-releases/{sw_id}/deploy"),
        Some(json!({ "os": "linux" })),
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
    // Taking it off the shelf is the same rung as putting it there: Developer.
    // Order matters: a release holds its package through RESTRICT, so the release
    // leaves first.
    let dev = common::developer_token().await;
    for uri in [
        format!("{api}/sw-releases/{sw_id}"),
        format!("{api}/sw-packages/{sw_package_id}"),
    ] {
        let reply = common::request(
            &fx.app,
            "DELETE",
            &uri,
            None,
            common::Opts {
                token: Some(&dev),
                ..common::Opts::default()
            },
        )
        .await;
        assert_eq!(
            reply.status,
            StatusCode::NO_CONTENT,
            "{uri}: {}",
            reply.body
        );
    }
    // The unit holds the model (FK) — it leaves first.
    let (status, _) = send(
        &fx.app,
        "DELETE",
        &format!("{api}/robot-instances/{unit_id}"),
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

    // World Packs are immutable (no delete route) — clean directly, then map.
    cleanup_sql(&fx.pool, &world_pack_hash, &map_id, &sw_hash).await;
}

/// Remove the rows without a delete endpoint (World Pack is immutable) plus the
/// map FK root, and belt-and-suspenders the OTA row in case a step bailed.
async fn cleanup_sql(pool: &PgPool, world_pack_hash: &str, map_id: &str, sw_hash: &str) {
    let map_uuid = Uuid::parse_str(map_id).unwrap();
    sqlx::query("DELETE FROM sw_release_artifacts WHERE package_hash = $1")
        .bind(sw_hash)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM world_packs WHERE world_pack_hash = $1")
        .bind(world_pack_hash)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM maps WHERE id = $1")
        .bind(map_uuid)
        .execute(pool)
        .await
        .unwrap();
}
