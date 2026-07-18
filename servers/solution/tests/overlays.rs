//! Solution overlay integration tests (TASK-059A, ADR-020 축1).
//!
//! Gated on `TEST_DATABASE_URL` (skips when unset, like `crud.rs`).
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution
//! cargo test -p probe-solution-server --test overlays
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
    let app = build_router(AppState {
        pool: pool.clone(),
        ota: OtaConfig::for_tests(std::env::temp_dir()),
        auth: probe_solution_server::config::AuthConfig::for_tests(),
    });
    Some(Fixture { app, pool })
}

/// Like `lifecycle::send` but surfaces the `ETag` so the optimistic-lock path
/// can be exercised end to end.
async fn send(
    app: &Router,
    method: &str,
    uri: &str,
    body: Option<Value>,
    if_match: Option<&str>,
) -> (StatusCode, Value, Option<String>) {
    let token = common::auth_token().await;
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header("authorization", format!("Bearer {token}"));
    if let Some(etag) = if_match {
        request = request.header("if-match", etag);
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
    let value = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    };
    (status, value, etag)
}

struct Seed {
    solution_id: String,
    hash: String,
}

async fn seed_solution(fx: &Fixture) -> Seed {
    let map_id: Uuid =
        sqlx::query_scalar("INSERT INTO maps (name) VALUES ('overlay-test') RETURNING id")
            .fetch_one(&fx.pool)
            .await
            .unwrap();
    let hash = format!("ovl-{}", Uuid::new_v4().simple());
    sqlx::query(
        "INSERT INTO world_packs (map_id, world_pack_hash, manifest, world_ir)
         VALUES ($1, $2, '{}', '{}')",
    )
    .bind(map_id)
    .bind(&hash)
    .execute(&fx.pool)
    .await
    .unwrap();

    let (status, sol, _) = send(
        &fx.app,
        "POST",
        "/api/v1/solutions",
        Some(json!({
            "name": format!("overlay-sol-{}", Uuid::new_v4().simple()),
            "map_id": map_id,
            "world_pack_hash": hash,
            "environment_profile": "SIMULATION",
        })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {sol}");
    Seed {
        solution_id: sol["id"].as_str().unwrap().to_owned(),
        hash,
    }
}

async fn teardown(pool: &PgPool, seed: &Seed) {
    let id = Uuid::parse_str(&seed.solution_id).unwrap();
    // `overlays.solution_id` is ON DELETE CASCADE, so the overlay goes with it.
    sqlx::query("DELETE FROM solutions WHERE id = $1")
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
    let map_id: Option<Uuid> =
        sqlx::query_scalar("DELETE FROM world_packs WHERE world_pack_hash = $1 RETURNING map_id")
            .bind(&seed.hash)
            .fetch_optional(pool)
            .await
            .unwrap();
    if let Some(map_id) = map_id {
        sqlx::query("DELETE FROM maps WHERE id = $1")
            .bind(map_id)
            .execute(pool)
            .await
            .unwrap();
    }
}

fn zone(id: &str, taxonomy: &str) -> Value {
    json!({
        "id": id,
        "name": "픽존 A",
        "taxonomy": taxonomy,
        "polygon": [[0.0, 0.0], [10.0, 0.0], [10.0, 8.0], [0.0, 8.0]],
    })
}

/// A solution that has never been edited reads as an empty overlay at version 0
/// rather than 404 — the editor should not have to distinguish "absent" from
/// "empty", and reading must not create a row.
#[tokio::test]
async fn absent_overlay_reads_as_empty_version_zero() {
    let Some(fx) = fixture().await else { return };
    let seed = seed_solution(&fx).await;

    let uri = format!("/api/v1/solutions/{}/overlay", seed.solution_id);
    let (status, body, etag) = send(&fx.app, "GET", &uri, None, None).await;
    assert_eq!(status, StatusCode::OK, "body = {body}");
    assert_eq!(body["version"], 0);
    assert_eq!(body["data"]["zones"].as_array().unwrap().len(), 0);
    assert!(etag.is_some(), "version-derived ETag expected");

    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM overlays WHERE solution_id = $1")
        .bind(Uuid::parse_str(&seed.solution_id).unwrap())
        .fetch_one(&fx.pool)
        .await
        .unwrap();
    assert_eq!(rows, 0, "GET must not materialise a row");

    // The insert path only accepts an If-Match that assumes an empty overlay.
    // A stale non-zero expectation must not quietly create a fresh version 1
    // (the other half of the guard exercised by the optimistic-lock test).
    let (status, _, _) = send(
        &fx.app,
        "PUT",
        &uri,
        Some(json!({ "data": { "zones": [zone("z1", "work")] } })),
        Some("\"7\""),
    )
    .await;
    assert_eq!(status, StatusCode::PRECONDITION_FAILED);
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM overlays WHERE solution_id = $1")
        .bind(Uuid::parse_str(&seed.solution_id).unwrap())
        .fetch_one(&fx.pool)
        .await
        .unwrap();
    assert_eq!(rows, 0, "a stale If-Match must not create the first row");

    teardown(&fx.pool, &seed).await;
}

/// First PUT inserts, the next one bumps the version, and a stale `If-Match`
/// is refused with 412 instead of silently overwriting a peer's edit.
#[tokio::test]
async fn upsert_creates_then_versions_with_optimistic_lock() {
    let Some(fx) = fixture().await else { return };
    let seed = seed_solution(&fx).await;
    let uri = format!("/api/v1/solutions/{}/overlay", seed.solution_id);

    let (status, body, etag_v1) = send(
        &fx.app,
        "PUT",
        &uri,
        Some(json!({ "data": { "zones": [zone("z1", "work")] } })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {body}");
    assert_eq!(body["version"], 1);

    let (status, body, _) = send(
        &fx.app,
        "PUT",
        &uri,
        Some(json!({ "data": { "zones": [zone("z1", "work"), zone("z2", "charge")] } })),
        etag_v1.as_deref(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {body}");
    assert_eq!(body["version"], 2);
    assert_eq!(body["data"]["zones"].as_array().unwrap().len(), 2);

    // Replaying the v1 ETag now targets a stale version.
    let (status, _, _) = send(
        &fx.app,
        "PUT",
        &uri,
        Some(json!({ "data": { "zones": [] } })),
        etag_v1.as_deref(),
    )
    .await;
    assert_eq!(status, StatusCode::PRECONDITION_FAILED);

    // ...and the stale write did not land.
    let (_, body, _) = send(&fx.app, "GET", &uri, None, None).await;
    assert_eq!(body["version"], 2);
    assert_eq!(body["data"]["zones"].as_array().unwrap().len(), 2);

    teardown(&fx.pool, &seed).await;
}

/// Structure validation (422) — the editor's geometry is only checked here, so
/// a malformed polygon would otherwise surface as a broken render much later.
#[tokio::test]
async fn malformed_overlay_is_rejected() {
    let Some(fx) = fixture().await else { return };
    let seed = seed_solution(&fx).await;
    let uri = format!("/api/v1/solutions/{}/overlay", seed.solution_id);

    let cases = [
        (
            "unknown taxonomy",
            json!({ "zones": [zone("z1", "teleport")] }),
        ),
        (
            "degenerate polygon",
            json!({ "zones": [{ "id": "z1", "taxonomy": "work", "polygon": [[0, 0], [1, 1]] }] }),
        ),
        (
            "non-numeric vertex",
            json!({ "zones": [{ "id": "z1", "taxonomy": "work",
                                "polygon": [[0, 0], [1, 1], ["x", 2]] }] }),
        ),
        (
            "duplicate ids",
            json!({ "zones": [zone("dup", "work"), zone("dup", "route")] }),
        ),
        ("zones not an array", json!({ "zones": {} })),
    ];
    for (label, data) in cases {
        let (status, body, _) =
            send(&fx.app, "PUT", &uri, Some(json!({ "data": data })), None).await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{label} should be refused, body = {body}"
        );
    }

    // Nothing was persisted by the rejected writes.
    let (_, body, _) = send(&fx.app, "GET", &uri, None, None).await;
    assert_eq!(body["version"], 0);

    teardown(&fx.pool, &seed).await;
}

/// ADR-020: a promoted bundle is immutable. Overlay edits follow the same rule
/// as every other definition edit — clone to modify.
///
/// The lifecycle is flipped in SQL on purpose: promotion itself is covered by
/// `lifecycle.rs`, and this test is about the overlay guard alone.
#[tokio::test]
async fn live_solution_refuses_overlay_edits() {
    let Some(fx) = fixture().await else { return };
    let seed = seed_solution(&fx).await;
    let uri = format!("/api/v1/solutions/{}/overlay", seed.solution_id);

    let (status, _, _) = send(
        &fx.app,
        "PUT",
        &uri,
        Some(json!({ "data": { "zones": [zone("z1", "work")] } })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    sqlx::query("UPDATE solutions SET lifecycle = 'live' WHERE id = $1")
        .bind(Uuid::parse_str(&seed.solution_id).unwrap())
        .execute(&fx.pool)
        .await
        .unwrap();

    let (status, body, _) = send(
        &fx.app,
        "PUT",
        &uri,
        Some(json!({ "data": { "zones": [] } })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");

    // Reading a live solution's overlay stays allowed (the editor opens read-only).
    let (status, body, _) = send(&fx.app, "GET", &uri, None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["data"]["zones"].as_array().unwrap().len(), 1);

    sqlx::query("UPDATE solutions SET lifecycle = 'draft' WHERE id = $1")
        .bind(Uuid::parse_str(&seed.solution_id).unwrap())
        .execute(&fx.pool)
        .await
        .unwrap();
    teardown(&fx.pool, &seed).await;
}

/// TASK-059B 스트림 A — 노드·링크·앵커·장비를 담은 문서가 그대로 저장/조회되고,
/// 서버가 모르는 키(`annotations`)도 보존된다. 형태는 `probe_world::entity`
/// 캐노니컬을 따른다.
#[tokio::test]
async fn full_document_roundtrip_preserves_unknown_keys() {
    let Some(fx) = fixture().await else { return };
    let seed = seed_solution(&fx).await;
    let uri = format!("/api/v1/solutions/{}/overlay", seed.solution_id);

    let data = json!({
        "zones": [zone("z1", "work")],
        "nodes": [
            { "id": "n1", "label": "픽업", "position": { "x": 10.0, "y": 20.0, "theta": 0.0 },
              "constraints": ["charging-only"] },
            { "id": "n2", "position": { "x": 50.0, "y": 20.0, "theta": 1.57 } }
        ],
        "links": [
            { "id": "l1", "from": "n1", "to": "n2", "direction": "Forward",
              "speed_limit": 1.5, "cost": 40.0 }
        ],
        "anchors": [
            { "id": "a1", "label": "도킹", "pose": { "x": 5.0, "y": 5.0, "theta": 3.14 } }
        ],
        "equipments": [
            { "id": "e1", "equipment_type": "Charger", "pose": { "x": 1.0, "y": 2.0, "theta": 0.0 } }
        ],
        "annotations": { "future": "kind" }
    });
    let (status, body, _) = send(&fx.app, "PUT", &uri, Some(json!({ "data": data })), None).await;
    assert_eq!(status, StatusCode::OK, "body = {body}");

    let (_, body, _) = send(&fx.app, "GET", &uri, None, None).await;
    assert_eq!(body["data"]["nodes"].as_array().unwrap().len(), 2);
    assert_eq!(body["data"]["links"][0]["direction"], "Forward");
    assert_eq!(body["data"]["anchors"][0]["pose"]["theta"], 3.14);
    assert_eq!(body["data"]["equipments"][0]["equipment_type"], "Charger");
    assert_eq!(
        body["data"]["annotations"]["future"], "kind",
        "unknown keys must survive the roundtrip"
    );

    teardown(&fx.pool, &seed).await;
}

/// 새 컬렉션 4종의 구조 검증 — 특히 **끊어진 링크**(없는 노드 참조)는 렌더도
/// 라우팅도 못 하므로 저장 자체가 422 다.
#[tokio::test]
async fn malformed_collections_are_rejected() {
    let Some(fx) = fixture().await else { return };
    let seed = seed_solution(&fx).await;
    let uri = format!("/api/v1/solutions/{}/overlay", seed.solution_id);

    let node = json!({ "id": "n1", "position": { "x": 0.0, "y": 0.0, "theta": 0.0 } });
    let cases = [
        (
            "dangling link endpoint",
            json!({ "nodes": [node], "links": [
                { "id": "l1", "from": "n1", "to": "ghost", "direction": "Forward" }] }),
        ),
        (
            "link without nodes key",
            json!({ "links": [{ "id": "l1", "from": "n1", "to": "n2", "direction": "Forward" }] }),
        ),
        (
            "unknown direction",
            json!({ "nodes": [node, { "id": "n2", "position": { "x": 1.0, "y": 1.0, "theta": 0.0 } }],
                    "links": [{ "id": "l1", "from": "n1", "to": "n2", "direction": "Sideways" }] }),
        ),
        (
            "negative speed_limit",
            json!({ "nodes": [node, { "id": "n2", "position": { "x": 1.0, "y": 1.0, "theta": 0.0 } }],
                    "links": [{ "id": "l1", "from": "n1", "to": "n2",
                                "direction": "Forward", "speed_limit": -1.0 }] }),
        ),
        (
            "node without numeric pose",
            json!({ "nodes": [{ "id": "n1", "position": { "x": "left", "y": 0.0, "theta": 0.0 } }] }),
        ),
        ("duplicate node ids", json!({ "nodes": [node, node] })),
        (
            "non-string constraints",
            json!({ "nodes": [{ "id": "n1", "position": { "x": 0.0, "y": 0.0, "theta": 0.0 },
                                "constraints": [1, 2] }] }),
        ),
        (
            "anchor missing pose",
            json!({ "anchors": [{ "id": "a1" }] }),
        ),
        (
            "equipment missing type",
            json!({ "equipments": [{ "id": "e1", "pose": { "x": 0.0, "y": 0.0, "theta": 0.0 } }] }),
        ),
    ];
    for (label, data) in cases {
        let (status, body, _) =
            send(&fx.app, "PUT", &uri, Some(json!({ "data": data })), None).await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{label} should be refused, body = {body}"
        );
    }

    // Nothing was persisted by the rejected writes.
    let (_, body, _) = send(&fx.app, "GET", &uri, None, None).await;
    assert_eq!(body["version"], 0);

    teardown(&fx.pool, &seed).await;
}

/// An overlay on a solution that does not exist is a 404, not a silent insert.
#[tokio::test]
async fn unknown_solution_is_404() {
    let Some(fx) = fixture().await else { return };
    let uri = format!("/api/v1/solutions/{}/overlay", Uuid::new_v4());

    let (status, _, _) = send(&fx.app, "GET", &uri, None, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _, _) = send(
        &fx.app,
        "PUT",
        &uri,
        Some(json!({ "data": { "zones": [] } })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
