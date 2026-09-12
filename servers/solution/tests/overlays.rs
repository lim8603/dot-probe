//! Solution overlay integration tests (TASK-059A, ADR-020 축1).
//!
//! Gated on `TEST_DATABASE_URL` (skips when unset, like `crud.rs`).
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution_test
//! cargo test -p probe-solution-server --test overlays
//! ```
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing (RSK-014 (3) / TASK-140).
#![allow(clippy::expect_used, clippy::unwrap_used)]

use axum::Router;
use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

mod common;
use common::{Fixture, fixture};

/// Like `common::send` but surfaces the `ETag` so the optimistic-lock path
/// can be exercised end to end.
async fn send(
    app: &Router,
    method: &str,
    uri: &str,
    body: Option<Value>,
    if_match: Option<&str>,
) -> (StatusCode, Value, Option<String>) {
    let reply = common::admin_request(app, method, uri, body, if_match).await;
    let etag = reply.etag();
    (reply.status, reply.body, etag)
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

/// TASK-059B 스트림 A — 노드·링크·앵커·설비를 담은 문서가 그대로 저장/조회되고,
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
        "ports": [
            { "id": "p1", "label": "도킹", "node_id": "n1",
              "pose": { "x": 5.0, "y": 5.0, "theta": 2.5 } },
            { "id": "p1-2f", "label": "도킹 2층", "node_id": "n1", "level": 2 }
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
    assert_eq!(body["data"]["ports"][0]["pose"]["theta"], 2.5);
    assert_eq!(
        body["data"]["ports"][1]["node_id"], "n1",
        "두 포트가 한 노드를 공유하는 것이 다단 랙의 정상 형태다"
    );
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
        // A port *without* a node is fine since ADR-066 Amendment 2 (the tray);
        // a node that is not a string, or names nothing, is not.
        (
            "port node_id that is not a string",
            json!({ "ports": [{ "id": "p1", "node_id": 7 }] }),
        ),
        (
            "port referencing unknown node",
            json!({ "ports": [{ "id": "p1", "node_id": "n-gone" }] }),
        ),
        (
            "port with non-integer level",
            json!({ "nodes": [node], "ports": [{ "id": "p1", "node_id": "n1", "level": "1층" }] }),
        ),
        (
            "equipment with neither unit reference nor type",
            json!({ "equipments": [{ "id": "e1", "pose": { "x": 0.0, "y": 0.0, "theta": 0.0 } }] }),
        ),
        (
            "equipment_id that is not a UUID",
            json!({ "equipments": [{ "id": "e1", "equipment_id": "STK-02", "pose": { "x": 0.0, "y": 0.0, "theta": 0.0 } }] }),
        ),
        (
            "same unit placed twice",
            json!({ "equipments": [
                { "id": "e1", "equipment_id": "6f1c1e2a-0000-4000-8000-000000000001", "pose": { "x": 0.0, "y": 0.0, "theta": 0.0 } },
                { "id": "e2", "equipment_id": "6f1c1e2a-0000-4000-8000-000000000001", "pose": { "x": 1.0, "y": 0.0, "theta": 0.0 } }
            ] }),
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

/// ADR-062 ③→② — 설비 배치는 기준정보 개체를 가리킨다. 저장은 참조만 남기고,
/// 읽기는 개체·타입의 사실을 채우며, 놓인 개체는 지울 수 없고, 없는 개체는
/// 가리킬 수 없다.
#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn equipment_placement_references_a_registered_unit() {
    let Some(fx) = fixture().await else { return };
    let seed = seed_solution(&fx).await;
    let uri = format!("/api/v1/solutions/{}/overlay", seed.solution_id);

    // 범용 충전기 타입 아래 개체 하나 (S1 계약).
    let (status, types, _) = send(
        &fx.app,
        "GET",
        "/api/v1/equipment-types?filter[kind]=Charger&filter[is_system]=true",
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {types}");
    let type_id = types["items"][0]["id"].as_str().unwrap().to_owned();
    let unit_name = format!(
        "{}-{}",
        common::stable_name("ovl-unit"),
        &Uuid::new_v4().to_string()[..8]
    );
    let (status, unit, _) = send(
        &fx.app,
        "POST",
        "/api/v1/equipments",
        Some(json!({ "name": unit_name, "type_id": type_id, "properties": { "asset_no": "CQ-2001" } })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {unit}");
    let unit_id = unit["id"].as_str().unwrap().to_owned();
    assert_eq!(unit["placements"], json!([]), "registered, not yet placed");

    // 없는 개체를 가리키면 422.
    let ghost = Uuid::new_v4();
    let (status, body, _) = send(
        &fx.app,
        "PUT",
        &uri,
        Some(json!({ "data": { "equipments": [
            { "id": "pl-ghost", "equipment_id": ghost, "pose": { "x": 0.0, "y": 0.0, "theta": 0.0 } }
        ] } })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");

    // 참조 배치 저장: 클라가 실어 보낸 파생값(이름·타입)은 벗겨지고, 응답과 GET 은
    // 개체의 사실로 다시 채운다.
    let (status, body, _) = send(
        &fx.app,
        "PUT",
        &uri,
        Some(json!({ "data": { "equipments": [
            { "id": "pl-1", "equipment_id": unit_id, "label": "stale label", "equipment_type": "Door",
              "pose": { "x": 1.0, "y": 2.0, "theta": 0.0 } }
        ] } })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {body}");
    let placed = &body["data"]["equipments"][0];
    assert_eq!(placed["equipment_id"], unit_id);
    assert_eq!(
        placed["label"], unit_name,
        "label comes from the unit, not the client"
    );
    assert_eq!(
        placed["equipment_type"], "Charger",
        "kind comes from the unit's type"
    );
    assert_eq!(placed["type_is_system"], true);
    assert_eq!(placed["properties"]["asset_no"], "CQ-2001");

    let stored: Value = sqlx::query_scalar("SELECT data FROM overlays WHERE solution_id = $1")
        .bind(Uuid::parse_str(&seed.solution_id).unwrap())
        .fetch_one(&fx.pool)
        .await
        .unwrap();
    let stored_eq = &stored["equipments"][0];
    assert!(
        stored_eq.get("label").is_none(),
        "stored overlay keeps the reference only: {stored_eq}"
    );
    assert!(stored_eq.get("equipment_type").is_none(), "{stored_eq}");
    assert_eq!(stored_eq["equipment_id"], unit_id);

    // 개체 행이 배치를 안다 — 편집기 피커와 기준정보 「설치 위치」의 원천.
    let (status, unit, _) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/equipments/{unit_id}"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(unit["placements"][0]["solution_id"], seed.solution_id);
    assert_eq!(unit["placements"][0]["lifecycle"], "draft");

    // 놓인 개체는 지울 수 없다.
    let (status, body, _) = send(
        &fx.app,
        "DELETE",
        &format!("/api/v1/equipments/{unit_id}"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");

    // 도면에서 빼면 지워진다.
    let (status, _, _) = send(
        &fx.app,
        "PUT",
        &uri,
        Some(json!({ "data": { "equipments": [] } })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = send(
        &fx.app,
        "DELETE",
        &format!("/api/v1/equipments/{unit_id}"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

/// ADR-063 결정 5: a placement references a protocol; the server fills the
/// protocol's facts on read, refuses a ghost or another organization's
/// protocol, bounds the timeout overrides, and guards the protocol's delete
/// while a draft still points at it.
#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn equipment_placement_references_a_protocol() {
    let Some(fx) = fixture().await else { return };
    let seed = seed_solution(&fx).await;
    let uri = format!("/api/v1/solutions/{}/overlay", seed.solution_id);
    let solution_id = Uuid::parse_str(&seed.solution_id).unwrap();
    let placement = |protocol_id: &str, overrides: Value| {
        json!({ "data": { "equipments": [
            { "id": "pl-1", "equipment_type": "Door", "pose": { "x": 0.0, "y": 0.0, "theta": 0.0 },
              "direct_comm": { "protocol_id": protocol_id, "timeout_overrides": overrides,
                               "protocol_name": "stale" } }
        ] } })
    };

    // A standard template can be referenced by any solution.
    let (status, page, _) = send(
        &fx.app,
        "GET",
        "/api/v1/protocols?filter[is_system]=true&filter[template]=transfer&filter[medium]=RF",
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {page}");
    let standard = page["items"][0]["id"].as_str().unwrap().to_owned();
    let (status, body, _) = send(
        &fx.app,
        "PUT",
        &uri,
        Some(placement(&standard, json!({ "2": 240 }))),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {body}");
    let dc = &body["data"]["equipments"][0]["direct_comm"];
    assert_eq!(dc["protocol_id"], standard);
    assert_eq!(dc["protocol_name"], "프로브 표준 이재 RF");
    assert_eq!(dc["protocol_medium"], "RF");
    assert_eq!(dc["protocol_version"], 1);
    assert_eq!(dc["protocol_stage_count"], 11);
    assert_eq!(dc["protocol_is_system"], true);
    assert_eq!(dc["timeout_overrides"]["2"], 240);
    let stored: Value = sqlx::query_scalar("SELECT data FROM overlays WHERE solution_id = $1")
        .bind(solution_id)
        .fetch_one(&fx.pool)
        .await
        .unwrap();
    let stored_dc = &stored["equipments"][0]["direct_comm"];
    assert!(
        stored_dc.get("protocol_name").is_none(),
        "stored overlay keeps the reference only: {stored_dc}"
    );
    assert_eq!(stored_dc["protocol_id"], standard);

    // A ghost protocol is refused; so is an override past the last stage.
    let (status, body, _) = send(
        &fx.app,
        "PUT",
        &uri,
        Some(placement(&Uuid::new_v4().to_string(), json!({}))),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");
    let (status, body, _) = send(
        &fx.app,
        "PUT",
        &uri,
        Some(placement(&standard, json!({ "11": 5 }))),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");

    // An organization's own protocol: only that organization's solutions may
    // reference it.
    let (status, org, _) = send(
        &fx.app,
        "POST",
        "/api/v1/organizations",
        Some(json!({ "name": format!("{}-{}", common::stable_name("ovl-org"), &Uuid::new_v4().to_string()[..8]) })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {org}");
    let org_id = org["id"].as_str().unwrap().to_owned();
    let (status, owned, _) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/protocols/{standard}/clone"),
        Some(json!({ "name": format!("{}-{}", common::stable_name("ovl-proto"), &Uuid::new_v4().to_string()[..8]), "organization_id": org_id })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {owned}");
    let owned_id = owned["id"].as_str().unwrap().to_owned();

    // The solution has no organization yet → another organization's protocol.
    let (status, body, _) = send(
        &fx.app,
        "PUT",
        &uri,
        Some(placement(&owned_id, json!({}))),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");
    sqlx::query("UPDATE solutions SET organization_id = $2 WHERE id = $1")
        .bind(solution_id)
        .bind(Uuid::parse_str(&org_id).unwrap())
        .execute(&fx.pool)
        .await
        .unwrap();
    let (status, body, _) = send(
        &fx.app,
        "PUT",
        &uri,
        Some(placement(&owned_id, json!({}))),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {body}");
    assert_eq!(
        body["data"]["equipments"][0]["direct_comm"]["protocol_is_system"],
        false
    );

    // The draft's reference counts, and guards the protocol's delete.
    let (status, row, _) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/protocols/{owned_id}"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(row["referenced_by_count"], 1);
    let (status, body, _) = send(
        &fx.app,
        "DELETE",
        &format!("/api/v1/protocols/{owned_id}"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");

    teardown(&fx.pool, &seed).await;
    let (status, _, _) = send(
        &fx.app,
        "DELETE",
        &format!("/api/v1/protocols/{owned_id}"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _, _) = send(
        &fx.app,
        "DELETE",
        &format!("/api/v1/organizations/{org_id}"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

/// ADR-066 Amendment 2 — placing a unit stands its ports up in the overlay as
/// references: node-less at first, with alias · level · comm id · `enabled`
/// read from the unit on every GET and never stored. Editing the unit changes
/// what every placement reads; a port the unit drops leaves the overlay.
#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn unit_ports_follow_the_placement() {
    let Some(fx) = fixture().await else { return };
    let seed = seed_solution(&fx).await;
    let uri = format!("/api/v1/solutions/{}/overlay", seed.solution_id);
    let pose = json!({ "x": 0.0, "y": 0.0, "theta": 0.0 });

    // System Conveyor type: one cell, `A1`.
    let (status, types, _) = send(
        &fx.app,
        "GET",
        "/api/v1/equipment-types?filter[kind]=Conveyor&filter[is_system]=true",
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {types}");
    let type_id = types["items"][0]["id"].as_str().unwrap().to_owned();
    let unit_name = format!(
        "{}-{}",
        common::stable_name("ovl-ports"),
        &Uuid::new_v4().to_string()[..8]
    );
    let (status, unit, _) = send(
        &fx.app,
        "POST",
        "/api/v1/equipments",
        Some(json!({ "name": unit_name, "type_id": type_id })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {unit}");
    let unit_id = unit["id"].as_str().unwrap().to_owned();
    let unit_uri = format!("/api/v1/equipments/{unit_id}");
    assert_eq!(unit["ports"][0]["id"], "A1");
    let unit_body = |ports: Value| json!({ "name": unit_name, "type_id": type_id, "ports": ports });

    // Place it with no ports at all: the unit's port stands up, node-less.
    let (status, body, _) = send(
        &fx.app,
        "PUT",
        &uri,
        Some(json!({ "data": {
            "nodes": [ { "id": "N1", "position": pose } ],
            "equipments": [ { "id": "pl-1", "equipment_id": unit_id, "pose": pose } ]
        } })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {body}");
    let ports = body["data"]["ports"].as_array().unwrap();
    assert_eq!(ports.len(), 1, "{ports:?}");
    assert_eq!(ports[0]["id"], "pl-1-A1");
    assert_eq!(ports[0]["equip_id"], "pl-1");
    assert_eq!(ports[0]["equipment_port_id"], "A1");
    assert!(
        ports[0].get("node_id").is_none(),
        "born without a contact node"
    );
    assert_eq!(ports[0]["enabled"], true, "read from the unit");
    let stored: Value = sqlx::query_scalar("SELECT data FROM overlays WHERE solution_id = $1")
        .bind(Uuid::parse_str(&seed.solution_id).unwrap())
        .fetch_one(&fx.pool)
        .await
        .unwrap();
    assert!(
        stored["ports"][0].get("enabled").is_none(),
        "the unit's facts are not stored on the placement: {}",
        stored["ports"][0]
    );

    // The placement's share — contact node · direction — is kept on re-save;
    // an alias sent by the client is dropped in favour of the unit's (none yet).
    let mut doc = body["data"].clone();
    doc["ports"][0]["node_id"] = json!("N1");
    doc["ports"][0]["direction"] = json!("In");
    doc["ports"][0]["label"] = json!("stale");
    let (status, body, _) = send(&fx.app, "PUT", &uri, Some(json!({ "data": doc })), None).await;
    assert_eq!(status, StatusCode::OK, "body = {body}");
    let ports = body["data"]["ports"].as_array().unwrap();
    assert_eq!(ports.len(), 1, "idempotent: {ports:?}");
    assert_eq!(ports[0]["node_id"], "N1");
    assert_eq!(ports[0]["direction"], "In");
    assert!(ports[0].get("label").is_none(), "{}", ports[0]);

    // Edit the unit: alias + switched off + a second port. The next GET reads
    // the alias and the switch; the next save stands the second port up.
    let (status, edited, _) = send(
        &fx.app,
        "PUT",
        &unit_uri,
        Some(unit_body(json!([
            { "id": "A1", "label": "좌측 입고구", "enabled": false },
            { "id": "A2", "comm_id": "STK-A2" }
        ]))),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {edited}");
    let (status, body, _) = send(&fx.app, "GET", &uri, None, None).await;
    assert_eq!(status, StatusCode::OK);
    let ports = body["data"]["ports"].as_array().unwrap();
    assert_eq!(
        ports.len(),
        1,
        "GET enriches, it does not reconcile: {ports:?}"
    );
    assert_eq!(ports[0]["label"], "좌측 입고구");
    assert_eq!(ports[0]["enabled"], false);
    assert_eq!(ports[0]["node_id"], "N1", "the placement's share survives");
    let (status, body, _) = send(
        &fx.app,
        "PUT",
        &uri,
        Some(json!({ "data": body["data"] })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {body}");
    let ports = body["data"]["ports"].as_array().unwrap();
    assert_eq!(ports.len(), 2, "{ports:?}");
    assert_eq!(ports[1]["id"], "pl-1-A2");
    assert_eq!(ports[1]["comm_id"], "STK-A2");
    assert!(ports[1].get("node_id").is_none());

    // Drop A2 from the unit: its reference leaves the overlay on the next read.
    let (status, _, _) = send(
        &fx.app,
        "PUT",
        &unit_uri,
        Some(unit_body(json!([{ "id": "A1" }]))),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, body, _) = send(&fx.app, "GET", &uri, None, None).await;
    assert_eq!(
        body["data"]["ports"].as_array().unwrap().len(),
        1,
        "{}",
        body["data"]["ports"]
    );

    // A node-less physical port is fine; `enabled` must be a bool; a unit-port
    // reference needs the placement that carries the unit.
    let (status, body, _) = send(
        &fx.app,
        "PUT",
        &uri,
        Some(
            json!({ "data": { "nodes": [ { "id": "N1", "position": pose } ],
                               "ports": [ { "id": "tray", "level": 1 } ] } }),
        ),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {body}");
    assert!(body["data"]["ports"][0].get("node_id").is_none());
    for (bad, why) in [
        (
            json!({ "ports": [ { "id": "x", "enabled": "yes" } ] }),
            "enabled must be a boolean",
        ),
        (
            json!({ "nodes": [ { "id": "N1", "position": pose, "enabled": 1 } ] }),
            "enabled must be a boolean",
        ),
        (
            json!({ "ports": [ { "id": "x", "equipment_port_id": "A1" } ] }),
            "needs equip_id",
        ),
        (
            json!({ "equipments": [ { "id": "old", "equipment_type": "door", "pose": pose } ],
                 "ports": [ { "id": "x", "equip_id": "old", "equipment_port_id": "A1" } ] }),
            "references a registered unit",
        ),
    ] {
        let (status, body, _) =
            send(&fx.app, "PUT", &uri, Some(json!({ "data": bad })), None).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{why}: {body}");
        assert!(body.to_string().contains(why), "{why}: {body}");
    }

    let (status, _, _) = send(&fx.app, "DELETE", &unit_uri, None, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "unplaced by the last save");
    teardown(&fx.pool, &seed).await;
}
