//! One version model across the head + snapshot domains (ADR-065): a head
//! pinned by a non-draft solution moves to a new version on save, a restore
//! re-publishes an old snapshot with `restored_from`, and every version row says
//! who published it and how many solutions pin it.
//!
//! Gated on `TEST_DATABASE_URL` like the other suites: unset ⇒ skip.
#![allow(clippy::expect_used, clippy::unwrap_used, clippy::too_many_lines)]

use axum::Router;
use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

mod common;

/// `DELETE /sw-releases/{id}` as the given token; the status is the verdict.
async fn withdraw(app: &Router, token: &str, id: Uuid) -> StatusCode {
    common::request(
        app,
        "DELETE",
        &format!("/api/v1/sw-releases/{id}"),
        None,
        common::Opts {
            token: Some(token),
            ..Default::default()
        },
    )
    .await
    .status
}

/// One recorded check of a gate (ADR-075 list shape), by catalogue key.
fn gate_check<'a>(gate: &'a serde_json::Value, key: &str) -> &'a serde_json::Value {
    gate["checks"]
        .as_array()
        .and_then(|items| items.iter().find(|c| c["key"] == key))
        .unwrap_or(&serde_json::Value::Null)
}
use common::{Fixture, fixture};

async fn send(
    app: &Router,
    method: &str,
    uri: &str,
    body: Option<Value>,
    if_match: Option<&str>,
) -> (StatusCode, Value) {
    let reply = common::admin_request(app, method, uri, body, if_match).await;
    (reply.status, reply.body)
}

fn name(stem: &str) -> String {
    format!(
        "{}-{}",
        common::stable_name(stem),
        &Uuid::new_v4().to_string()[..8]
    )
}

/// A draft solution on a throwaway map — the pin holder.
async fn seed_solution(fx: &Fixture) -> (Uuid, String, Uuid) {
    let map_id: Uuid = sqlx::query_scalar("INSERT INTO maps (name) VALUES ($1) RETURNING id")
        .bind(name("ver-map"))
        .fetch_one(&fx.pool)
        .await
        .unwrap();
    let hash = format!("test-{}", Uuid::new_v4().simple());
    sqlx::query(
        "INSERT INTO world_packs (map_id, world_pack_hash, manifest, world_ir)
         VALUES ($1, $2, '{}', '{}')",
    )
    .bind(map_id)
    .bind(&hash)
    .execute(&fx.pool)
    .await
    .unwrap();
    let (status, sol) = send(
        &fx.app,
        "POST",
        "/api/v1/solutions",
        Some(json!({
            "name": name("ver-sol"),
            "map_id": map_id,
            "environment_profile": "SIMULATION",
        })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {sol}");
    (
        Uuid::parse_str(sol["id"].as_str().unwrap()).unwrap(),
        hash,
        map_id,
    )
}

async fn pin(pool: &PgPool, solution_id: Uuid, column: &str, pins: Value, lifecycle: &str) {
    sqlx::query(&format!(
        "UPDATE solutions SET {column} = $2, lifecycle = $3 WHERE id = $1"
    ))
    .bind(solution_id)
    .bind(pins)
    .bind(lifecycle)
    .execute(pool)
    .await
    .unwrap();
}

async fn teardown_solution(pool: &PgPool, solution_id: Uuid, hash: &str, map_id: Uuid) {
    // A promoted solution is referenced by its gate row (RESTRICT) — no-op for
    // the tests that never promote.
    sqlx::query("DELETE FROM promotion_gates WHERE solution_id = $1")
        .bind(solution_id)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM solutions WHERE id = $1")
        .bind(solution_id)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM world_packs WHERE world_pack_hash = $1")
        .bind(hash)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM maps WHERE id = $1")
        .bind(map_id)
        .execute(pool)
        .await
        .unwrap();
}

/// Work instruction: a draft pin edits in place, a live pin makes the save v2,
/// a restore re-publishes the old content (in place while the head is
/// unpinned) and says `restored_from`, the pinned version is reported on its
/// row, and the pack cannot be deleted while pinned.
#[tokio::test]
async fn work_instruction_pinned_head_bumps_and_restore_republishes() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let app = &fx.app;
    let first = name("wi-v1");
    let (status, created) = send(
        app,
        "POST",
        "/api/v1/work-instructions",
        Some(json!({
            "name": first,
            "steps": [ { "step_type": "move", "parameters": { "body": "one" } } ]
        })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {created}");
    let id = created["pack"]["id"].as_str().unwrap().to_owned();
    let path = format!("/api/v1/work-instructions/{id}");
    let hash1 = created["pack"]["pack_hash"].as_str().unwrap().to_owned();

    let (solution_id, hash, map_id) = seed_solution(&fx).await;
    let pins = json!([{ "pack_id": id, "version": 1 }]);
    // A draft pin does not freeze the head …
    pin(
        &fx.pool,
        solution_id,
        "work_instruction_pins",
        pins.clone(),
        "draft",
    )
    .await;
    let (status, row) = send(app, "GET", &path, None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(row["pack"]["referenced_by_count"], 1);
    assert_eq!(row["pack"]["referenced_by"]["draft"], 1);
    let (status, edited) = send(
        app,
        "PUT",
        &path,
        Some(json!({
            "name": first,
            "steps": [ { "step_type": "move", "parameters": { "body": "one-b" } } ]
        })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {edited}");
    assert_eq!(edited["pack"]["version"], 1, "a draft pin edits in place");

    // … a live pin does: the edit becomes v2 and v1 keeps what was pinned.
    pin(&fx.pool, solution_id, "work_instruction_pins", pins, "live").await;
    let second = name("wi-v2");
    let (status, bumped) = send(
        app,
        "PUT",
        &path,
        Some(json!({
            "name": second,
            "steps": [
                { "step_type": "move", "parameters": { "body": "two" } },
                { "step_type": "verify", "parameters": { "body": "check" } }
            ]
        })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {bumped}");
    assert_eq!(bumped["pack"]["version"], 2);
    assert_eq!(bumped["steps"].as_array().unwrap().len(), 2);

    let (status, v1) = send(app, "GET", &format!("{path}/versions/1"), None, None).await;
    assert_eq!(status, StatusCode::OK, "body = {v1}");
    assert_eq!(v1["name"], first);
    assert_eq!(v1["steps"][0]["parameters"]["body"], "one-b");
    assert_ne!(
        v1["pack_hash"], hash1,
        "v1 was refreshed by the in-place save"
    );
    assert_eq!(v1["referenced_by"], 1, "the live solution pins v1");
    assert_eq!(v1["created_by_name"], common::admin_username());
    let (status, v2) = send(app, "GET", &format!("{path}/versions/2"), None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(v2["referenced_by"], 0);

    // Restore v1: the rule looks at the head's pin — v2 is pinned by nobody, so
    // the restore lands in place (still v2) with v1's content and says so.
    let (status, restored) = send(
        app,
        "POST",
        &format!("{path}/versions/1/restore"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {restored}");
    assert_eq!(
        restored["pack"]["version"], 2,
        "unpinned head ⇒ restore in place"
    );
    assert_eq!(restored["pack"]["name"], first);
    assert_eq!(restored["steps"].as_array().unwrap().len(), 1);
    let (_, v2_now) = send(app, "GET", &format!("{path}/versions/2"), None, None).await;
    assert_eq!(v2_now["restored_from"], 1, "origin says where it came from");
    assert_eq!(v2_now["name"], first);

    // Pin v2 live as well ⇒ the next restore must become v3.
    pin(
        &fx.pool,
        solution_id,
        "work_instruction_pins",
        json!([{ "pack_id": id, "version": 2 }]),
        "live",
    )
    .await;
    let (status, again) = send(
        app,
        "PUT",
        &path,
        Some(json!({ "name": second, "steps": [] })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {again}");
    assert_eq!(again["pack"]["version"], 3);
    let (status, restored) = send(
        app,
        "POST",
        &format!("{path}/versions/2/restore"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {restored}");
    assert_eq!(
        restored["pack"]["version"], 3,
        "v3 is unpinned ⇒ in place again"
    );
    assert_eq!(restored["pack"]["name"], first);
    let (status, _) = send(
        app,
        "POST",
        &format!("{path}/versions/3/restore"),
        None,
        None,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "the head cannot restore itself"
    );
    let (status, _) = send(
        app,
        "POST",
        &format!("{path}/versions/9/restore"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (_, versions) = send(app, "GET", &format!("{path}/versions"), None, None).await;
    assert_eq!(versions.as_array().unwrap().len(), 3);

    let (status, pins_out) = send(app, "GET", &format!("{path}/pins"), None, None).await;
    assert_eq!(status, StatusCode::OK, "body = {pins_out}");
    assert_eq!(pins_out[0]["solution_id"], solution_id.to_string());
    assert_eq!(pins_out[0]["version"], 2);

    // Pinned (at any version) ⇒ no delete.
    let (status, body) = send(app, "DELETE", &path, None, None).await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");

    teardown_solution(&fx.pool, solution_id, &hash, map_id).await;
    let (status, _) = send(app, "DELETE", &path, None, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

/// Job template: every save is a version (the `If-Match` value is the head
/// version, ADR-065), a restore re-publishes the old skeleton as the next version,
/// and a pinned template cannot be deleted.
#[tokio::test]
async fn job_template_every_save_is_a_version_and_restore_republishes() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let app = &fx.app;
    let first = json!([{ "kind": "Primitive", "action": "navigate", "target": "{station}" }]);
    let (status, created) = send(
        app,
        "POST",
        "/api/v1/job-templates",
        Some(json!({ "name": name("jt"), "mission_skeleton": first })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {created}");
    assert_eq!(created["version"], 1);
    assert_eq!(created["referenced_by_count"], 0);
    let id = created["id"].as_str().unwrap().to_owned();
    let path = format!("/api/v1/job-templates/{id}");

    let second = json!([
        { "kind": "Primitive", "action": "navigate", "target": "{from}" },
        { "kind": "Primitive", "action": "drop", "target": "{to}" }
    ]);
    let (status, saved) = send(
        app,
        "PUT",
        &path,
        Some(json!({ "name": created["name"], "mission_skeleton": second })),
        Some("1"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {saved}");
    assert_eq!(saved["version"], 2);

    let (status, versions) = send(app, "GET", &format!("{path}/versions"), None, None).await;
    assert_eq!(status, StatusCode::OK, "body = {versions}");
    let rows = versions.as_array().unwrap();
    assert_eq!(rows.len(), 2, "every save keeps its snapshot");
    assert_eq!(rows[0]["mission_skeleton"], first);
    assert_eq!(rows[1]["mission_skeleton"], second);
    assert_eq!(rows[1]["created_by_name"], common::admin_username());

    let (status, restored) = send(
        app,
        "POST",
        &format!("{path}/versions/1/restore"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {restored}");
    assert_eq!(restored["version"], 3);
    assert_eq!(restored["mission_skeleton"], first);
    assert_eq!(restored["placeholders"], json!(["station"]));
    let (_, v3) = send(app, "GET", &format!("{path}/versions/3"), None, None).await;
    assert_eq!(v3["restored_from"], 1);
    let (status, _) = send(
        app,
        "POST",
        &format!("{path}/versions/3/restore"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // A pinned template cannot be deleted; unpinned it can.
    let (solution_id, hash, map_id) = seed_solution(&fx).await;
    pin(
        &fx.pool,
        solution_id,
        "job_template_pins",
        json!([{ "template_id": id, "version": 3 }]),
        "live",
    )
    .await;
    let (_, row) = send(app, "GET", &path, None, None).await;
    assert_eq!(row["referenced_by"]["live"], 1);
    let (status, _) = send(app, "DELETE", &path, None, None).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (_, v3) = send(app, "GET", &format!("{path}/versions/3"), None, None).await;
    assert_eq!(v3["referenced_by"], 1);
    teardown_solution(&fx.pool, solution_id, &hash, map_id).await;
    let (status, _) = send(app, "DELETE", &path, None, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

/// Protocol: version rows say who saved them, a save over a live-pinned head
/// becomes the next version, and restoring an old version while the head is
/// unpinned rewrites the head in place with the old body.
#[tokio::test]
async fn protocol_restore_republishes_old_body() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let app = &fx.app;
    let (status, org) = send(
        app,
        "POST",
        "/api/v1/organizations",
        Some(json!({ "name": name("ver-org") })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {org}");
    let org_id = org["id"].as_str().unwrap().to_owned();
    let body_v1 = json!({
        "signals": {
            "robot_to_equipment": [ { "bit": 0, "name": "VALID", "behavior": "LEVEL_HOLD" } ],
            "equipment_to_robot": [ { "bit": 0, "name": "READY", "behavior": "LEVEL_HOLD" } ]
        },
        "stages": [ { "name": "go", "expect": ["READY"], "output": ["VALID"], "timeout_s": 30 } ]
    });
    let upsert = |name: &str, body: &Value| {
        json!({ "name": name, "organization_id": org_id, "medium": "RF",
                "template": "custom", "active_low": true, "body": body })
    };
    let proto_name = name("ver-proto");
    let (status, created) = send(
        app,
        "POST",
        "/api/v1/protocols",
        Some(upsert(&proto_name, &body_v1)),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {created}");
    let id = created["id"].as_str().unwrap().to_owned();
    let path = format!("/api/v1/protocols/{id}");

    let (solution_id, hash, map_id) = seed_solution(&fx).await;
    pin(
        &fx.pool,
        solution_id,
        "protocol_pins",
        json!([{ "protocol_id": id, "version": 1 }]),
        "live",
    )
    .await;
    let mut body_v2 = body_v1.clone();
    body_v2["stages"][0]["timeout_s"] = json!(90);
    let (status, bumped) = send(app, "PUT", &path, Some(upsert(&proto_name, &body_v2)), None).await;
    assert_eq!(status, StatusCode::OK, "body = {bumped}");
    assert_eq!(bumped["version"], 2);

    let (_, rows) = send(app, "GET", &format!("{path}/versions"), None, None).await;
    let rows = rows.as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["created_by_name"], common::admin_username());
    assert_eq!(rows[0]["referenced_by"], 1, "the live pin sits on v1");
    assert!(rows[1]["restored_from"].is_null());

    // v2 is pinned by nobody ⇒ restoring v1 rewrites v2 in place with v1's body.
    let (status, restored) = send(
        app,
        "POST",
        &format!("{path}/versions/1/restore"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {restored}");
    assert_eq!(restored["version"], 2);
    assert_eq!(restored["body"]["stages"][0]["timeout_s"], 30);
    let (_, v2) = send(app, "GET", &format!("{path}/versions/2"), None, None).await;
    assert_eq!(v2["restored_from"], 1);
    let (status, _) = send(
        app,
        "POST",
        &format!("{path}/versions/2/restore"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    teardown_solution(&fx.pool, solution_id, &hash, map_id).await;
    let (status, _) = send(app, "DELETE", &path, None, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = send(
        app,
        "DELETE",
        &format!("/api/v1/organizations/{org_id}"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

/// The declaration is what promotion turns into a pin.
///
/// The other tests in this file write the pin columns by hand with `pin()`. This
/// one takes the product path end to end: a draft declares, promotion freezes the
/// declaration at each head's version, and the head then moves to v2 on the next
/// save while the live solution keeps pointing at v1.
#[tokio::test]
async fn promotion_freezes_the_declaration_at_each_head_version() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let app = &fx.app;

    let (status, pack) = send(
        app,
        "POST",
        "/api/v1/work-instructions",
        Some(json!({
            "name": name("decl-wi"),
            "steps": [ { "step_type": "move", "parameters": { "body": "one" } } ]
        })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {pack}");
    let pack_id = pack["pack"]["id"].as_str().unwrap().to_owned();
    let pack_path = format!("/api/v1/work-instructions/{pack_id}");

    let (status, template) = send(
        app,
        "POST",
        "/api/v1/job-templates",
        Some(json!({
            "name": name("decl-jt"),
            "mission_skeleton": [{ "kind": "Primitive", "action": "navigate", "target": "{to}" }]
        })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {template}");
    let template_id = template["id"].as_str().unwrap().to_owned();
    let template_path = format!("/api/v1/job-templates/{template_id}");

    // ── The draft declares both ───────────────────────────────────────────
    let (solution_id, hash, map_id) = seed_solution(&fx).await;
    let (status, declared) = send(
        app,
        "PUT",
        &format!("/api/v1/solutions/{solution_id}"),
        Some(json!({
            "name": name("decl-sol"),
            "work_instruction_ids": [pack_id],
            "job_template_ids": [template_id],
        })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {declared}");
    assert_eq!(declared["work_instruction_ids"], json!([pack_id]));
    assert_eq!(
        declared["work_instruction_pins"],
        json!([]),
        "a draft declares; promotion is what pins"
    );

    // The reference sheet counts a draft's declaration.
    let (status, row) = send(app, "GET", &pack_path, None, None).await;
    assert_eq!(status, StatusCode::OK, "body = {row}");
    assert_eq!(
        row["pack"]["referenced_by"],
        json!({ "live": 0, "draft": 1 })
    );
    let (status, row) = send(app, "GET", &template_path, None, None).await;
    assert_eq!(status, StatusCode::OK, "body = {row}");
    assert_eq!(row["referenced_by"], json!({ "live": 0, "draft": 1 }));

    // ── Promotion freezes it ──────────────────────────────────────────────
    // Forced: this fixture's solution has no overlay or robots, so the layout
    // checks fail on their own terms. What is under test is the pin, and a forced
    // promotion writes the same pins a clean one does.
    common::make_assemblable(&fx.pool, &solution_id.to_string()).await;
    common::ensure_live_fleet(&fx.pool, &solution_id.to_string()).await;
    let (status, outcome) = send(
        app,
        "POST",
        &format!("/api/v1/solutions/{solution_id}/promote"),
        Some(json!({ "force_approved": true, "force_reason": "pin test" })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {outcome}");
    assert_eq!(outcome["promoted"], true, "gate = {}", outcome["gate"]);
    assert_eq!(
        gate_check(&outcome["gate"], "pins_resolve")["status"],
        "passed",
        "both declarations resolve"
    );
    assert_eq!(
        outcome["solution"]["work_instruction_pins"],
        json!([{ "pack_id": pack_id, "version": 1 }])
    );
    assert_eq!(
        outcome["solution"]["job_template_pins"],
        json!([{ "template_id": template_id, "version": 1 }])
    );

    // ── The pin now has teeth ─────────────────────────────────────────────
    // A live pin means the edit becomes v2 instead of overwriting v1 in place.
    let (status, row) = send(app, "GET", &pack_path, None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        row["pack"]["referenced_by"],
        json!({ "live": 1, "draft": 0 })
    );
    let (status, saved) = send(
        app,
        "PUT",
        &pack_path,
        Some(json!({
            "name": row["pack"]["name"],
            "steps": [ { "step_type": "move", "parameters": { "body": "two" } } ]
        })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {saved}");
    assert_eq!(saved["pack"]["version"], 2, "a live pin makes the save v2");

    let (status, live) = send(
        app,
        "GET",
        &format!("/api/v1/solutions/{solution_id}"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        live["work_instruction_pins"][0]["version"], 1,
        "the live solution keeps the version it froze"
    );

    // And a pinned pack cannot be deleted out from under it.
    let (status, _) = send(app, "DELETE", &pack_path, None, None).await;
    assert_eq!(status, StatusCode::CONFLICT);

    teardown_solution(&fx.pool, solution_id, &hash, map_id).await;
    let (status, _) = send(app, "DELETE", &pack_path, None, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = send(app, "DELETE", &template_path, None, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

/// A software pin freezes a release, not just a package.
///
/// The solution declares the package (`sw_package_ids`) and promotion freezes that
/// package's newest release, the same declare/pin split the other pinned domains
/// use. Replay rests on knowing which release ran (ADR-020).
#[tokio::test]
async fn promotion_freezes_the_declared_family_at_its_newest_release() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let app = &fx.app;

    let package_id: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_packages (name, target_device_type) VALUES ($1, 'Server') RETURNING id",
    )
    .bind(name("pin-pkg"))
    .fetch_one(&fx.pool)
    .await
    .unwrap();
    // Two releases apart in time: "newest" means registration time, since sorting
    // version strings would put `1.10.0` before `1.9.0`.
    let old_release: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_releases (package_id, version, created_at)
         VALUES ($1, '1.9.0', now() - interval '1 day') RETURNING id",
    )
    .bind(package_id)
    .fetch_one(&fx.pool)
    .await
    .unwrap();
    let newest: Uuid = sqlx::query_scalar(
        "INSERT INTO sw_releases (package_id, version) VALUES ($1, '1.10.0') RETURNING id",
    )
    .bind(package_id)
    .fetch_one(&fx.pool)
    .await
    .unwrap();

    let (solution_id, hash, map_id) = seed_solution(&fx).await;
    let (status, declared) = send(
        app,
        "PUT",
        &format!("/api/v1/solutions/{solution_id}"),
        Some(json!({ "name": name("pin-sol"), "sw_package_ids": [package_id] })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {declared}");
    assert_eq!(
        declared["sw_release_pins"],
        json!([]),
        "a draft declares a family; promotion is what picks the release"
    );

    common::make_assemblable(&fx.pool, &solution_id.to_string()).await;
    common::ensure_live_fleet(&fx.pool, &solution_id.to_string()).await;
    let (status, outcome) = send(
        app,
        "POST",
        &format!("/api/v1/solutions/{solution_id}/promote"),
        Some(json!({ "force_approved": true, "force_reason": "sw pin test" })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {outcome}");
    assert_eq!(outcome["promoted"], true, "gate = {}", outcome["gate"]);
    assert_eq!(
        outcome["solution"]["sw_release_pins"],
        json!([{ "package_id": package_id, "release_id": newest, "version": "1.10.0" }]),
        "the newest release by registration time, not the older row"
    );

    // A newer release does not move the live pin; replay rests on the frozen one.
    sqlx::query("INSERT INTO sw_releases (package_id, version) VALUES ($1, '1.2.0')")
        .bind(package_id)
        .execute(&fx.pool)
        .await
        .unwrap();
    let (status, live) = send(
        app,
        "GET",
        &format!("/api/v1/solutions/{solution_id}"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(live["sw_release_pins"][0]["version"], "1.10.0");

    // A pinned release cannot be withdrawn: removing it would lose what the
    // solution ran with. Withdrawal is a Developer action (ADR-046).
    let dev = common::developer_token().await;
    assert_eq!(withdraw(app, &dev, newest).await, StatusCode::CONFLICT);
    // An unpinned release is withdrawn as usual.
    assert_eq!(
        withdraw(app, &dev, old_release).await,
        StatusCode::NO_CONTENT
    );

    teardown_solution(&fx.pool, solution_id, &hash, map_id).await;
    sqlx::query("DELETE FROM sw_releases WHERE package_id = $1")
        .bind(package_id)
        .execute(&fx.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM sw_packages WHERE id = $1")
        .bind(package_id)
        .execute(&fx.pool)
        .await
        .unwrap();
}

/// A declaration names each head once: a write that repeats an id is refused,
/// and a repeat that is already stored freezes into one pin without failing
/// `pins_resolve`.
#[tokio::test]
async fn a_repeated_declaration_is_refused_and_does_not_fail_the_gate() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let app = &fx.app;

    let (status, pack) = send(
        app,
        "POST",
        "/api/v1/work-instructions",
        Some(json!({
            "name": name("dup-wi"),
            "steps": [ { "step_type": "move", "parameters": { "body": "one" } } ]
        })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {pack}");
    let pack_id = pack["pack"]["id"].as_str().unwrap().to_owned();

    let (solution_id, hash, map_id) = seed_solution(&fx).await;
    let (status, body) = send(
        app,
        "PUT",
        &format!("/api/v1/solutions/{solution_id}"),
        Some(json!({
            "name": name("dup-sol"),
            "work_instruction_ids": [pack_id, pack_id],
        })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");

    // A repeat stored before the write check existed.
    sqlx::query("UPDATE solutions SET work_instruction_ids = $2 WHERE id = $1")
        .bind(solution_id)
        .bind(json!([pack_id, pack_id]))
        .execute(&fx.pool)
        .await
        .unwrap();
    common::make_assemblable(&fx.pool, &solution_id.to_string()).await;
    common::ensure_live_fleet(&fx.pool, &solution_id.to_string()).await;
    let (status, outcome) = send(
        app,
        "POST",
        &format!("/api/v1/solutions/{solution_id}/promote"),
        Some(json!({ "force_approved": true, "force_reason": "pin test" })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {outcome}");
    assert_eq!(
        gate_check(&outcome["gate"], "pins_resolve")["status"],
        "passed",
        "gate = {}",
        outcome["gate"]
    );
    assert_eq!(
        outcome["solution"]["work_instruction_pins"],
        json!([{ "pack_id": pack_id, "version": 1 }])
    );

    teardown_solution(&fx.pool, solution_id, &hash, map_id).await;
    let (status, _) = send(
        app,
        "DELETE",
        &format!("/api/v1/work-instructions/{pack_id}"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

/// A work instruction save racing a promotion decides whether the head is pinned
/// under the pack's row lock: a pin published while the save waits makes the save
/// the next version, and the pinned version keeps its steps (ADR-065).
#[tokio::test]
async fn a_work_instruction_save_that_waits_on_a_pin_becomes_the_next_version() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let app = &fx.app;
    let pack_name = name("wi-raced");
    let (status, created) = send(
        app,
        "POST",
        "/api/v1/work-instructions",
        Some(json!({
            "name": pack_name,
            "steps": [ { "step_type": "move", "parameters": { "body": "one" } } ]
        })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {created}");
    let id = created["pack"]["id"].as_str().unwrap().to_owned();
    let path = format!("/api/v1/work-instructions/{id}");
    let (solution_id, hash, map_id) = seed_solution(&fx).await;

    // The promotion's commit, holding the head for share while it publishes.
    let mut promotion = fx.pool.begin().await.unwrap();
    let holder = common::backend_pid(&mut promotion).await;
    sqlx::query("SELECT 1 FROM work_instruction_packs WHERE id = $1::uuid FOR SHARE")
        .bind(&id)
        .execute(&mut *promotion)
        .await
        .unwrap();
    let save = send(
        app,
        "PUT",
        &path,
        Some(json!({
            "name": pack_name,
            "steps": [ { "step_type": "move", "parameters": { "body": "two" } } ]
        })),
        None,
    );
    let publish = async {
        common::wait_until_blocked_by(&fx.pool, holder).await;
        sqlx::query(
            "UPDATE solutions SET lifecycle = 'live', work_instruction_pins = $2 WHERE id = $1",
        )
        .bind(solution_id)
        .bind(json!([{ "pack_id": id, "version": 1 }]))
        .execute(&mut *promotion)
        .await
        .unwrap();
        promotion.commit().await.unwrap();
    };
    let ((status, saved), ()) = tokio::join!(save, publish);
    assert_eq!(status, StatusCode::OK, "body = {saved}");
    assert_eq!(
        saved["pack"]["version"], 2,
        "the pin landed before the save decided"
    );

    let (status, v1) = send(app, "GET", &format!("{path}/versions/1"), None, None).await;
    assert_eq!(status, StatusCode::OK, "body = {v1}");
    assert_eq!(v1["steps"][0]["parameters"]["body"], "one");

    teardown_solution(&fx.pool, solution_id, &hash, map_id).await;
    let (status, _) = send(app, "DELETE", &path, None, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}
