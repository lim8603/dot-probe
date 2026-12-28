//! Solution lifecycle + promotion gate integration test.
//!
//! Gated on `TEST_DATABASE_URL` (skips when unset, like `crud.rs`).
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution_test
//! cargo test -p probe-solution-server --test lifecycle
//! ```
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use axum::http::StatusCode;
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

mod common;

/// One recorded check of a gate (ADR-075 list shape), by catalogue key.
fn check<'a>(gate: &'a serde_json::Value, key: &str) -> &'a serde_json::Value {
    gate["checks"]
        .as_array()
        .and_then(|items| items.iter().find(|c| c["key"] == key))
        .unwrap_or(&serde_json::Value::Null)
}
use common::{Fixture, fixture, send};

/// Inserts a map with one published version + an immutable `world_pack` row
/// directly (those CRUD paths have their own suites).
///
/// The hash is only the teardown key: a solution does not reference it (ADR-067).
/// The map version is what a created solution pins and promotion assembles on.
async fn seed_world_pack(pool: &PgPool) -> String {
    let map_id: Uuid =
        sqlx::query_scalar("INSERT INTO maps (name) VALUES ('lifecycle-test') RETURNING id")
            .fetch_one(pool)
            .await
            .unwrap();
    common::seed_map_version(pool, map_id, 1).await;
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
    name: String,
    hash: String,
}

/// Saves a minimal valid overlay so the solution can clear the layout gate:
/// promotion requires a saved, structurally valid overlay with a node for the
/// roster to stand on. The overlay row cascades away with the solution, so no
/// extra teardown.
async fn seed_overlay(fx: &Fixture, id: &str) {
    let (status, _) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{id}/overlay"),
        Some(json!({ "data": common::promotable_overlay() })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "seed overlay");
}

/// The background version a solution row pins (`map_version_id`), as JSON.
async fn sol_row_version(fx: &Fixture, id: &str) -> serde_json::Value {
    let version: Option<Uuid> =
        sqlx::query_scalar("SELECT map_version_id FROM solutions WHERE id = $1")
            .bind(Uuid::parse_str(id).unwrap())
            .fetch_one(&fx.pool)
            .await
            .unwrap();
    json!(version)
}

async fn create_solution(fx: &Fixture, profile: &str) -> Sol {
    let name = common::name("sol");
    let hash = seed_world_pack(&fx.pool).await;
    let map_id: Uuid =
        sqlx::query_scalar("SELECT map_id FROM world_packs WHERE world_pack_hash = $1")
            .bind(&hash)
            .fetch_one(&fx.pool)
            .await
            .unwrap();
    // A simulation-profile solution names its two simulators or `start` refuses
    // (ADR-070). Seeded for every profile but LIVE, which `create` refuses them on;
    // this suite starts solutions in both modes.
    let simulators = if profile == "LIVE" {
        None
    } else {
        Some(common::seed_simulators(&fx.pool).await)
    };
    let (status, sol) = send(
        &fx.app,
        "POST",
        "/api/v1/solutions",
        Some(json!({
            "name": name,
            "map_id": map_id,
            "environment_profile": profile,
            "robot_assignments": common::seed_roster(&fx.pool).await,
            "sim_order_sw_instance_id": simulators.map(|(order, _)| order),
            "sim_robot_sw_instance_id": simulators.map(|(_, robot)| robot),
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {sol}");
    assert_eq!(sol["state"], "Created");
    let id = sol["id"].as_str().unwrap().to_owned();
    seed_overlay(fx, &id).await;
    if profile == "LIVE" {
        common::ensure_live_fleet(&fx.pool, &id).await;
    }
    Sol { id, name, hash }
}

/// Put solution `id` in `state` directly, as a stop leaves it while its fleet
/// ends the work.
async fn set_state(pool: &PgPool, id: &str, state: &str) {
    sqlx::query("UPDATE solutions SET state = $2 WHERE id = $1")
        .bind(Uuid::parse_str(id).unwrap())
        .bind(state)
        .execute(pool)
        .await
        .unwrap();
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
    common::retire_dead_live_addresses(&fx.pool).await;
    common::claim_solution_addresses(&fx.pool, id).await;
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
    common::retire_dead_live_addresses(&fx.pool).await;
    common::claim_solution_addresses(&fx.pool, id).await;
    let (status, _) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/start"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Profile change blocked while running -> 409.
    let (status, _) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{id}/environment-profile"),
        Some(json!({ "profile": "LIVE" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Delete blocked while running -> 409.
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

/// A running solution with a fleet stops through `Stopping` (PROP-003 D5). The
/// fleet's `FleetReleased` settles it; for a fleet that will not come back an
/// Administrator confirms it. While stopping it cannot be deleted, and a live
/// solution stops only gracefully.
#[tokio::test]
async fn a_stopping_solution_is_settled_by_the_fleet_or_an_administrator() {
    use probe_proto::fleetsignal::FleetReleasedRequest;
    use probe_proto::fleetsignal::fleet_signal_service_server::FleetSignalService as _;

    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let sol = create_solution(&fx, "SIMULATION").await;
    let id = sol.id.clone();
    let uuid = Uuid::parse_str(&id).unwrap();
    let set_state = |state: &'static str| {
        let pool = fx.pool.clone();
        async move {
            sqlx::query("UPDATE solutions SET state = $2 WHERE id = $1")
                .bind(uuid)
                .bind(state)
                .execute(&pool)
                .await
                .unwrap();
        }
    };
    let state_now = || {
        let pool = fx.pool.clone();
        async move {
            sqlx::query_scalar::<_, String>("SELECT state FROM solutions WHERE id = $1")
                .bind(uuid)
                .fetch_one(&pool)
                .await
                .unwrap()
        }
    };

    // As a stop leaves it while the fleet ends the work the solution started.
    set_state("Stopping").await;
    let (status, _) = send(&fx.app, "DELETE", &format!("/api/v1/solutions/{id}"), None).await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "its fleet may still be working"
    );

    // The fleet lets it go; a second word changes nothing.
    let signal = probe_solution_server::fleet_signal::FleetSignal::new(fx.pool.clone());
    let released = |id: String| FleetReleasedRequest {
        envelope: None,
        solution_id: id,
    };
    let reply = signal
        .fleet_released(tonic::Request::new(released(id.clone())))
        .await
        .unwrap()
        .into_inner();
    assert!(reply.accepted);
    assert_eq!(state_now().await, "Stopped");
    let reply = signal
        .fleet_released(tonic::Request::new(released(id.clone())))
        .await
        .unwrap()
        .into_inner();
    assert!(!reply.accepted, "only a stopping solution is settled");

    // A fleet that never answers: an Administrator settles it, a Manager cannot.
    set_state("Stopping").await;
    let manager = common::role_token(&fx, "stop-manager", "Manager").await;
    let confirm = format!("/api/v1/solutions/{id}/confirm-stop");
    let reply = common::request(
        &fx.app,
        "POST",
        &confirm,
        None,
        common::Opts {
            token: Some(&manager),
            ..common::Opts::default()
        },
    )
    .await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
    let (status, row) = send(&fx.app, "POST", &confirm, None).await;
    assert_eq!(status, StatusCode::OK, "body = {row}");
    assert_eq!(row["state"], "Stopped");
    let (status, _) = send(&fx.app, "POST", &confirm, None).await;
    assert_eq!(status, StatusCode::CONFLICT, "nothing is stopping any more");

    // A live solution drains; stopping it at once is refused.
    sqlx::query("UPDATE solutions SET lifecycle = 'live', state = 'Running(Live)' WHERE id = $1")
        .bind(uuid)
        .execute(&fx.pool)
        .await
        .unwrap();
    let stop = format!("/api/v1/solutions/{id}/stop");
    let (status, _) = send(&fx.app, "POST", &stop, Some(json!({ "mode": "immediate" }))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    // No fleet is wired in this suite, so a graceful stop has nothing to wait for.
    let (status, row) = send(&fx.app, "POST", &stop, Some(json!({ "mode": "graceful" }))).await;
    assert_eq!(status, StatusCode::OK, "body = {row}");
    assert_eq!(row["state"], "Stopped");

    sql_cleanup(&fx.pool, &[&id]).await;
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
    common::retire_dead_live_addresses(&fx.pool).await;
    common::claim_solution_addresses(&fx.pool, id).await;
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
            "checks": [
                { "key": "route_connected", "status": "passed" },
                { "key": "background_assembles", "status": "passed" },
                { "key": "pins_resolve", "status": "passed" }
            ]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    common::retire_dead_live_addresses(&fx.pool).await;
    common::claim_solution_addresses(&fx.pool, id).await;
    let (status, _) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/start"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // Promote -> live -> Running(Live).
    common::ensure_live_fleet(&fx.pool, id).await;
    let (status, outcome) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/promote"),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {outcome}");
    assert_eq!(outcome["promoted"], true);
    common::retire_dead_live_addresses(&fx.pool).await;
    common::claim_solution_addresses(&fx.pool, id).await;
    let (status, started) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/start"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(started["state"], "Running(Live)");

    // Stopping and restarting a live solution works without a gate re-check.
    let (status, stopped) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/stop"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {stopped}");
    common::retire_dead_live_addresses(&fx.pool).await;
    common::claim_solution_addresses(&fx.pool, id).await;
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
            "name": common::name(name),
            "map_id": map_id,
            "robot_assignments": common::seed_roster(&fx.pool).await,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {sol}");
    let id = sol["id"].as_str().unwrap().to_owned();
    seed_overlay(fx, &id).await;
    common::ensure_live_fleet(&fx.pool, &id).await;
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
#[allow(
    clippy::too_many_lines,
    reason = "one promotion walked through both solutions' starts in order"
)]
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

    // Promote A: the server-evaluated checks pass, so it goes live and the
    // profile flips to LIVE.
    common::ensure_live_fleet(&fx.pool, a).await;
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
    // Live has no simulators (ADR-070): the two it simulated with are let go for the
    // next solution.
    assert!(
        outcome["solution"]["sim_order_sw_instance_id"].is_null()
            && outcome["solution"]["sim_robot_sw_instance_id"].is_null(),
        "body = {outcome}"
    );
    assert_eq!(
        check(&outcome["gate"], "background_assembles")["status"],
        "passed"
    );
    // The replay check is on record as skipped, never a green light nobody ran (ADR-075).
    assert_eq!(check(&outcome["gate"], "replay")["status"], "skipped");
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
    common::retire_dead_live_addresses(&fx.pool).await;
    common::claim_solution_addresses(&fx.pool, &a).await;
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
    common::retire_dead_live_addresses(&fx.pool).await;
    common::claim_solution_addresses(&fx.pool, &b).await;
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

    // Stopping, it is still in use: its fleet may be ending its work.
    set_state(&fx.pool, &b, "Stopping").await;
    let (status, _) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{a}/promote"),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    set_state(&fx.pool, &b, "Stopped").await;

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
    // A map with **no published version**: the solution pins nothing, so the
    // `background_assembles` check (pinned background version published and IR
    // assembles, ADR-067) must fail with a detail that says so.
    let map_id: Uuid =
        sqlx::query_scalar("INSERT INTO maps (name) VALUES ('lifecycle-unpublished') RETURNING id")
            .fetch_one(&fx.pool)
            .await
            .unwrap();
    let (status, sol) = send(
        &fx.app,
        "POST",
        "/api/v1/solutions",
        Some(json!({ "name": "integrity-mismatch", "map_id": map_id })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {sol}");
    assert!(sol["map_version_id"].is_null(), "nothing to pin: {sol}");
    assert!(
        sol["world_pack_hash"].is_null(),
        "a draft has no artifact: {sol}"
    );
    let id = sol["id"].as_str().unwrap().to_owned();
    seed_overlay(&fx, &id).await;

    // Not forced -> outcome carries the failing gate, no transition.
    common::ensure_live_fleet(&fx.pool, &id).await;
    let (status, outcome) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/promote"),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {outcome}");
    assert_eq!(outcome["promoted"], false);
    assert_eq!(
        check(&outcome["gate"], "background_assembles")["status"],
        "failed"
    );
    assert_eq!(outcome["solution"]["lifecycle"], "draft");
    assert_eq!(
        check(&outcome["gate"], "background_assembles")["detail_code"],
        "gate.background_not_pinned",
        "background_assembles names the missing version: {outcome}"
    );

    // Force without a reason -> 422.
    common::ensure_live_fleet(&fx.pool, &id).await;
    let (status, _) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/promote"),
        Some(json!({ "force_approved": true })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // The world pack is not an input any more (ADR-067): a client still sending
    // the key, on update as on create, is refused at write time (422) rather than
    // silently ignored.
    let (status, _) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{id}"),
        Some(json!({ "name": "integrity-mismatch", "world_pack_hash": "0".repeat(64) })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = send(
        &fx.app,
        "POST",
        "/api/v1/solutions",
        Some(json!({ "name": "old-client", "map_id": map_id, "world_pack_hash": "0".repeat(64) })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // Force with a reason still cannot make a live solution without a world pack:
    // nothing assembled, so there is nothing for the fleet to run. The attempt
    // stays on record.
    common::ensure_live_fleet(&fx.pool, &id).await;
    let (status, body) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/promote"),
        Some(json!({ "force_approved": true, "force_reason": "override for test" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");
    assert_eq!(body["reason_code"], "live_needs_world_pack", "{body}");
    let (_, row) = send(&fx.app, "GET", &format!("/api/v1/solutions/{id}"), None).await;
    assert_eq!(row["lifecycle"], "draft");
    let recorded: i64 =
        sqlx::query_scalar("SELECT count(*) FROM promotion_gates WHERE solution_id = $1")
            .bind(Uuid::parse_str(&id).unwrap())
            .fetch_one(&fx.pool)
            .await
            .unwrap();
    assert_eq!(recorded, 2, "both attempts are on record");

    sql_cleanup(&fx.pool, &[&id]).await;
    sqlx::query("DELETE FROM maps WHERE id = $1")
        .bind(map_id)
        .execute(&fx.pool)
        .await
        .unwrap();
}

#[tokio::test]
async fn promote_requires_a_saved_overlay() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    // Valid map pin but no overlay saved: the layout check must fail, and saving a
    // valid overlay clears it.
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
            "name": "no-overlay",
            "map_id": map_id,
            "robot_assignments": common::seed_roster(&fx.pool).await,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {sol}");
    let id = sol["id"].as_str().unwrap().to_owned();

    common::ensure_live_fleet(&fx.pool, &id).await;
    let (status, outcome) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/promote"),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {outcome}");
    assert_eq!(outcome["promoted"], false);
    assert_eq!(
        check(&outcome["gate"], "background_assembles")["status"],
        "failed"
    );
    assert_eq!(outcome["solution"]["lifecycle"], "draft");

    // Saving a valid overlay clears the gate.
    seed_overlay(&fx, &id).await;
    common::ensure_live_fleet(&fx.pool, &id).await;
    let (status, outcome) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/promote"),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {outcome}");
    assert_eq!(outcome["promoted"], true);
    assert_eq!(
        check(&outcome["gate"], "background_assembles")["status"],
        "passed"
    );
    // Promotion produced the artifact (ADR-067): a 64-hex content hash whose row
    // exists for this map, assembled from the pinned version.
    let produced = outcome["solution"]["world_pack_hash"]
        .as_str()
        .expect("live solution carries its world pack hash");
    assert_eq!(produced.len(), 64, "{outcome}");
    let (status, pack) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/world-packs?filter[world_pack_hash]={produced}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(pack["total"], 1, "{pack}");
    assert_eq!(pack["items"][0]["map_id"], json!(map_id));
    assert_eq!(pack["items"][0]["meta_mapping"]["version_no"], 1);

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
    // re-validates stored geometry rather than trusting write-time checks.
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
        Some(json!({ "name": "bad-overlay", "map_id": map_id })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {sol}");
    let id = sol["id"].as_str().unwrap().to_owned();

    let bad = json!({
        "nodes": [],
        "links": [{ "id": "l1", "from": "ghost", "to": "ghost" }]
    });
    sqlx::query("INSERT INTO overlays (solution_id, data) VALUES ($1, $2::jsonb)")
        .bind(Uuid::parse_str(&id).unwrap())
        .bind(serde_json::to_string(&bad).unwrap())
        .execute(&fx.pool)
        .await
        .unwrap();

    common::ensure_live_fleet(&fx.pool, &id).await;
    let (status, outcome) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/promote"),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {outcome}");
    assert_eq!(outcome["promoted"], false);
    let assembled = check(&outcome["gate"], "background_assembles");
    assert_eq!(assembled["status"], "failed");
    assert_eq!(assembled["detail_code"], "gate.overlay_invalid");
    assert!(
        assembled["detail_params"]["reason"].is_string(),
        "a shape the editor cannot make stays English: {assembled}"
    );

    // A fault the editor can make goes in as a message of its own.
    let stale = json!({ "zones": [{
        "id": "z1", "taxonomy": "work", "wait_models": [],
        "polygon": [[0, 0], [1, 0], [1, 1]]
    }] });
    sqlx::query("UPDATE overlays SET data = $2::jsonb WHERE solution_id = $1")
        .bind(Uuid::parse_str(&id).unwrap())
        .bind(serde_json::to_string(&stale).unwrap())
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
    let reason = &check(&outcome["gate"], "background_assembles")["detail_params"]["reason"];
    assert_eq!(
        reason["code"], "overlay.wait_models_on_other_zone",
        "{reason}"
    );
    assert_eq!(reason["params"]["zone"], "z1");

    sql_cleanup(&fx.pool, &[&id]).await;
    teardown_seed(&fx.pool, &hash).await;
}

/// A route graph that every structural rule accepts, but that a robot cannot
/// actually traverse, must not go live.
#[tokio::test]
#[expect(
    clippy::too_many_lines,
    reason = "one layout drawn twice: broken, then closed — splitting it would hide that it is the same drawing"
)]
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
        Some(json!({
            "name": "stranded-graph",
            "map_id": map_id,
            "robot_assignments": common::seed_roster(&fx.pool).await,
        })),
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
            { "id": "l1", "from": "n1", "to": "n2" },
            { "id": "l1~r", "from": "n2", "to": "n1" },
            { "id": "l2", "from": "n2", "to": "dock" }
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

    common::ensure_live_fleet(&fx.pool, &id).await;
    let (status, outcome) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/promote"),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {outcome}");
    assert_eq!(outcome["promoted"], false);
    assert_eq!(
        check(&outcome["gate"], "route_connected")["status"],
        "failed"
    );
    // Assembly does not wait for the route verdict: a defect waived for this site
    // still needs a pack to run.
    assert_eq!(
        check(&outcome["gate"], "background_assembles")["status"],
        "passed"
    );
    let route = check(&outcome["gate"], "route_connected");
    assert_eq!(route["detail_code"], "gate.route_disconnected", "{route}");
    let groups = &route["detail_params"]["groups"];
    assert_eq!(groups[0]["code"], "gate.nodes_no_exit", "{route}");
    assert_eq!(groups[0]["params"], json!({ "nodes": ["dock"] }), "{route}");

    // Closing the loop makes the same layout promotable — the check is about
    // traversability, not about having drawn fewer nodes.
    let connected = json!({
        "nodes": [
            { "id": "n1", "position": pose(0.0) },
            { "id": "n2", "position": pose(1.0) },
            { "id": "dock", "position": pose(2.0) }
        ],
        "links": [
            { "id": "l1", "from": "n1", "to": "n2" },
            { "id": "l1~r", "from": "n2", "to": "n1" },
            { "id": "l2", "from": "n2", "to": "dock" },
            { "id": "l2~r", "from": "dock", "to": "n2" }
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
    common::ensure_live_fleet(&fx.pool, &id).await;
    let (status, outcome) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/promote"),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {outcome}");
    assert_eq!(
        check(&outcome["gate"], "route_connected")["status"],
        "passed"
    );
    assert!(check(&outcome["gate"], "route_connected")["detail"].is_null());
    assert_eq!(
        check(&outcome["gate"], "background_assembles")["status"],
        "passed"
    );
    assert_eq!(outcome["promoted"], true);

    sql_cleanup(&fx.pool, &[&id]).await;
    teardown_seed(&fx.pool, &hash).await;
}

/// The composition checks: an empty roster is a blocking failure, a roster
/// larger than the enabled nodes is another, and the charger ratio is advisory:
/// on record, never in the way.
#[tokio::test]
#[expect(
    clippy::too_many_lines,
    reason = "three verdicts on one solution — splitting would hide that the roster is the only thing that changes"
)]
async fn promote_refuses_an_empty_roster_and_names_the_composition_checks() {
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
        Some(json!({ "name": "no-robots", "map_id": map_id })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {sol}");
    let id = sol["id"].as_str().unwrap().to_owned();
    seed_overlay(&fx, &id).await;

    common::ensure_live_fleet(&fx.pool, &id).await;
    let (status, outcome) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/promote"),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {outcome}");
    assert_eq!(outcome["promoted"], false, "{outcome}");
    assert_eq!(
        check(&outcome["gate"], "robots_assigned")["status"],
        "failed"
    );
    // The layout itself is fine — the failure is the roster, and the record
    // says so item by item rather than as one red light.
    assert_eq!(
        check(&outcome["gate"], "route_connected")["status"],
        "passed"
    );
    assert_eq!(
        check(&outcome["gate"], "background_assembles")["status"],
        "passed"
    );

    // Two robots on a one-node layout: assigned, but nowhere to stand.
    let roster = common::seed_roster(&fx.pool).await;
    let second: Uuid = sqlx::query_scalar(
        "INSERT INTO robot_instances (model_id, serial_number) VALUES ($1, $2) RETURNING id",
    )
    .bind(Uuid::parse_str(roster[0]["model_id"].as_str().unwrap()).unwrap())
    .bind(common::name("gate-amr-2"))
    .fetch_one(&fx.pool)
    .await
    .unwrap();
    let two = json!([{ "model_id": roster[0]["model_id"],
                        "instances": [roster[0]["instances"][0], second] }]);
    let (status, _) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{id}/robot-assignments"),
        Some(json!({ "robot_assignments": two })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    common::ensure_live_fleet(&fx.pool, &id).await;
    let (_, outcome) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/promote"),
        Some(json!({})),
    )
    .await;
    assert_eq!(outcome["promoted"], false, "{outcome}");
    assert_eq!(
        check(&outcome["gate"], "robots_assigned")["status"],
        "passed"
    );
    let fit = check(&outcome["gate"], "robots_fit_nodes");
    assert_eq!(fit["status"], "failed");
    assert_eq!(fit["detail_code"], "gate.too_few_nodes", "{fit}");
    assert_eq!(
        fit["detail_params"],
        json!({ "robots": 2, "nodes": 1 }),
        "{fit}"
    );

    // One robot, no charger: the ratio check fails but is advisory — the
    // solution goes live and the record keeps the warning.
    let (status, _) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{id}/robot-assignments"),
        Some(json!({ "robot_assignments": roster })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    common::ensure_live_fleet(&fx.pool, &id).await;
    let (_, outcome) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/promote"),
        Some(json!({})),
    )
    .await;
    assert_eq!(outcome["promoted"], true, "{outcome}");
    let chargers = check(&outcome["gate"], "chargers_enough");
    assert_eq!(chargers["status"], "failed", "{chargers}");
    assert_eq!(chargers["severity"], "advisory");
    assert_eq!(
        chargers["detail_code"], "gate.too_few_chargers",
        "{chargers}"
    );
    assert_eq!(chargers["detail_params"]["chargers"], 0, "{chargers}");
    assert_eq!(chargers["detail_params"]["need"], 1, "{chargers}");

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
    common::ensure_live_fleet(&fx.pool, id).await;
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
    // must name a real model, so seed one.
    let (status, model) = send(
        &fx.app,
        "POST",
        "/api/v1/robot-models",
        Some(json!({
            "name": common::name("lifecycle-model"),
            "capabilities": [],
            "capability_params": {},
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {model}");
    let model_id = model["id"].as_str().unwrap().to_owned();
    let (status, unit) = send(
        &fx.app,
        "POST",
        "/api/v1/robot-instances",
        Some(json!({ "model_id": model_id, "serial_number": common::name("lifecycle-unit") })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {unit}");
    let (status, row) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{id}/robot-assignments"),
        Some(json!({
            "robot_assignments": [{ "model_id": model_id, "instances": [unit["id"]] }]
        })),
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
    // The artifact is not copied (ADR-067): a clone starts without one.
    assert!(copy["world_pack_hash"].is_null(), "{copy}");
    assert_eq!(copy["map_version_id"], sol_row_version(&fx, id).await);
    assert_eq!(copy["name"], format!("{} (copy)", sol.name));
    let copy_id = copy["id"].as_str().unwrap().to_owned();

    // The clone carries the source's overlay, not an empty layout (ADR-020): a
    // blank one would fail the layout gate and the clone could never be promoted.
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

    common::retire_dead_live_addresses(&fx.pool).await;
    common::claim_solution_addresses(&fx.pool, id).await;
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
    common::ensure_live_fleet(&fx.pool, id).await;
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
        Some(json!({ "checks": [{ "key": "replay", "status": "passed" }] })),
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

    // force_approved without a reason -> 422.
    let (status, _) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/promotion-gates"),
        Some(json!({ "force_approved": true })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // With a reason it is accepted and the gate passes. The approver is the
    // caller: an `approved_by` in the body is not part of the schema and is ignored.
    let someone_else = Uuid::new_v4();
    let (status, gate) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/promotion-gates"),
        Some(
            json!({ "force_approved": true, "force_reason": "manual override for demo",
                     "approved_by": someone_else }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {gate}");
    assert_eq!(gate["force_approved"], true);
    assert!(gate["approved_at"].is_string());
    assert!(gate["approved_by"].is_string(), "body = {gate}");
    assert_ne!(gate["approved_by"], json!(someone_else));

    // Cleanup.
    let (status, body) = send(&fx.app, "DELETE", &format!("/api/v1/solutions/{id}"), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "body = {body}");
    teardown_seed(&fx.pool, &sol.hash).await;
}

/// The declared payloads must have a robot that carries them, the idle robots
/// need a wait spot, and a declared type cannot be deleted.
#[tokio::test]
#[expect(
    clippy::too_many_lines,
    reason = "one solution walked through declaration, roster and overlay — the verdicts only make sense together"
)]
async fn promote_judges_declared_payloads_against_the_roster_and_counts_wait_spots() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let hash = seed_world_pack(&fx.pool).await;
    let id = create_solution_on(&fx, &hash, "declares-payloads").await;
    let roster = common::seed_roster(&fx.pool).await;
    let model_id = Uuid::parse_str(roster[0]["model_id"].as_str().unwrap()).unwrap();
    let (status, _) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{id}/robot-assignments"),
        Some(json!({ "robot_assignments": roster })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // Nothing declared: the handling check is honest about having nothing to
    // judge, and one robot with no wait spot is an advisory failure.
    common::ensure_live_fleet(&fx.pool, &id).await;
    let (_, outcome) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/promote"),
        Some(json!({})),
    )
    .await;
    assert_eq!(outcome["promoted"], true, "{outcome}");
    assert_eq!(
        check(&outcome["gate"], "payload_handling_covered")["status"],
        "skipped"
    );
    let wait = check(&outcome["gate"], "wait_nodes_enough");
    assert_eq!(wait["status"], "failed", "{wait}");
    assert_eq!(wait["severity"], "advisory");
    // The seeded background has no readable source, so walls are unknown.
    assert_eq!(
        check(&outcome["gate"], "links_avoid_walls")["status"],
        "skipped"
    );

    // A second draft on the same map declares a pallet — the roster is an AMR
    // without slots, so nothing on it carries a pallet.
    let draft = create_solution_on(&fx, &hash, "declares-pallet").await;
    let pallet = common::seed_payload(&fx.pool, "fork_stacked").await;
    let (status, _) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{draft}"),
        Some(json!({
            "name": "declares-pallet",
            "robot_assignments": roster,
            "payload_ids": [pallet],
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    common::ensure_live_fleet(&fx.pool, &draft).await;
    let (_, outcome) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{draft}/promote"),
        Some(json!({})),
    )
    .await;
    assert_eq!(outcome["promoted"], false, "{outcome}");
    let covered = check(&outcome["gate"], "payload_handling_covered");
    assert_eq!(covered["status"], "failed", "{covered}");
    assert_eq!(
        covered["detail_params"]["payloads"][0]["code"], "gate.payload_no_forklift",
        "{covered}"
    );

    // A declared type cannot be deleted from under the solution.
    let (status, body) = send(
        &fx.app,
        "DELETE",
        &format!("/api/v1/payloads/{pallet}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");

    // Make the model a forklift and flag the node as a wait spot: the pallet is
    // covered, the loaded envelope widens (still fits a lone node), and the
    // solution goes live with the wait check green.
    sqlx::query("UPDATE robot_models SET robot_kind = 'forklift', drive = 'steering', turning_radius_mm = 1500, width_mm = 1000, depth_mm = 2000 WHERE id = $1")
        .bind(model_id)
        .execute(&fx.pool)
        .await
        .unwrap();
    let mut overlay = common::promotable_overlay();
    overlay["nodes"][0]["service_point"] = json!(true);
    let (status, _) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{draft}/overlay"),
        Some(json!({ "data": overlay })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    common::ensure_live_fleet(&fx.pool, &draft).await;
    let (_, outcome) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{draft}/promote"),
        Some(json!({})),
    )
    .await;
    assert_eq!(outcome["promoted"], true, "{outcome}");
    assert_eq!(
        check(&outcome["gate"], "payload_handling_covered")["status"],
        "passed"
    );
    assert_eq!(
        check(&outcome["gate"], "wait_nodes_enough")["status"],
        "passed"
    );

    // The overlay round-trips the flag — the editor reads what it saved.
    let (_, saved) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/solutions/{draft}/overlay"),
        None,
    )
    .await;
    assert_eq!(saved["data"]["nodes"][0]["service_point"], true, "{saved}");

    sql_cleanup(&fx.pool, &[&id, &draft]).await;
    sqlx::query("DELETE FROM payloads WHERE id = $1")
        .bind(pallet)
        .execute(&fx.pool)
        .await
        .unwrap();
    teardown_seed(&fx.pool, &hash).await;
}

/// A declared job template with no steps plans nothing at the fleet, so it
/// blocks promotion and says which template; given a step, it passes. The
/// verdict carries a message code and the names, not a sentence (ADR-076).
#[tokio::test]
async fn promote_refuses_a_declared_job_template_without_steps() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let hash = seed_world_pack(&fx.pool).await;
    let id = create_solution_on(&fx, &hash, "declares-empty-template").await;
    let template_name = format!("jt-empty-{}", Uuid::new_v4().simple());
    let (status, template) = send(
        &fx.app,
        "POST",
        "/api/v1/job-templates",
        Some(json!({ "name": template_name, "mission_skeleton": [] })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{template}");
    let template_id = template["id"].as_str().unwrap().to_owned();
    let (status, body) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{id}"),
        Some(json!({
            "name": "declares-empty-template",
            "robot_assignments": common::seed_roster(&fx.pool).await,
            "job_template_ids": [template_id],
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    common::ensure_live_fleet(&fx.pool, &id).await;
    let (_, outcome) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/promote"),
        Some(json!({})),
    )
    .await;
    assert_eq!(outcome["promoted"], false, "{outcome}");
    let blocking: Vec<&str> = outcome["gate"]["checks"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["status"] == "failed" && c["severity"] == "blocking")
        .filter_map(|c| c["key"].as_str())
        .collect();
    assert_eq!(blocking, ["job_templates_have_steps"], "{outcome}");
    let verdict = check(&outcome["gate"], "job_templates_have_steps");
    assert_eq!(verdict["status"], "failed", "{verdict}");
    assert_eq!(verdict["severity"], "blocking");
    assert_eq!(verdict["detail_code"], "gate.job_templates_without_steps");
    assert_eq!(verdict["detail_params"]["names"], json!([template_name]));

    let (status, body) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/job-templates/{template_id}"),
        Some(json!({
            "name": template_name,
            "mission_skeleton": [{ "kind": "Primitive", "action": "navigate", "target": "N1" }],
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    common::ensure_live_fleet(&fx.pool, &id).await;
    let (_, outcome) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/promote"),
        Some(json!({})),
    )
    .await;
    assert_eq!(
        check(&outcome["gate"], "job_templates_have_steps")["status"],
        "passed",
        "{outcome}"
    );
    assert_eq!(outcome["promoted"], true, "{outcome}");

    sql_cleanup(&fx.pool, &[&id]).await;
    sqlx::query("DELETE FROM job_templates WHERE id = $1")
        .bind(Uuid::parse_str(&template_id).unwrap())
        .execute(&fx.pool)
        .await
        .unwrap();
    teardown_seed(&fx.pool, &hash).await;
}

/// Creates a draft on `hash` with `roster` and `overlay`, promotes it, and
/// returns its id with the `battery_swap_enough` verdict.
async fn swap_verdict(
    fx: &Fixture,
    hash: &str,
    name: &str,
    roster: &serde_json::Value,
    overlay: &serde_json::Value,
) -> (String, serde_json::Value) {
    let id = create_solution_on(fx, hash, name).await;
    let (status, _) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{id}"),
        Some(json!({ "name": name, "robot_assignments": roster })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{id}/overlay"),
        Some(json!({ "data": overlay })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    common::ensure_live_fleet(&fx.pool, &id).await;
    let (_, outcome) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/promote"),
        Some(json!({})),
    )
    .await;
    assert_eq!(outcome["promoted"], true, "{outcome}");
    let verdict = check(&outcome["gate"], "battery_swap_enough").clone();
    (id, verdict)
}

/// The spare-battery estimate is honest about missing material and otherwise
/// the ceiling of Σ units × charge ÷ runtime.
///
/// A model without a battery cycle is `skipped`, naming what to enter; with the
/// cycle and a station, too few spares is an advisory failure, and a unit's own
/// spare count overrides its type's.
#[tokio::test]
async fn promote_estimates_spare_batteries_from_the_battery_cycle() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let hash = seed_world_pack(&fx.pool).await;
    let roster = common::seed_roster(&fx.pool).await;
    let model_id = Uuid::parse_str(roster[0]["model_id"].as_str().unwrap()).unwrap();

    // A generic swap-station placement and a model with no cycle: the reader is
    // told about the model first.
    let mut generic = common::promotable_overlay();
    generic["equipments"] = json!([
        { "id": "E1", "equipment_type": "SwapStation", "label": "temp swap station",
          "pose": { "x": 0.5, "y": 0.5, "theta": 0.0 } }
    ]);
    let (first, swap) = swap_verdict(&fx, &hash, "swap-generic", &roster, &generic).await;
    assert_eq!(swap["status"], "skipped", "{swap}");
    assert_eq!(swap["detail_code"], "gate.model_cycle_missing", "{swap}");

    // Give the model its cycle and register a station type with no spares:
    // one robot × 120 ÷ 480 = 0.25 → one spare needed, none there — advisory.
    sqlx::query("UPDATE robot_models SET runtime_min = 480, charge_time_min = 120 WHERE id = $1")
        .bind(model_id)
        .execute(&fx.pool)
        .await
        .unwrap();
    let type_id: Uuid = sqlx::query_scalar(
        "INSERT INTO equipment_types (name, kind, spec) VALUES ($1, 'SwapStation', $2) RETURNING id",
    )
    .bind(common::name("swap-type"))
    .bind(json!({ "spare_batteries": 0, "swap_time_min": 3 }))
    .fetch_one(&fx.pool)
    .await
    .unwrap();
    let station_id: Uuid =
        sqlx::query_scalar("INSERT INTO equipments (name, type_id) VALUES ($1, $2) RETURNING id")
            .bind(common::name("swap-unit"))
            .bind(type_id)
            .fetch_one(&fx.pool)
            .await
            .unwrap();
    let mut placed = common::promotable_overlay();
    placed["equipments"] = json!([
        { "id": "E1", "equipment_id": station_id, "pose": { "x": 0.5, "y": 0.5, "theta": 0.0 } }
    ]);
    let (short, swap) = swap_verdict(&fx, &hash, "swap-short", &roster, &placed).await;
    assert_eq!(swap["status"], "failed", "{swap}");
    assert_eq!(swap["severity"], "advisory");
    assert_eq!(
        swap["detail_params"],
        json!({ "spares": 0, "need": 1, "units": 1 }),
        "{swap}"
    );

    // The unit overrides its type's spares: one is enough.
    sqlx::query("UPDATE equipments SET properties = '{\"spare_batteries\": 1}' WHERE id = $1")
        .bind(station_id)
        .execute(&fx.pool)
        .await
        .unwrap();
    let (enough, swap) = swap_verdict(&fx, &hash, "swap-enough", &roster, &placed).await;
    assert_eq!(swap["status"], "passed", "{swap}");

    sql_cleanup(&fx.pool, &[&first, &short, &enough]).await;
    sqlx::query("DELETE FROM equipments WHERE id = $1")
        .bind(station_id)
        .execute(&fx.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM equipment_types WHERE id = $1")
        .bind(type_id)
        .execute(&fx.pool)
        .await
        .unwrap();
    teardown_seed(&fx.pool, &hash).await;
}

/// A driving model without deviation limits blocks the promotion and is named;
/// entering both limits on the model clears it. The gate reads the limits from
/// the model row, so the check runs against the database, not a fixture.
#[tokio::test]
async fn promote_refuses_a_driving_model_without_deviation_limits() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let hash = seed_world_pack(&fx.pool).await;
    let roster = common::seed_roster(&fx.pool).await;
    let model_id = Uuid::parse_str(roster[0]["model_id"].as_str().unwrap()).unwrap();
    let model_name: String = sqlx::query_scalar("SELECT name FROM robot_models WHERE id = $1")
        .bind(model_id)
        .fetch_one(&fx.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE robot_models SET heading_deviation_deg = NULL WHERE id = $1")
        .bind(model_id)
        .execute(&fx.pool)
        .await
        .unwrap();

    let id = create_solution_on(&fx, &hash, "deviation-limits").await;
    let (status, _) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{id}"),
        Some(json!({ "name": "deviation-limits", "robot_assignments": roster })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{id}/overlay"),
        Some(json!({ "data": common::promotable_overlay() })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    common::ensure_live_fleet(&fx.pool, &id).await;
    let promote_path = format!("/api/v1/solutions/{id}/promote");
    let promote = || send(&fx.app, "POST", &promote_path, Some(json!({})));

    let (_, refused) = promote().await;
    assert_eq!(refused["promoted"], false, "{refused}");
    let verdict = check(&refused["gate"], "deviation_limits_set");
    assert_eq!(verdict["status"], "failed", "{verdict}");
    assert_eq!(verdict["severity"], "blocking");
    assert_eq!(
        verdict["detail_params"]["names"],
        json!([model_name]),
        "{verdict}"
    );

    sqlx::query("UPDATE robot_models SET heading_deviation_deg = 30 WHERE id = $1")
        .bind(model_id)
        .execute(&fx.pool)
        .await
        .unwrap();
    let (_, promoted) = promote().await;
    assert_eq!(promoted["promoted"], true, "{promoted}");
    assert_eq!(
        check(&promoted["gate"], "deviation_limits_set")["status"],
        "passed"
    );

    sql_cleanup(&fx.pool, &[&id]).await;
    teardown_seed(&fx.pool, &hash).await;
}

/// A curved link tighter than the assigned model's curve radius floor blocks
/// the promotion and names the model; a model left at the 50 mm default passes
/// the same gentle curve. The floor is read from the model row.
#[tokio::test]
async fn promote_refuses_a_curve_tighter_than_the_models_floor() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let hash = seed_world_pack(&fx.pool).await;
    let roster = common::seed_roster(&fx.pool).await;
    let model_id = Uuid::parse_str(roster[0]["model_id"].as_str().unwrap()).unwrap();
    let (model_name, floor): (String, i32) =
        sqlx::query_as("SELECT name, curve_radius_floor_mm FROM robot_models WHERE id = $1")
            .bind(model_id)
            .fetch_one(&fx.pool)
            .await
            .unwrap();
    assert_eq!(
        floor, 50,
        "a model has the default floor unless one is entered"
    );

    // A shallow arc both ways between two nodes 10 m apart: its radius is tens
    // of metres.
    let arc = probe_world::nurbs::Nurbs::arc([0.0, 0.0], 0.1, [10.0, 0.0]).expect("an arc");
    let radius = arc.min_radius();
    assert!(radius > 20.0 && radius < 100.0, "{radius}");
    let mut overlay = common::promotable_overlay();
    overlay["nodes"] = json!([
        { "id": "N1", "position": { "x": 0.0, "y": 0.0, "theta": 0.0 } },
        { "id": "N2", "position": { "x": 10.0, "y": 0.0, "theta": 0.0 } },
    ]);
    overlay["links"] = json!([
        { "id": "L12", "from": "N1", "to": "N2", "trajectory": arc },
        { "id": "L21", "from": "N2", "to": "N1", "trajectory": arc.reversed() },
    ]);

    let id = create_solution_on(&fx, &hash, "curve-floor").await;
    let (status, _) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{id}"),
        Some(json!({ "name": "curve-floor", "robot_assignments": roster })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{id}/overlay"),
        Some(json!({ "data": overlay })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    common::ensure_live_fleet(&fx.pool, &id).await;
    let promote_path = format!("/api/v1/solutions/{id}/promote");
    let promote = || send(&fx.app, "POST", &promote_path, Some(json!({})));

    // A floor of 100 m is above the arc's radius.
    sqlx::query("UPDATE robot_models SET curve_radius_floor_mm = 100000 WHERE id = $1")
        .bind(model_id)
        .execute(&fx.pool)
        .await
        .unwrap();
    let (_, refused) = promote().await;
    assert_eq!(refused["promoted"], false, "{refused}");
    let verdict = check(&refused["gate"], "curves_above_radius_floor");
    assert_eq!(verdict["status"], "failed", "{verdict}");
    assert_eq!(verdict["severity"], "blocking");
    assert_eq!(verdict["detail_params"]["model"], model_name, "{verdict}");
    let curves: Vec<&serde_json::Value> = verdict["detail_params"]["curves"]
        .as_array()
        .unwrap()
        .iter()
        .map(|curve| &curve["params"]["link"])
        .collect();
    assert_eq!(curves, ["L12", "L21"], "{verdict}");

    sqlx::query("UPDATE robot_models SET curve_radius_floor_mm = 50 WHERE id = $1")
        .bind(model_id)
        .execute(&fx.pool)
        .await
        .unwrap();
    let (_, promoted) = promote().await;
    assert_eq!(promoted["promoted"], true, "{promoted}");
    assert_eq!(
        check(&promoted["gate"], "curves_above_radius_floor")["status"],
        "passed"
    );

    sql_cleanup(&fx.pool, &[&id]).await;
    teardown_seed(&fx.pool, &hash).await;
}

/// Waiving a route defect still yields a world pack: assembly does not wait on
/// the route check, so the live solution has something to run.
#[tokio::test]
async fn a_waived_route_defect_goes_live_with_a_world_pack() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let sol = create_solution(&fx, "SIMULATION").await;
    let id = &sol.id;
    let pose = |x: f64| json!({ "x": x, "y": 0.0, "theta": 0.0 });
    let one_way = json!({
        "zones": [
            { "id": "z1", "name": "work-area", "taxonomy": "work",
              "polygon": [[0.0, 0.0], [3.0, 0.0], [3.0, 1.0]] }
        ],
        "nodes": [
            { "id": "n1", "position": pose(0.0) },
            { "id": "n2", "position": pose(1.0) }
        ],
        "links": [ { "id": "l1", "from": "n1", "to": "n2" } ]
    });
    let (status, _) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{id}/overlay"),
        Some(json!({ "data": one_way })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{id}/gate-waivers/route_connected"),
        Some(json!({ "reason": "one-way test spur" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    common::ensure_live_fleet(&fx.pool, id).await;
    let (status, outcome) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/promote"),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {outcome}");
    assert_eq!(outcome["promoted"], true, "{outcome}");
    assert_eq!(
        check(&outcome["gate"], "route_connected")["status"],
        "waived"
    );
    assert!(
        outcome["solution"]["world_pack_hash"].is_string(),
        "the live solution has a pack: {outcome}"
    );

    sql_cleanup(&fx.pool, &[id]).await;
    teardown_seed(&fx.pool, &sol.hash).await;
}

/// A live solution with no world pack on record (written before every promotion
/// stored one) does not start: the fleet would keep whatever world it had.
#[tokio::test]
async fn a_live_solution_without_a_world_pack_does_not_start() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let sol = create_solution(&fx, "SIMULATION").await;
    let id = &sol.id;
    common::ensure_live_fleet(&fx.pool, id).await;
    let (status, outcome) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/promote"),
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {outcome}");
    sqlx::query("UPDATE solutions SET world_pack_hash = NULL WHERE id = $1")
        .bind(Uuid::parse_str(id).unwrap())
        .execute(&fx.pool)
        .await
        .unwrap();
    common::retire_dead_live_addresses(&fx.pool).await;
    common::claim_solution_addresses(&fx.pool, id).await;
    let (status, body) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/start"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");
    assert_eq!(body["reason_code"], "live_needs_world_pack", "{body}");

    sql_cleanup(&fx.pool, &[id]).await;
    teardown_seed(&fx.pool, &sol.hash).await;
}

/// `POST /solutions/{id}/promote` forced with a reason, as the server answers it.
async fn force_promote(fx: &Fixture, id: &str) -> (StatusCode, serde_json::Value) {
    common::ensure_live_fleet(&fx.pool, id).await;
    send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/promote"),
        Some(json!({ "force_approved": true, "force_reason": "rollback test" })),
    )
    .await
}

/// A rollback brings back the world pack the retired solution ran, not one
/// assembled from today's data; with no pack on record, or one that no longer
/// reproduces its hash, it is refused and says which.
#[tokio::test]
async fn a_rollback_restores_the_world_pack_it_ran_or_is_refused() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let sol_a = create_solution(&fx, "SIMULATION").await;
    let a = &sol_a.id;
    let b = create_solution_on(&fx, &sol_a.hash, "rollback-b").await;
    let promote = |id: String| {
        let fx = &fx;
        async move {
            common::ensure_live_fleet(&fx.pool, &id).await;
            send(
                &fx.app,
                "POST",
                &format!("/api/v1/solutions/{id}/promote"),
                Some(json!({})),
            )
            .await
        }
    };
    let (status, outcome) = promote(a.clone()).await;
    assert_eq!(status, StatusCode::OK, "body = {outcome}");
    let ran = outcome["solution"]["world_pack_hash"]
        .as_str()
        .expect("a pack")
        .to_owned();
    let (status, outcome) = promote(b.clone()).await;
    assert_eq!(status, StatusCode::OK, "body = {outcome}");
    let b_ran = outcome["solution"]["world_pack_hash"]
        .as_str()
        .expect("a pack")
        .to_owned();

    // Today's data would assemble a different pack for A.
    sqlx::query(
        "UPDATE overlays SET data = jsonb_set(data, '{nodes,0,position,x}', '0.25')
          WHERE solution_id = $1",
    )
    .bind(Uuid::parse_str(a).unwrap())
    .execute(&fx.pool)
    .await
    .unwrap();
    let (status, outcome) = promote(a.clone()).await;
    assert_eq!(status, StatusCode::OK, "body = {outcome}");
    assert_eq!(outcome["promoted"], true, "{outcome}");
    assert_eq!(
        outcome["solution"]["world_pack_hash"], ran,
        "the rollback runs the pack A ran"
    );

    // B is retired now. With no pack on record it cannot be rolled back to.
    let b_uuid = Uuid::parse_str(&b).unwrap();
    sqlx::query("UPDATE solutions SET world_pack_hash = NULL WHERE id = $1")
        .bind(b_uuid)
        .execute(&fx.pool)
        .await
        .unwrap();
    let (status, outcome) = promote(b.clone()).await;
    assert_eq!(status, StatusCode::OK, "body = {outcome}");
    assert_eq!(outcome["promoted"], false, "{outcome}");
    assert_eq!(
        check(&outcome["gate"], "background_assembles")["status"],
        "failed"
    );
    // Forcing past it does not help: there is nothing to bring back.
    let (status, body) = force_promote(&fx, &b).await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");
    assert_eq!(body["reason_code"], "rollback_pack_missing", "{body}");

    // Its pack on record, but the stored pack no longer reproduces the hash.
    sqlx::query("UPDATE solutions SET world_pack_hash = $2 WHERE id = $1")
        .bind(b_uuid)
        .bind(&b_ran)
        .execute(&fx.pool)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE world_packs SET world_ir = jsonb_set(world_ir, '{tampered}', 'true')
          WHERE world_pack_hash = $1",
    )
    .bind(&b_ran)
    .execute(&fx.pool)
    .await
    .unwrap();
    let (status, body) = force_promote(&fx, &b).await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");
    assert_eq!(body["reason_code"], "rollback_pack_mismatch", "{body}");
    let (_, row_a) = send(&fx.app, "GET", &format!("/api/v1/solutions/{a}"), None).await;
    assert_eq!(
        row_a["lifecycle"], "live",
        "a refused rollback switches nothing"
    );

    sql_cleanup(&fx.pool, &[a, &b]).await;
    for hash in [&ran, &b_ran] {
        sqlx::query("DELETE FROM world_packs WHERE world_pack_hash = $1")
            .bind(hash)
            .execute(&fx.pool)
            .await
            .unwrap();
    }
    teardown_seed(&fx.pool, &sol_a.hash).await;
}

/// The verdict and the switch are one decision: a draft that changed after the
/// gate judged it is not switched live on that verdict.
#[tokio::test]
async fn a_draft_changed_after_the_verdict_is_not_switched_live() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let sol = create_solution(&fx, "SIMULATION").await;
    let id = &sol.id;
    let suffix = Uuid::new_v4().simple().to_string();
    // An edit lands between the verdict and the switch: the gate row's insert is
    // the moment in between.
    sqlx::raw_sql(&format!(
        "CREATE FUNCTION t_edit_{suffix}() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN UPDATE solutions SET version = version + 1 WHERE id = NEW.solution_id;
         RETURN NEW; END $$;
         CREATE TRIGGER t_edit_{suffix} AFTER INSERT ON promotion_gates FOR EACH ROW
           WHEN (NEW.solution_id = '{id}') EXECUTE FUNCTION t_edit_{suffix}();"
    ))
    .execute(&fx.pool)
    .await
    .unwrap();
    common::ensure_live_fleet(&fx.pool, id).await;
    let (status, body) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/promote"),
        Some(json!({})),
    )
    .await;
    sqlx::raw_sql(&format!(
        "DROP TRIGGER t_edit_{suffix} ON promotion_gates; DROP FUNCTION t_edit_{suffix}();"
    ))
    .execute(&fx.pool)
    .await
    .unwrap();
    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");
    assert_eq!(body["reason_code"], "changed_while_promoting", "{body}");
    let (_, row) = send(&fx.app, "GET", &format!("/api/v1/solutions/{id}"), None).await;
    assert_eq!(row["lifecycle"], "draft");

    sql_cleanup(&fx.pool, &[id]).await;
    teardown_seed(&fx.pool, &sol.hash).await;
}

/// Promotion is refused while an assigned model has no charger whose type lists
/// it, and the list the solution goes live with travels in its world pack.
#[tokio::test]
#[allow(
    clippy::too_many_lines,
    reason = "one site built, refused, then let go live"
)]
async fn promote_refuses_a_model_no_charger_takes_and_packs_the_list() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let hash = seed_world_pack(&fx.pool).await;
    let roster = common::seed_roster(&fx.pool).await;
    let model_id = roster[0]["model_id"].clone();
    let (status, kind) = send(
        &fx.app,
        "POST",
        "/api/v1/equipment-types",
        Some(
            json!({ "name": common::name("charger-type"), "kind": "Charger",
                     "spec": { "charge_models": [] } }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{kind}");
    let (status, unit) = send(
        &fx.app,
        "POST",
        "/api/v1/equipments",
        Some(json!({ "name": common::name("charger-unit"), "type_id": kind["id"] })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{unit}");
    let mut overlay = common::promotable_overlay();
    // The list on the placement is not the type's: it is not kept.
    overlay["equipments"] = json!([
        { "id": "E1", "equipment_id": unit["id"], "charge_models": [model_id],
          "pose": { "x": 0.5, "y": 0.5, "theta": 0.0 } }
    ]);
    let id = create_solution_on(&fx, &hash, &common::name("charge-gate")).await;
    let (status, sol) = send(&fx.app, "GET", &format!("/api/v1/solutions/{id}"), None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{id}"),
        Some(json!({ "name": sol["name"], "robot_assignments": roster })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{id}/overlay"),
        Some(json!({ "data": overlay })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, read) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/solutions/{id}/overlay"),
        None,
    )
    .await;
    assert_eq!(
        read["data"]["equipments"][0]["charge_models"],
        json!([]),
        "{read}"
    );

    common::ensure_live_fleet(&fx.pool, &id).await;
    let promote = format!("/api/v1/solutions/{id}/promote");
    let (_, outcome) = send(&fx.app, "POST", &promote, Some(json!({}))).await;
    assert_eq!(outcome["promoted"], false, "{outcome}");
    let verdict = check(&outcome["gate"], "chargers_take_models");
    assert_eq!(verdict["status"], "failed", "{verdict}");
    assert_eq!(verdict["severity"], "blocking", "{verdict}");
    assert_eq!(
        verdict["detail_code"], "gate.models_without_charger",
        "{verdict}"
    );

    let (status, body) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/equipment-types/{}", kind["id"].as_str().unwrap()),
        Some(json!({ "name": kind["name"], "kind": "Charger",
                     "spec": { "charge_models": [model_id] } })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, outcome) = send(&fx.app, "POST", &promote, Some(json!({}))).await;
    assert_eq!(outcome["promoted"], true, "{outcome}");
    assert_eq!(
        check(&outcome["gate"], "chargers_take_models")["status"],
        "passed"
    );
    let packed: serde_json::Value = sqlx::query_scalar(
        "SELECT p.world_ir -> 'semantic' -> 'equipments' -> 0 -> 'charge_models'
           FROM solutions s JOIN world_packs p ON p.world_pack_hash = s.world_pack_hash
          WHERE s.id = $1",
    )
    .bind(Uuid::parse_str(&id).unwrap())
    .fetch_one(&fx.pool)
    .await
    .unwrap();
    assert_eq!(packed, json!([model_id]));

    sql_cleanup(&fx.pool, &[&id]).await;
    teardown_seed(&fx.pool, &hash).await;
}
