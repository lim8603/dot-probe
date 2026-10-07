//! World pack rows (ADR-067).
//!
//! A pack is a promotion output: the public API only *reads* packs
//! (`GET /world-packs`, `GET /world-packs/{id}`, `GET /maps/{id}/world-packs`).
//! The direct producer `POST /maps/{id}/world-packs` exists only behind the
//! `test-support` feature, so this suite has two halves:
//!
//! - default build — the read routes over a seeded row, and the producer route
//!   must **not** route at all;
//! - `--features test-support` — the producer validates, hashes reproducibly,
//!   and conflicts on identical content.
//!
//! Gated on `TEST_DATABASE_URL` (skips when unset, like `crud.rs`).
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution_test
//! cargo test -p probe-solution-server --test world_packs
//! cargo test -p probe-solution-server --test world_packs --features test-support
//! ```
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

mod common;
use common::{fixture, send};

/// A minimal but valid world IR (`probe_world::WorldModel` shape).
fn sample_ir() -> Value {
    json!({
        "geometry": { "structures": [], "obstacles": [], "walkable_areas": [] },
        "semantic": {
            "zones": [],
            "equipments": [
                { "id": "charger-1", "equipment_type": "charger", "pose": { "x": 1.0, "y": 2.0, "theta": 0.0 } }
            ],
            "ports": []
        },
        "operational": { "state_variables": {}, "initial_state": {}, "reservations": [] },
        "navigation": {
            "route_nodes": [
                { "id": "N1", "position": { "x": 0.0, "y": 0.0, "theta": 0.0 }, "constraints": [] },
                { "id": "N2", "position": { "x": 5.0, "y": 0.0, "theta": 0.0 }, "constraints": [] }
            ],
            "route_links": [
                { "id": "L1", "from": "N1", "to": "N2" }
            ]
        }
    })
}

async fn seed_map(pool: &PgPool) -> Uuid {
    let name = format!("wp-test-{}", Uuid::new_v4().simple());
    sqlx::query_scalar("INSERT INTO maps (name) VALUES ($1) RETURNING id")
        .bind(name)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// A pack row seeded directly — what promotion would have written.
async fn seed_pack(pool: &PgPool, map_id: Uuid) -> String {
    let hash = format!("wp-{}", Uuid::new_v4().simple());
    sqlx::query(
        "INSERT INTO world_packs (map_id, world_pack_hash, manifest, world_ir)
         VALUES ($1, $2, '{}', $3)",
    )
    .bind(map_id)
    .bind(&hash)
    .bind(sample_ir())
    .execute(pool)
    .await
    .unwrap();
    hash
}

async fn teardown(pool: &PgPool, map_id: Uuid) {
    sqlx::query("DELETE FROM world_packs WHERE map_id = $1")
        .bind(map_id)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM maps WHERE id = $1")
        .bind(map_id)
        .execute(pool)
        .await
        .unwrap();
}

#[tokio::test]
async fn read_routes_serve_a_stored_pack() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let map_id = seed_map(&fx.pool).await;
    let hash = seed_pack(&fx.pool, map_id).await;

    // Listed under the map (paged envelope).
    let (status, list) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/maps/{map_id}/world-packs"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list["total"], 1, "{list}");
    assert_eq!(list["items"][0]["world_pack_hash"], hash);
    let id = list["items"][0]["id"].as_str().unwrap().to_owned();

    // Fetch by id.
    let (status, fetched) = send(&fx.app, "GET", &format!("/api/v1/world-packs/{id}"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(fetched["world_pack_hash"], hash);
    assert_eq!(
        fetched["world_ir"]["navigation"]["route_nodes"][0]["id"],
        "N1"
    );

    teardown(&fx.pool, map_id).await;
}

/// The producer is not in a shipped build (ADR-067).
#[cfg(not(feature = "test-support"))]
#[tokio::test]
async fn producer_route_is_absent_without_test_support() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let map_id = seed_map(&fx.pool).await;
    let (status, _) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/maps/{map_id}/world-packs"),
        Some(json!({ "world_ir": sample_ir() })),
    )
    .await;
    // The path still routes GET (lineage reads), so a POST is a 405, not a 404.
    assert_eq!(
        status,
        StatusCode::METHOD_NOT_ALLOWED,
        "a pack is a promotion output — no public route may create one"
    );
    teardown(&fx.pool, map_id).await;
}

/// Deleting a map cascades its world packs, unless a solution still holds one
/// (its promotion artifact), in which case the `solutions` NO ACTION FK refuses
/// the whole delete as a 409 state conflict. The pin is written straight to the
/// column here: how a solution earns its hash is the promotion suite's business.
#[tokio::test]
async fn map_delete_cascades_packs_unless_pinned() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let (status, map) = send(
        &fx.app,
        "POST",
        "/api/v1/maps",
        Some(json!({ "name": format!("wp-cascade-{}", Uuid::new_v4().simple()) })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "map: {map}");
    let map_id = Uuid::parse_str(map["id"].as_str().unwrap()).unwrap();
    let hash = seed_pack(&fx.pool, map_id).await;

    let sol_id: Uuid = sqlx::query_scalar(
        "INSERT INTO solutions (name, map_id, world_pack_hash, robot_assignments)
         VALUES ($1, $2, $3, '[]'::jsonb) RETURNING id",
    )
    .bind(format!("wp-cascade-sol-{}", Uuid::new_v4().simple()))
    .bind(map_id)
    .bind(&hash)
    .fetch_one(&fx.pool)
    .await
    .unwrap();

    let (status, body) = send(&fx.app, "DELETE", &format!("/api/v1/maps/{map_id}"), None).await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "pinned map delete must be a 409 state conflict, got {status}: {body}"
    );
    // The refusal must not leak driver internals.
    let message = body["error"].as_str().unwrap_or_default();
    assert!(
        message.contains("still referenced"),
        "refusal must carry the domain message, got: {body}"
    );
    let still_there: i64 =
        sqlx::query_scalar("SELECT count(*) FROM world_packs WHERE world_pack_hash = $1")
            .bind(&hash)
            .fetch_one(&fx.pool)
            .await
            .unwrap();
    assert_eq!(
        still_there, 1,
        "a pinned pack must survive the refused delete"
    );

    // Unpin, then the map delete cascades the pack away.
    let (status, _) = send(
        &fx.app,
        "DELETE",
        &format!("/api/v1/solutions/{sol_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, body) = send(&fx.app, "DELETE", &format!("/api/v1/maps/{map_id}"), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "body = {body}");
    let remaining: i64 =
        sqlx::query_scalar("SELECT count(*) FROM world_packs WHERE world_pack_hash = $1")
            .bind(&hash)
            .fetch_one(&fx.pool)
            .await
            .unwrap();
    assert_eq!(remaining, 0, "map delete must cascade its packs (0022)");
}

#[cfg(feature = "test-support")]
mod producer {
    use super::{StatusCode, Uuid, fixture, json, sample_ir, seed_map, send, teardown};

    #[tokio::test]
    async fn generate_then_fetch_and_reproducible_hash() {
        let Some(fx) = fixture().await else {
            eprintln!("skipping: TEST_DATABASE_URL not set");
            return;
        };
        let map_id = seed_map(&fx.pool).await;
        let base = format!("/api/v1/maps/{map_id}/world-packs");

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

        let (status, fetched) =
            send(&fx.app, "GET", &format!("/api/v1/world-packs/{id}"), None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(fetched["world_pack_hash"], hash);

        // Same IR + same map -> same hash -> 409 (immutable, BR-SOL-07).
        let (status, _) = send(
            &fx.app,
            "POST",
            &base,
            Some(json!({ "world_ir": sample_ir() })),
        )
        .await;
        assert_eq!(status, StatusCode::CONFLICT);

        teardown(&fx.pool, map_id).await;
    }

    #[tokio::test]
    async fn invalid_ir_is_rejected() {
        let Some(fx) = fixture().await else {
            eprintln!("skipping: TEST_DATABASE_URL not set");
            return;
        };
        let map_id = seed_map(&fx.pool).await;
        let base = format!("/api/v1/maps/{map_id}/world-packs");

        // Duplicate equipment id -> world-model validation failure -> 422.
        let bad_ir = json!({
            "geometry": { "structures": [], "obstacles": [], "walkable_areas": [] },
            "semantic": {
                "zones": [],
                "equipments": [
                    { "id": "dup", "equipment_type": "charger", "pose": { "x": 0.0, "y": 0.0, "theta": 0.0 } },
                    { "id": "dup", "equipment_type": "door", "pose": { "x": 1.0, "y": 1.0, "theta": 0.0 } }
                ],
                "ports": []
            },
            "operational": { "state_variables": {}, "initial_state": {}, "reservations": [] },
            "navigation": { "route_nodes": [], "route_links": [] }
        });
        let (status, _) = send(&fx.app, "POST", &base, Some(json!({ "world_ir": bad_ir }))).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

        // Nothing was persisted.
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM world_packs WHERE map_id = $1")
            .bind(map_id)
            .fetch_one(&fx.pool)
            .await
            .unwrap();
        assert_eq!(count, 0);

        teardown(&fx.pool, map_id).await;
    }

    #[tokio::test]
    async fn unknown_map_is_404() {
        let Some(fx) = fixture().await else {
            eprintln!("skipping: TEST_DATABASE_URL not set");
            return;
        };
        let missing = Uuid::new_v4();
        let (status, _) = send(
            &fx.app,
            "POST",
            &format!("/api/v1/maps/{missing}/world-packs"),
            Some(json!({ "world_ir": sample_ir() })),
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
}

/// What promotion stored must come back as the exact pack it hashed: the fleet
/// recomputes the hash from what `InitFleet` carries (ADR-039 Amendment 4), and
/// the IR sits in JSONB, which is free to reformat what it keeps. Awkward
/// numbers are the point.
#[tokio::test]
async fn a_stored_pack_comes_back_as_the_pack_it_hashed() {
    use probe_solution_server::entities::{world_ir, world_packs};

    let Some(fx) = fixture().await else { return };
    let map_id = seed_map(&fx.pool).await;
    let background = world_ir::Background {
        map_id,
        version_id: Uuid::new_v4(),
        version_no: 3,
        content_hash: "c0ffee".to_owned(),
        crs: json!({ "kind": "local", "unit": "m" }),
        extent: json!({ "min_x": -0.1, "min_y": 1e-7, "max_x": 123_456.789, "max_y": 50.0 }),
        layer_mapping: json!({}),
    };
    let overlay = json!({
        "nodes": [
            { "id": "N1", "position": { "x": 0.1, "y": 0.2, "theta": 1.234_567_890_123_4 } },
            { "id": "N2", "position": { "x": 12.345_678_901, "y": -3.0, "theta": 0.0 } }
        ],
        "links": [ { "id": "L1", "from": "N1", "to": "N2" } ]
    });
    let assembled = world_ir::assemble(&background, &overlay, &[], &[]).expect("assembles");
    let hash = world_packs::store(&fx.pool, map_id, &assembled)
        .await
        .expect("stored");

    let pack = world_packs::pack_for(&fx.pool, &hash)
        .await
        .expect("the stored pack reproduces its hash");
    assert_eq!(pack.compute_hash().0, hash);

    let err = world_packs::pack_for(&fx.pool, &"0".repeat(64))
        .await
        .expect_err("no such pack");
    assert!(
        matches!(err, world_packs::PackError::Missing { .. }),
        "{err}"
    );

    teardown(&fx.pool, map_id).await;
}

/// A pack that cannot be read is a database error, not a verdict on the pack: a
/// rollback must not tell the operator the recorded pack is broken when the
/// database merely did not answer.
#[tokio::test]
async fn an_unreadable_database_is_not_a_broken_pack() {
    use probe_solution_server::entities::world_packs;

    let unreachable = sqlx::postgres::PgPoolOptions::new()
        .acquire_timeout(std::time::Duration::from_secs(2))
        .connect_lazy("postgres://probe@127.0.0.1:1/none")
        .expect("a lazy pool parses its URL");
    let err = world_packs::pack_for(&unreachable, &"0".repeat(64))
        .await
        .expect_err("nothing answers on port 1");
    assert!(
        matches!(err, world_packs::PackError::Database { .. }),
        "{err}"
    );
}
