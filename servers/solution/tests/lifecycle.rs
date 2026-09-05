//! Solution lifecycle + promotion gate integration test (TASK-016).
//!
//! Gated on `TEST_DATABASE_URL` (skips when unset, like `crud.rs`).
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution_test
//! cargo test -p probe-solution-server --test lifecycle
//! ```
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing (RSK-014 (3) / TASK-140).
#![allow(clippy::expect_used, clippy::unwrap_used)]

use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

mod common;
use common::{Fixture, fixture, send};

/// Insert a map + immutable `world_pack` directly (those CRUD paths belong to
/// other tasks) and return the `world_pack_hash` a solution can reference.
async fn seed_world_pack(pool: &PgPool) -> String {
    let map_id: Uuid =
        sqlx::query_scalar("INSERT INTO maps (name) VALUES ('lifecycle-test') RETURNING id")
            .fetch_one(pool)
            .await
            .unwrap();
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
    hash
}

/// A created solution plus the seed it owns, so the test can tear everything down.
struct Sol {
    id: String,
    hash: String,
}

/// Save a minimal valid overlay so the solution can clear the layout-integrity
/// gate (A3 — #106: promote now requires a saved, structurally valid overlay).
/// The overlay row cascades away with the solution, so no extra teardown.
async fn seed_overlay(fx: &Fixture, id: &str) {
    let (status, _) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{id}/overlay"),
        Some(json!({
            "data": {
                "zones": [
                    { "id": "z1", "name": "work-area", "taxonomy": "work",
                      "polygon": [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]] }
                ]
            }
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "seed overlay");
}

async fn create_solution(fx: &Fixture, profile: &str) -> Sol {
    let hash = seed_world_pack(&fx.pool).await;
    let map_id: Uuid =
        sqlx::query_scalar("SELECT map_id FROM world_packs WHERE world_pack_hash = $1")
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
            "map_id": map_id,
            "world_pack_hash": hash,
            "environment_profile": profile,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {sol}");
    assert_eq!(sol["state"], "Created");
    let id = sol["id"].as_str().unwrap().to_owned();
    seed_overlay(fx, &id).await;
    Sol { id, hash }
}

/// Remove the seeded `world_pack` + map (the solution must already be deleted).
async fn teardown_seed(pool: &PgPool, hash: &str) {
    let map_id: Option<Uuid> =
        sqlx::query_scalar("DELETE FROM world_packs WHERE world_pack_hash = $1 RETURNING map_id")
            .bind(hash)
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

/// Create a second solution on the same map/world-pack as `hash`.
async fn create_solution_on(fx: &Fixture, hash: &str, name: &str) -> String {
    let map_id: Uuid =
        sqlx::query_scalar("SELECT map_id FROM world_packs WHERE world_pack_hash = $1")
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
            "map_id": map_id,
            "world_pack_hash": hash,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {sol}");
    let id = sol["id"].as_str().unwrap().to_owned();
    seed_overlay(fx, &id).await;
    id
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

    // Promote A — server-evaluated checks pass (pack belongs to map, no SW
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

    // Promote B on the same map — the switch retires A atomically.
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
    // Pack from one map pinned against a *different* map — the map
    // integrity check must fail.
    let hash_a = seed_world_pack(&fx.pool).await;
    let hash_b = seed_world_pack(&fx.pool).await;
    let map_b: Uuid =
        sqlx::query_scalar("SELECT map_id FROM world_packs WHERE world_pack_hash = $1")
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
            "map_id": map_b,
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

    // Re-pin to a pack of a *different* map is refused at write time (422)
    // — the integrity invariant is enforced where the pin changes, not only
    // at the gate. (The solution's map is map_b; hash_a is map_a's.)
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
async fn promote_requires_a_saved_overlay() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    // Valid pack/map pin (pack check passes) but no overlay saved — the layout
    // integrity gate must fail purely on the missing overlay (A3 — #106).
    let hash = seed_world_pack(&fx.pool).await;
    let map_id: Uuid =
        sqlx::query_scalar("SELECT map_id FROM world_packs WHERE world_pack_hash = $1")
            .bind(&hash)
            .fetch_one(&fx.pool)
            .await
            .unwrap();
    let (status, sol) = send(
        &fx.app,
        "POST",
        "/api/v1/solutions",
        Some(json!({ "name": "no-overlay", "map_id": map_id, "world_pack_hash": hash })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {sol}");
    let id = sol["id"].as_str().unwrap().to_owned();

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

    // Saving a valid overlay clears the gate.
    seed_overlay(&fx, &id).await;
    let (status, outcome) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/promote"),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {outcome}");
    assert_eq!(outcome["promoted"], true);
    assert_eq!(outcome["gate"]["layout_integrity_passed"], true);

    sql_cleanup(&fx.pool, &[&id]).await;
    teardown_seed(&fx.pool, &hash).await;
}

#[tokio::test]
async fn promote_fails_on_structurally_invalid_overlay() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    // Inject a structurally invalid overlay directly (a link referencing an
    // unknown node), bypassing the write-time validator, to prove the gate
    // re-validates stored geometry rather than trusting write-time checks
    // (A3 — #106 defense-in-depth).
    let hash = seed_world_pack(&fx.pool).await;
    let map_id: Uuid =
        sqlx::query_scalar("SELECT map_id FROM world_packs WHERE world_pack_hash = $1")
            .bind(&hash)
            .fetch_one(&fx.pool)
            .await
            .unwrap();
    let (status, sol) = send(
        &fx.app,
        "POST",
        "/api/v1/solutions",
        Some(json!({ "name": "bad-overlay", "map_id": map_id, "world_pack_hash": hash })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {sol}");
    let id = sol["id"].as_str().unwrap().to_owned();

    let bad = json!({
        "nodes": [],
        "links": [{ "id": "l1", "from": "ghost", "to": "ghost", "direction": "Forward" }]
    });
    sqlx::query("INSERT INTO overlays (solution_id, data) VALUES ($1, $2::jsonb)")
        .bind(Uuid::parse_str(&id).unwrap())
        .bind(serde_json::to_string(&bad).unwrap())
        .execute(&fx.pool)
        .await
        .unwrap();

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

    sql_cleanup(&fx.pool, &[&id]).await;
    teardown_seed(&fx.pool, &hash).await;
}

/// A route graph that every structural rule accepts, but that a robot cannot
/// actually traverse, must not go live (D3 — #108).
#[tokio::test]
async fn promote_fails_on_an_unreachable_route_graph_and_names_the_nodes() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let hash = seed_world_pack(&fx.pool).await;
    let map_id: Uuid =
        sqlx::query_scalar("SELECT map_id FROM world_packs WHERE world_pack_hash = $1")
            .bind(&hash)
            .fetch_one(&fx.pool)
            .await
            .unwrap();
    let (status, sol) = send(
        &fx.app,
        "POST",
        "/api/v1/solutions",
        Some(json!({ "name": "stranded-graph", "map_id": map_id, "world_pack_hash": hash })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {sol}");
    let id = sol["id"].as_str().unwrap().to_owned();

    let pose = |x: f64| json!({ "x": x, "y": 0.0, "theta": 0.0 });
    // `dock` is linked, one-way inbound: structurally valid — every endpoint
    // names a real node — and a robot that drives in never drives out. Saved
    // through the API on purpose: this geometry is *accepted* at write time,
    // which is exactly why the gate has to be the one that catches it.
    let stranded = json!({
        "nodes": [
            { "id": "n1", "position": pose(0.0) },
            { "id": "n2", "position": pose(1.0) },
            { "id": "dock", "position": pose(2.0) }
        ],
        "links": [
            { "id": "l1", "from": "n1", "to": "n2", "direction": "Bidirectional" },
            { "id": "l2", "from": "n2", "to": "dock", "direction": "Forward" }
        ]
    });
    let (status, _) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{id}/overlay"),
        Some(json!({ "data": stranded })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "the editor must still accept this");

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
    // "layout integrity failed" over a layout that looks fine is a dead end —
    // the record has to name what to fix.
    let detail = outcome["gate"]["layout_integrity_detail"]
        .as_str()
        .expect("a failed reachability check records its reason");
    assert!(detail.contains("dock"), "detail = {detail}");

    // Closing the loop makes the same layout promotable — the check is about
    // traversability, not about having drawn fewer nodes.
    let connected = json!({
        "nodes": [
            { "id": "n1", "position": pose(0.0) },
            { "id": "n2", "position": pose(1.0) },
            { "id": "dock", "position": pose(2.0) }
        ],
        "links": [
            { "id": "l1", "from": "n1", "to": "n2", "direction": "Bidirectional" },
            { "id": "l2", "from": "n2", "to": "dock", "direction": "Bidirectional" }
        ]
    });
    let (status, _) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{id}/overlay"),
        Some(json!({ "data": connected })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, outcome) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/promote"),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {outcome}");
    assert_eq!(outcome["gate"]["layout_integrity_passed"], true);
    assert!(outcome["gate"]["layout_integrity_detail"].is_null());
    assert_eq!(outcome["promoted"], true);

    sql_cleanup(&fx.pool, &[&id]).await;
    teardown_seed(&fx.pool, &hash).await;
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

    // Robot assignments stay writable on live (operational mapping). The row
    // must name a real model (design ④ validation) — seed one.
    let (status, model) = send(
        &fx.app,
        "POST",
        "/api/v1/robot-models",
        Some(json!({
            "name": common::name("lifecycle-model"),
            "robot_type": "AMR",
            "capabilities": [],
            "capability_params": {},
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {model}");
    let model_id = model["id"].as_str().unwrap().to_owned();
    let (status, row) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{id}/robot-assignments"),
        Some(json!({ "robot_assignments": [{ "model_id": model_id, "count": 2 }] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {row}");
    assert_eq!(row["robot_assignments"][0]["model_id"], model_id);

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

    // ADR-020 축 2: the clone carries the source's overlay, not an empty layout.
    // Before #107 it started blank, which A3's overlay-aware Layout Integrity
    // gate (#106) then rejected — the clone could never be promoted.
    let (status, overlay) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/solutions/{copy_id}/overlay"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        overlay["data"]["zones"][0]["name"], "work-area",
        "cloned overlay geometry = {overlay}"
    );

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
    let operator_token = common::role_token(&fx, "operator", "Operator").await;

    let reply = common::request(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/promote"),
        Some(json!({})),
        common::Opts {
            token: Some(&operator_token),
            ..common::Opts::default()
        },
    )
    .await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);

    // The manual gate record is equally Administrator-only — otherwise any
    // authenticated user could self-assert an all-green gate.
    let reply = common::request(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/promotion-gates"),
        Some(json!({ "replay_passed": true })),
        common::Opts {
            token: Some(&operator_token),
            ..common::Opts::default()
        },
    )
    .await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);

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
