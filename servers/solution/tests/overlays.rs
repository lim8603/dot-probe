//! Solution overlay integration tests (ADR-020).
//!
//! Gated on `TEST_DATABASE_URL` (skips when unset, like `crud.rs`).
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution_test
//! cargo test -p probe-solution-server --test overlays
//! ```
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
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
        "name": "pick zone A",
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
        (
            "zone enabled that is not a bool",
            json!({ "zones": [{ "id": "z1", "taxonomy": "work", "enabled": "false",
                                "polygon": [[0, 0], [1, 0], [1, 1]] }] }),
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

/// A document with nodes, links, ports and equipment is stored and read back as
/// is, and a key the server does not know (`annotations`) is preserved. The shape
/// follows the `probe_world::entity` canonical form.
#[tokio::test]
async fn full_document_roundtrip_preserves_unknown_keys() {
    let Some(fx) = fixture().await else { return };
    let seed = seed_solution(&fx).await;
    let uri = format!("/api/v1/solutions/{}/overlay", seed.solution_id);

    let data = json!({
        "zones": [zone("z1", "work")],
        "nodes": [
            { "id": "n1", "label": "pickup", "position": { "x": 10.0, "y": 20.0, "theta": 0.0 },
              "constraints": ["charging-only"] },
            { "id": "n2", "position": { "x": 50.0, "y": 20.0, "theta": 1.57 } }
        ],
        "links": [
            { "id": "l1", "from": "n1", "to": "n2", "speed_limit": 1.5, "cost": 40.0 }
        ],
        "ports": [
            { "id": "p1", "label": "dock", "node_id": "n1",
              "pose": { "x": 5.0, "y": 5.0, "theta": 2.5 },
              "offset": { "x": 250, "y": 0, "z": 1200 } },
            { "id": "p1-2f", "label": "dock level 2", "node_id": "n1", "level": 2 }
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
    assert_eq!(body["data"]["links"][0]["to"], "n2");
    assert!(
        body["data"]["ports"][0].get("pose").is_none()
            && body["data"]["ports"][0].get("offset").is_none(),
        "a port sits at its contact node; a pose or retired offset sent is dropped"
    );
    assert_eq!(
        body["data"]["ports"][1]["node_id"], "n1",
        "two ports sharing one node is the normal shape of a multi-level rack"
    );
    assert_eq!(body["data"]["equipments"][0]["equipment_type"], "Charger");
    assert_eq!(
        body["data"]["annotations"]["future"], "kind",
        "unknown keys must survive the roundtrip"
    );

    teardown(&fx.pool, &seed).await;
}

/// Migration 0066 on an old-shape (`direction`) overlay (ADR-072).
///
/// A bidirectional link splits in two (reverse = `{id}~r`), `Backward` is flipped
/// and `Forward` only loses the key. An operating override on an old bidirectional
/// link also stands on the reverse half. A second run changes nothing.
#[tokio::test]
async fn migration_0066_unfolds_legacy_links_and_carries_their_overrides() {
    use sqlx::Executor;

    let Some(fx) = fixture().await else { return };
    let seed = seed_solution(&fx).await;
    let solution_id = Uuid::parse_str(&seed.solution_id).unwrap();

    let pose = |x: f64| json!({ "x": x, "y": 0.0, "theta": 0.0 });
    let legacy = json!({
        "nodes": [{ "id": "n1", "position": pose(0.0) }, { "id": "n2", "position": pose(1.0) },
                  { "id": "n3", "position": pose(2.0) }],
        "links": [
            { "id": "l1", "from": "n1", "to": "n2", "direction": "Bidirectional", "speed_limit": 1.5 },
            { "id": "l2", "from": "n2", "to": "n3", "direction": "Backward" },
            { "id": "l3", "from": "n3", "to": "n1", "direction": "Forward" }
        ]
    });
    sqlx::query(
        "INSERT INTO overlays (solution_id, data) VALUES ($1, $2::jsonb)
         ON CONFLICT (solution_id) DO UPDATE SET data = EXCLUDED.data",
    )
    .bind(solution_id)
    .bind(legacy.to_string())
    .execute(&fx.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO solution_overrides (solution_id, kind, object_id, enabled, reason)
         VALUES ($1, 'link', 'l1', false, 'repair')",
    )
    .bind(solution_id)
    .execute(&fx.pool)
    .await
    .unwrap();

    let migration = include_str!("../migrations/0066_a_link_has_one_direction.sql");
    let read = |pool: PgPool| async move {
        sqlx::query_as::<_, (Value, i32)>(
            "SELECT data, version FROM overlays WHERE solution_id = $1",
        )
        .bind(solution_id)
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    fx.pool.execute(migration).await.unwrap();
    let (data, version) = read(fx.pool.clone()).await;

    let links = data["links"].as_array().unwrap();
    let ends: Vec<(&str, &str, &str)> = links
        .iter()
        .map(|l| {
            (
                l["id"].as_str().unwrap(),
                l["from"].as_str().unwrap(),
                l["to"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        ends,
        [
            ("l1", "n1", "n2"),
            ("l1~r", "n2", "n1"),
            ("l2", "n3", "n2"),
            ("l3", "n3", "n1")
        ]
    );
    assert!(
        links.iter().all(|l| l.get("direction").is_none()),
        "{links:?}"
    );
    assert_eq!(
        links[1]["speed_limit"], 1.5,
        "the reverse half keeps the attributes"
    );

    let carried: Vec<(String, bool)> = sqlx::query_as(
        "SELECT object_id, enabled FROM solution_overrides
         WHERE solution_id = $1 AND kind = 'link' ORDER BY object_id",
    )
    .bind(solution_id)
    .fetch_all(&fx.pool)
    .await
    .unwrap();
    assert_eq!(
        carried,
        [("l1".to_owned(), false), ("l1~r".to_owned(), false)]
    );

    // A second run finds nothing old and leaves the document and its version be.
    fx.pool.execute(migration).await.unwrap();
    assert_eq!(read(fx.pool.clone()).await, (data, version));

    teardown(&fx.pool, &seed).await;
}

/// Structure validation of the newer collections: in particular a **dangling
/// link** (unknown node) can be neither rendered nor routed, so saving it is a 422.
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
                { "id": "l1", "from": "n1", "to": "ghost" }] }),
        ),
        (
            "link without nodes key",
            json!({ "links": [{ "id": "l1", "from": "n1", "to": "n2" }] }),
        ),
        (
            // ADR-072: a link has one direction. Silently dropping the retired field would
            // turn a bidirectional link into a one-way one.
            "retired link direction",
            json!({ "nodes": [node, { "id": "n2", "position": { "x": 1.0, "y": 1.0, "theta": 0.0 } }],
                    "links": [{ "id": "l1", "from": "n1", "to": "n2", "direction": "Bidirectional" }] }),
        ),
        (
            "negative speed_limit",
            json!({ "nodes": [node, { "id": "n2", "position": { "x": 1.0, "y": 1.0, "theta": 0.0 } }],
                    "links": [{ "id": "l1", "from": "n1", "to": "n2", "speed_limit": -1.0 }] }),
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
        // A port *without* a node is fine (the tray, ADR-066); a node that is not a
        // string, or names nothing, is not.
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
            json!({ "nodes": [node], "ports": [{ "id": "p1", "node_id": "n1", "level": "level 1" }] }),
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

/// An equipment placement points at a registered master-data unit (ADR-062).
///
/// Saving keeps only the reference, reading fills in the unit's and its type's
/// facts, a missing unit cannot be referenced, and a placed unit cannot be deleted
/// until the layout lets it go.
#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn equipment_placement_references_a_registered_unit() {
    let Some(fx) = fixture().await else { return };
    let seed = seed_solution(&fx).await;
    let uri = format!("/api/v1/solutions/{}/overlay", seed.solution_id);

    // One unit under the generic system charger type.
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

    // Referencing a missing unit is a 422.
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

    // Saving a referencing placement: derived values the client sent (name, type)
    // are stripped, and the response and GET fill them back from the unit's facts.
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

    // The unit row knows where it is placed.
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

    // A placed unit cannot be deleted.
    let (status, body, _) = send(
        &fx.app,
        "DELETE",
        &format!("/api/v1/equipments/{unit_id}"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");

    // Once it leaves the layout, it can be.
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

/// The **unit's port** references a protocol (ADR-063).
///
/// The equipment master data refuses a ghost, another organization's protocol,
/// an override past the last stage and a zero-second one; a placement only
/// **reads** the reference, gets the protocol's facts filled in on every GET,
/// stores none of it, and still guards the protocol's delete.
#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn a_unit_port_references_a_protocol() {
    let Some(fx) = fixture().await else { return };
    let seed = seed_solution(&fx).await;
    let uri = format!("/api/v1/solutions/{}/overlay", seed.solution_id);
    let solution_id = Uuid::parse_str(&seed.solution_id).unwrap();
    let pose = json!({ "x": 0.0, "y": 0.0, "theta": 0.0 });

    // A unit with one port (system Conveyor type, cell `A1`).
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
        common::stable_name("ovl-proto-unit"),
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
    assert!(
        unit["ports"][0].get("direct_comm").is_none(),
        "a seeded port is physical only"
    );

    let port = |protocol_id: &str, overrides: Value| {
        json!([{ "id": "A1", "direct_comm": {
            "protocol_id": protocol_id, "timeout_overrides": overrides,
            // Derived keys sent back are not stored.
            "protocol_name": "stale" } }])
    };
    let unit_body = |ports: Value, organization_id: Option<&str>| {
        json!({ "name": unit_name, "type_id": type_id, "ports": ports,
                "organization_id": organization_id })
    };

    // A standard template can be referenced by any unit.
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
        &unit_uri,
        Some(unit_body(port(&standard, json!({ "2": 240 })), None)),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {body}");
    let stored_dc = &body["ports"][0]["direct_comm"];
    assert_eq!(stored_dc["protocol_id"], standard);
    assert_eq!(stored_dc["timeout_overrides"]["2"], 240);
    assert!(
        stored_dc.get("protocol_name").is_none(),
        "the unit keeps the reference only: {stored_dc}"
    );

    // A ghost protocol, an override past the last stage, and a zero-second one.
    for (ports, why) in [
        (port(&Uuid::new_v4().to_string(), json!({})), "ghost"),
        (port(&standard, json!({ "11": 5 })), "stage out of range"),
        (port(&standard, json!({ "2": 0 })), "zero seconds"),
    ] {
        let (status, body, _) = send(
            &fx.app,
            "PUT",
            &unit_uri,
            Some(unit_body(ports, None)),
            None,
        )
        .await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{why}: body = {body}"
        );
    }

    // A two-way protocol's fork counts: its stages are the shared opening plus
    // the longest branch, so an index the one-way twin allows is allowed here.
    let (status, page, _) = send(
        &fx.app,
        "GET",
        "/api/v1/protocols?filter[is_system]=true&filter[template]=bidirectional&filter[medium]=RF",
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {page}");
    let two_way = page["items"][0]["id"].as_str().unwrap().to_owned();
    let (status, body, _) = send(
        &fx.app,
        "PUT",
        &unit_uri,
        Some(unit_body(port(&two_way, json!({ "10": 30 })), None)),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {body}");

    // An organization's own protocol: only that organization's units may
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

    // The unit has no organization yet → another organization's protocol.
    let (status, body, _) = send(
        &fx.app,
        "PUT",
        &unit_uri,
        Some(unit_body(port(&owned_id, json!({})), None)),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");
    let (status, body, _) = send(
        &fx.app,
        "PUT",
        &unit_uri,
        Some(unit_body(port(&owned_id, json!({})), Some(&org_id))),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {body}");

    // Place the unit: the placement reads the reference and the protocol's
    // facts, and stores neither.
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
    let placed_port = &body["data"]["ports"][0];
    assert_eq!(placed_port["equipment_port_id"], "A1");
    let dc = &placed_port["direct_comm"];
    assert_eq!(dc["protocol_id"], owned_id);
    assert_eq!(dc["protocol_medium"], "RF");
    assert_eq!(dc["protocol_version"], 1);
    assert_eq!(dc["protocol_stage_count"], 11);
    assert_eq!(dc["protocol_is_system"], false);
    let stored: Value = sqlx::query_scalar("SELECT data FROM overlays WHERE solution_id = $1")
        .bind(solution_id)
        .fetch_one(&fx.pool)
        .await
        .unwrap();
    assert!(
        stored["ports"][0].get("direct_comm").is_none(),
        "the protocol belongs to the unit, not the layout: {}",
        stored["ports"][0]
    );

    // The draft's placement counts through the unit, and guards the delete.
    let (status, row, _) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/protocols/{owned_id}"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(row["referenced_by_count"], 1, "body = {row}");
    assert_eq!(row["referenced_by"]["draft"], 1);
    let (status, refs, _) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/protocols/{owned_id}/pins"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {refs}");
    assert_eq!(refs[0]["solution_id"], seed.solution_id);
    assert_eq!(refs[0]["placements"], 1);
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
    let (status, _, _) = send(&fx.app, "DELETE", &unit_uri, None, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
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

/// Placing a unit stands its ports up in the overlay as references (ADR-066).
///
/// They start node-less, with the alias, direction, offset and comm id read from
/// the unit on every GET and never stored. Editing the unit changes what the
/// placement reads; a port the unit drops leaves the overlay.
///
/// The enabled switch is the one value the **placement** owns: `enabled` is its
/// override and is stored, while the unit's design value comes down as the
/// read-only `equipment_enabled`. Sending an enriched document straight back must
/// not freeze the derived value into an override.
#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn unit_ports_follow_the_placement() {
    let Some(fx) = fixture().await else { return };
    let seed = seed_solution(&fx).await;
    let uri = format!("/api/v1/solutions/{}/overlay", seed.solution_id);
    let pose = json!({ "x": 0.0, "y": 0.0, "theta": 0.0 });

    // A type of its own, one cell `A1`: the test resizes it (ports come from the
    // type, ADR-066), which must not reach the shared system rows.
    let type_name = format!(
        "{}-{}",
        common::stable_name("ovl-port-type"),
        &Uuid::new_v4().to_string()[..8]
    );
    let type_body =
        |keys: &[&str]| json!({ "name": type_name, "kind": "Conveyor", "ports": one_row(keys) });
    let (status, ty, _) = send(
        &fx.app,
        "POST",
        "/api/v1/equipment-types",
        Some(type_body(&["A1"])),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {ty}");
    let type_id = ty["id"].as_str().unwrap().to_owned();
    let type_uri = format!("/api/v1/equipment-types/{type_id}");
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
    assert_eq!(
        ports[0]["equipment_enabled"], true,
        "the unit's design value, read-only"
    );
    assert!(
        ports[0].get("enabled").is_none(),
        "no placement override yet: {}",
        ports[0]
    );
    let overlay_data = || async {
        sqlx::query_scalar::<_, Value>("SELECT data FROM overlays WHERE solution_id = $1")
            .bind(Uuid::parse_str(&seed.solution_id).unwrap())
            .fetch_one(&fx.pool)
            .await
            .unwrap()
    };
    let stored = overlay_data().await;
    assert!(
        stored["ports"][0].get("equipment_enabled").is_none()
            && stored["ports"][0].get("enabled").is_none(),
        "the unit's facts are not stored on the placement: {}",
        stored["ports"][0]
    );

    // The placement's share is the contact node (the `enabled` override is the
    // other half, ADR-066). A direction or an alias sent by the client is dropped:
    // both belong to the unit.
    let mut doc = body["data"].clone();
    doc["ports"][0]["node_id"] = json!("N1");
    doc["ports"][0]["direction"] = json!("In");
    doc["ports"][0]["label"] = json!("stale");
    let (status, body, _) = send(&fx.app, "PUT", &uri, Some(json!({ "data": doc })), None).await;
    assert_eq!(status, StatusCode::OK, "body = {body}");
    let ports = body["data"]["ports"].as_array().unwrap();
    assert_eq!(ports.len(), 1, "idempotent: {ports:?}");
    assert_eq!(ports[0]["node_id"], "N1");
    assert!(ports[0].get("direction").is_none(), "{}", ports[0]);
    assert!(ports[0].get("label").is_none(), "{}", ports[0]);

    // Give the unit a direction and a contact offset: the placement reads both.
    let (status, edited, _) = send(
        &fx.app,
        "PUT",
        &unit_uri,
        Some(unit_body(json!([
            { "id": "A1", "direction": "In", "contact_offset": { "x": 250, "y": 0, "z": 1200 },
              "senses_payload": true }
        ]))),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {edited}");
    assert_eq!(edited["ports"][0]["direction"], "In");
    assert_eq!(edited["ports"][0]["contact_offset"]["z"], 1200);
    let (status, body, _) = send(&fx.app, "GET", &uri, None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["data"]["ports"][0]["direction"], "In");
    assert_eq!(
        body["data"]["ports"][0]["contact_offset"],
        json!({ "x": 250, "y": 0, "z": 1200 })
    );
    assert_eq!(body["data"]["ports"][0]["senses_payload"], true);
    let stored = overlay_data().await;
    assert!(
        stored["ports"][0].get("direction").is_none()
            && stored["ports"][0].get("contact_offset").is_none()
            && stored["ports"][0].get("senses_payload").is_none(),
        "what a port is belongs to the unit: {}",
        stored["ports"][0]
    );
    // A typo is refused at the unit, which is where the value lives now.
    let (status, refused, _) = send(
        &fx.app,
        "PUT",
        &unit_uri,
        Some(unit_body(json!([{ "id": "A1", "direction": "inbound" }]))),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {refused}");

    // A second port comes from the type: grow it, then edit the unit's values —
    // alias + switched off on A1, a comm id on A2. The next GET reads the alias
    // and the switch; the next save stands the second port up.
    let (status, grown, _) = send(
        &fx.app,
        "PUT",
        &type_uri,
        Some(type_body(&["A1", "A2"])),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {grown}");
    let (status, edited, _) = send(
        &fx.app,
        "PUT",
        &unit_uri,
        Some(unit_body(json!([
            { "id": "A1", "label": "left inbound", "enabled": false },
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
    assert_eq!(ports[0]["label"], "left inbound");
    assert_eq!(
        ports[0]["equipment_enabled"], false,
        "the unit switched it off"
    );
    assert!(ports[0].get("enabled").is_none(), "{}", ports[0]);
    assert_eq!(ports[0]["node_id"], "N1", "the placement's share survives");
    // The enriched document goes straight back: the derived value must not land as
    // an override.
    let (status, body, _) = send(
        &fx.app,
        "PUT",
        &uri,
        Some(json!({ "data": body["data"] })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {body}");
    let stored = overlay_data().await;
    assert!(
        stored["ports"][0].get("enabled").is_none(),
        "a round trip must not freeze the derived value: {}",
        stored["ports"][0]
    );
    let ports = body["data"]["ports"].as_array().unwrap();
    assert_eq!(ports.len(), 2, "{ports:?}");
    assert_eq!(ports[1]["id"], "pl-1-A2");
    assert_eq!(ports[1]["comm_id"], "STK-A2");
    assert!(ports[1].get("node_id").is_none());

    // The placement overrides: the unit says off, this layout uses it. (The ladder
    // runs operation ?? placement ?? unit, so a stored `true` wins over the unit's
    // `false`; clearing it falls back to the unit's value.)
    let mut doc = body["data"].clone();
    doc["ports"][0]["enabled"] = json!(true);
    let (status, body, _) = send(&fx.app, "PUT", &uri, Some(json!({ "data": doc })), None).await;
    assert_eq!(status, StatusCode::OK, "body = {body}");
    assert_eq!(body["data"]["ports"][0]["enabled"], true, "the override");
    assert_eq!(
        body["data"]["ports"][0]["equipment_enabled"], false,
        "and the unit's value is still visible beside it"
    );
    let stored = overlay_data().await;
    assert_eq!(
        stored["ports"][0]["enabled"], true,
        "an override is the placement's own value: {}",
        stored["ports"][0]
    );
    let mut doc = body["data"].clone();
    doc["ports"][0].as_object_mut().unwrap().remove("enabled");
    let (status, body, _) = send(&fx.app, "PUT", &uri, Some(json!({ "data": doc })), None).await;
    assert_eq!(status, StatusCode::OK, "body = {body}");
    assert!(
        body["data"]["ports"][0].get("enabled").is_none(),
        "clearing the override falls back to the unit: {}",
        body["data"]["ports"][0]
    );

    // Cut A2 from the type (it has no contact): the unit loses it, and its
    // reference leaves the overlay on the next read.
    let (status, body, _) = send(&fx.app, "PUT", &type_uri, Some(type_body(&["A1"])), None).await;
    assert_eq!(status, StatusCode::OK, "body = {body}");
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
    let (status, _, _) = send(&fx.app, "DELETE", &type_uri, None, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    teardown(&fx.pool, &seed).await;
}

/// A single-row cell array with these keys — the port layout of a test type.
fn one_row(keys: &[&str]) -> Value {
    let cells: Vec<Value> = keys
        .iter()
        .enumerate()
        .map(|(i, k)| json!({ "id": k, "row": 0, "col": i, "level": 0, "enabled": true }))
        .collect();
    json!({ "rows": 1, "cols": keys.len(), "levels": 1, "cells": cells })
}
