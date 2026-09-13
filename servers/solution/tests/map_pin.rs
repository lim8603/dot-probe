//! Background-version pin (ADR-020 §4 `MapPin`, migration 0045): a solution
//! pins the published version it is built on — chosen or defaulted to the
//! newest at creation, re-pinned explicitly, kept by clone, and protecting
//! the version from deletion.
//!
//! Gated on `TEST_DATABASE_URL` like the other suites: unset ⇒ skip.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use axum::Router;
use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

mod common;
use common::fixture;

async fn send(app: &Router, method: &str, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
    let reply = common::admin_request(app, method, uri, body, None).await;
    (reply.status, reply.body)
}

/// A map with `n` published versions, seeded straight into the tables — the
/// publish pipeline (import → job → tiles) is its own suite.
async fn seed_map(pool: &PgPool, tag: &str, versions: i32) -> (Uuid, Vec<Uuid>, String) {
    let map_id: Uuid = sqlx::query_scalar("INSERT INTO maps (name) VALUES ($1) RETURNING id")
        .bind(common::name(tag))
        .fetch_one(pool)
        .await
        .unwrap();
    let mut ids = Vec::new();
    for no in 1..=versions {
        let id: Uuid = sqlx::query_scalar(
            "INSERT INTO map_versions
                (map_id, version_no, content_hash, source_format, source_filename,
                 source_size_bytes, storage_path, layer_mapping, crs, extent,
                 tile_min_zoom, tile_max_zoom, tile_count)
             VALUES ($1, $2, $3, 'dxf', 'site.dxf', 1, $4, '[]',
                     '{\"unit_scale\":1,\"origin_x\":0,\"origin_y\":0,\"y_axis_down\":false}',
                     '{\"min_x\":0,\"min_y\":0,\"max_x\":10,\"max_y\":10}', 0, 0, 0)
             RETURNING id",
        )
        .bind(map_id)
        .bind(no)
        .bind(format!("hash-{}", Uuid::new_v4().simple()))
        .bind(format!("t-map-pin/{map_id}/v{no}"))
        .fetch_one(pool)
        .await
        .unwrap();
        ids.push(id);
    }
    let hash = format!("test-{}", Uuid::new_v4().simple());
    sqlx::query(
        "INSERT INTO world_packs (map_id, world_pack_hash, manifest, world_ir)
         VALUES ($1, $2, '{}', '{}')",
    )
    .bind(map_id)
    .bind(&hash)
    .execute(pool)
    .await
    .unwrap();
    (map_id, ids, hash)
}

async fn teardown(pool: &PgPool, map_id: Uuid, hash: &str) {
    for sql in [
        "DELETE FROM overlays WHERE solution_id IN (SELECT id FROM solutions WHERE map_id = $1)",
        "DELETE FROM audit_log WHERE target_type = 'solution' AND target_id IN (SELECT id FROM solutions WHERE map_id = $1)",
        "DELETE FROM solutions WHERE map_id = $1",
        "DELETE FROM map_versions WHERE map_id = $1",
        "DELETE FROM maps WHERE id = $1",
    ] {
        sqlx::query(sql).bind(map_id).execute(pool).await.unwrap();
    }
    sqlx::query("DELETE FROM world_packs WHERE world_pack_hash = $1")
        .bind(hash)
        .execute(pool)
        .await
        .unwrap();
}

/// The list row says what it is built on (TASK-178 S1-a, 0065): background
/// name, pinned number and the newest number, so the list can flag a solution
/// whose background has moved on without fetching every version list.
#[tokio::test]
async fn a_list_row_names_its_background_and_whether_it_moved_on() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let app = &fx.app;
    let (map_id, versions, hash) = seed_map(&fx.pool, "list-row", 2).await;
    let map_name: String = sqlx::query_scalar("SELECT name FROM maps WHERE id = $1")
        .bind(map_id)
        .fetch_one(&fx.pool)
        .await
        .unwrap();
    let prefix = common::name("list-row");
    for (suffix, version) in [("old", versions[0]), ("new", versions[1])] {
        let body = json!({
            "name": format!("{prefix}-{suffix}"),
            "map_id": map_id,
            "map_version_id": version,
        });
        let (status, created) = send(app, "POST", "/api/v1/solutions", Some(body)).await;
        assert_eq!(status, StatusCode::CREATED, "body = {created}");
    }

    let uri = format!("/api/v1/solutions?sort=name:asc&filter[name]={prefix}");
    let (status, page) = send(app, "GET", &uri, None).await;
    assert_eq!(status, StatusCode::OK, "body = {page}");
    let rows = page["items"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "body = {page}");
    // `new` sorts before `old`: pinned to the newest, nothing to update.
    assert_eq!(rows[0]["map_name"], json!(map_name));
    assert_eq!(rows[0]["map_version_no"], 2);
    assert_eq!(rows[0]["map_latest_version_no"], 2);
    // Pinned to v1 while v2 exists — the row the list calls 「업데이트 가능」.
    assert_eq!(rows[1]["map_version_no"], 1);
    assert_eq!(rows[1]["map_latest_version_no"], 2);
    // Flattened, not nested: the row is still a solution.
    assert_eq!(rows[1]["map_version_id"], json!(versions[0]));
    assert!(rows[1].get("solution").is_none(), "body = {page}");

    // Only the list carries them — a single read is a plain `Solution`.
    let id = rows[1]["id"].as_str().unwrap();
    let (status, one) = send(app, "GET", &format!("/api/v1/solutions/{id}"), None).await;
    assert_eq!(status, StatusCode::OK, "body = {one}");
    assert!(one.get("map_name").is_none(), "body = {one}");

    teardown(&fx.pool, map_id, &hash).await;
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn a_solution_pins_a_background_version_and_keeps_it() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let app = &fx.app;
    let (map_id, versions, hash) = seed_map(&fx.pool, "map-pin", 2).await;
    let (other_map, other_versions, other_hash) = seed_map(&fx.pool, "map-pin-other", 1).await;
    let create = |name: &str, version: Option<Uuid>| {
        json!({
            "name": common::name(name),
            "map_id": map_id,
            "map_version_id": version,
        })
    };

    // Omitted = the newest published version at creation time.
    let (status, defaulted) = send(
        app,
        "POST",
        "/api/v1/solutions",
        Some(create("pin-default", None)),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {defaulted}");
    assert_eq!(defaulted["map_version_id"], json!(versions[1]));

    // Chosen = that version, even when it is not the newest.
    let (status, chosen) = send(
        app,
        "POST",
        "/api/v1/solutions",
        Some(create("pin-v1", Some(versions[0]))),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {chosen}");
    assert_eq!(chosen["map_version_id"], json!(versions[0]));
    let chosen_id = chosen["id"].as_str().unwrap().to_owned();

    // Another map's version is refused — a layout cannot sit on another site.
    let (status, body) = send(
        app,
        "POST",
        "/api/v1/solutions",
        Some(create("pin-cross", Some(other_versions[0]))),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");

    // Re-pin ("배경 업데이트") moves a draft to v2; absent keeps it.
    let (status, repinned) = send(
        app,
        "PUT",
        &format!("/api/v1/solutions/{chosen_id}"),
        Some(json!({ "name": chosen["name"], "map_version_id": versions[1] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {repinned}");
    assert_eq!(repinned["map_version_id"], json!(versions[1]));
    let (status, kept) = send(
        app,
        "PUT",
        &format!("/api/v1/solutions/{chosen_id}"),
        Some(json!({ "name": chosen["name"] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {kept}");
    assert_eq!(kept["map_version_id"], json!(versions[1]));
    let (status, body) = send(
        app,
        "PUT",
        &format!("/api/v1/solutions/{chosen_id}"),
        Some(json!({ "name": chosen["name"], "map_version_id": other_versions[0] })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");

    // Clone keeps the pin (ADR-020 축 2).
    let (status, cloned) = send(
        app,
        "POST",
        &format!("/api/v1/solutions/{chosen_id}/clone"),
        Some(json!({ "name": common::name("pin-clone") })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {cloned}");
    assert_eq!(cloned["map_version_id"], json!(versions[1]));

    // A pinned version cannot be deleted; an unpinned older one can.
    let (status, body) = send(
        app,
        "DELETE",
        &format!("/api/v1/maps/{map_id}/versions/{}", versions[1]),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");
    let (status, body) = send(
        app,
        "DELETE",
        &format!("/api/v1/maps/{map_id}/versions/{}", versions[0]),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "body = {body}");

    teardown(&fx.pool, map_id, &hash).await;
    teardown(&fx.pool, other_map, &other_hash).await;
}
