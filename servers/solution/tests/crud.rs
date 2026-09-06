//! Baseline-data CRUD integration test (TASK-015).
//!
//! Exercises the router end-to-end against a live `PostgreSQL` database via
//! tower's `oneshot`. Gated on `TEST_DATABASE_URL`: if unset, the test skips
//! (so `cargo test --workspace` stays green in environments without a database).
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution_test
//! cargo test -p probe-solution-server --test crud
//! ```

use axum::http::StatusCode;
use serde_json::{Value, json};

mod common;
use common::{router, send};

#[tokio::test]
async fn health_ok() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let (status, body) = send(&app, "GET", "/health", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ok");
}

#[tokio::test]
async fn robot_models_full_lifecycle() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    // Create.
    let (status, created) = send(
        &app,
        "POST",
        "/api/v1/robot-models",
        Some(json!({
            "name": "test-amr",
            "robot_type": "AMR",
            "capabilities": ["navigation", "docking"],
            "kinematics_model": "Differential"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {created}");
    let id = created["id"].as_str().expect("id").to_owned();
    assert_eq!(created["name"], "test-amr");
    assert_eq!(created["capabilities"], json!(["navigation", "docking"]));
    // capability_params defaulted to {}.
    assert_eq!(created["capability_params"], json!({}));

    // Get.
    let (status, got) = send(&app, "GET", &format!("/api/v1/robot-models/{id}"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(got["id"], created["id"]);

    // Update (full replace).
    let (status, updated) = send(
        &app,
        "PUT",
        &format!("/api/v1/robot-models/{id}"),
        Some(json!({
            "name": "test-amr-v2",
            "robot_type": "AMR",
            "capabilities": ["navigation"]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["name"], "test-amr-v2");
    assert_eq!(updated["capabilities"], json!(["navigation"]));

    // List contains it (paged envelope, TASK-058A). Sort newest-first so the
    // just-created row is on page 0 even when a shared test DB has leftovers.
    let (status, list) = send(
        &app,
        "GET",
        "/api/v1/robot-models?page_size=100&sort=created_at:desc",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        list["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["id"] == got["id"])
    );
    assert!(list["total"].as_i64().unwrap() >= 1);

    // Delete.
    let (status, _) = send(&app, "DELETE", &format!("/api/v1/robot-models/{id}"), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    // Gone -> 404.
    let (status, _) = send(&app, "GET", &format!("/api/v1/robot-models/{id}"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn organization_full_lifecycle_and_unique_code() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    // A unique code isolates this test from a shared test DB's leftovers.
    let code = format!("ORG-{}", &uuid::Uuid::new_v4().to_string()[..8]);

    // Create.
    let (status, created) = send(
        &app,
        "POST",
        "/api/v1/organizations",
        Some(json!({ "name": format!("물류1센터 {code}"), "code": code, "location": "경기 이천 · 3동" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {created}");
    let id = created["id"].as_str().expect("id").to_owned();
    assert_eq!(created["name"], format!("물류1센터 {code}"));
    assert_eq!(created["code"], code);

    // Get.
    let (status, got) = send(&app, "GET", &format!("/api/v1/organizations/{id}"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(got["id"], created["id"]);

    // Duplicate code -> unique violation -> 409.
    let (status, dup) = send(
        &app,
        "POST",
        "/api/v1/organizations",
        Some(json!({ "name": format!("다른 조직 {code}"), "code": code })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {dup}");

    // Update (full replace) — code may be cleared to null.
    let (status, updated) = send(
        &app,
        "PUT",
        &format!("/api/v1/organizations/{id}"),
        Some(json!({ "name": format!("물류1센터(개편) {code}"), "description": "라벨 전용" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["name"], format!("물류1센터(개편) {code}"));
    assert_eq!(updated["code"], Value::Null);
    assert_eq!(updated["description"], "라벨 전용");
    // Full replace: the location was not resent, so it is cleared.
    assert_eq!(updated["location"], Value::Null);

    // Delete.
    let (status, _) = send(&app, "DELETE", &format!("/api/v1/organizations/{id}"), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    // Gone -> 404.
    let (status, _) = send(&app, "GET", &format!("/api/v1/organizations/{id}"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// The label half of ADR-030: state is a real field, references are countable,
/// and a label wearing data cannot be deleted out from under it.
#[tokio::test]
async fn organization_state_reference_counts_and_delete_guard() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    let code = format!("ORG-{}", &uuid::Uuid::new_v4().to_string()[..8]);
    let (status, org) = send(
        &app,
        "POST",
        "/api/v1/organizations",
        Some(json!({ "name": format!("라벨 시험 조직 {code}"), "code": code })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {org}");
    let org_id = org["id"].as_str().expect("id").to_owned();
    // Omitted on create means live — a label nobody asked to retire is Active.
    assert_eq!(org["state"], "Active");

    // Unknown state is refused with the vocabulary, not a constraint name.
    let (status, body) = send(
        &app,
        "POST",
        "/api/v1/organizations",
        Some(json!({ "name": "잘못된 상태", "state": "Archived" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");

    // Nothing wears the label yet: every entity is present with a zero, so the
    // console can tell "none yet" from "the count failed".
    let (status, refs) = send(
        &app,
        "GET",
        &format!("/api/v1/organizations/{org_id}/references"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(refs["total"], 0);
    assert_eq!(
        refs["counts"].as_array().expect("counts").len(),
        // 13 = **소유자** 10종(ADR-030 스레딩 8 + ADR-046 설치본 + ADR-063 규약) + **제조사** 3종
        // (로봇 모델 · 설비 타입 · SW 계열, ADR-030 Amendment 1). 설비는 소유자를
        // 개체(`equipments`)가, 제조사를 타입(`equipment_types`)이 든다(ADR-062) —
        // 라벨이 갈라져 있어 거부 다이얼로그가 *"소유한 설비"* 와 *"만든 설비 타입"* 을
        // 따로 말한다.
        13,
        "both roles report, including the empty ones"
    );

    // Hang one map on the label.
    let (status, map) = send(
        &app,
        "POST",
        "/api/v1/maps",
        Some(json!({ "name": "라벨 시험 배경", "organization_id": org_id })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {map}");
    let map_id = map["id"].as_str().expect("id").to_owned();
    assert_eq!(map["organization_id"], org_id);

    let (_, refs) = send(
        &app,
        "GET",
        &format!("/api/v1/organizations/{org_id}/references"),
        None,
    )
    .await;
    assert_eq!(refs["total"], 1);

    // The label is a filter: asking for it returns the tagged map.
    let (status, page) = send(
        &app,
        "GET",
        &format!("/api/v1/maps?filter[organization_id]={org_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let items = page["items"].as_array().expect("items");
    assert_eq!(items.len(), 1, "only the tagged map: {page}");
    assert_eq!(items[0]["id"], map_id);

    // Deleting a worn label is refused, and the refusal names what wears it —
    // "cannot delete" alone would send the operator hunting through nine views.
    let (status, err) = send(
        &app,
        "DELETE",
        &format!("/api/v1/organizations/{org_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {err}");
    assert!(
        err.to_string().contains("maps=1"),
        "the refusal must say what still references it: {err}"
    );

    // Retiring it instead is always available, and existing references survive
    // — a retired label must not rewrite the history of what wore it.
    let (status, updated) = send(
        &app,
        "PUT",
        &format!("/api/v1/organizations/{org_id}"),
        Some(json!({ "name": format!("라벨 시험 조직 {code}"), "state": "Inactive" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {updated}");
    assert_eq!(updated["state"], "Inactive");
    let (_, map_after) = send(&app, "GET", &format!("/api/v1/maps/{map_id}"), None).await;
    assert_eq!(map_after["organization_id"], org_id);

    // Clear the reference and the delete goes through.
    let (status, _) = send(&app, "DELETE", &format!("/api/v1/maps/{map_id}"), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = send(
        &app,
        "DELETE",
        &format!("/api/v1/organizations/{org_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn work_instruction_pack_approval_lifecycle_and_supersede() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let name = common::name("wi");

    // Create Draft with two steps; server computes the hash.
    let (status, v1) = send(
        &app,
        "POST",
        "/api/v1/work-instructions",
        Some(json!({
            "name": name,
            "steps": [
                { "step_type": "Move", "parameters": { "to": "dock-1" } },
                { "step_type": "Verify", "parameters": { "criteria": "aligned" } }
            ]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {v1}");
    assert_eq!(v1["pack"]["approval_state"], "Draft");
    assert_eq!(v1["steps"].as_array().unwrap().len(), 2);
    assert_eq!(v1["steps"][0]["sequence"], 0);
    let v1_id = v1["pack"]["id"].as_str().unwrap().to_owned();
    let family = v1["pack"]["family_id"].as_str().unwrap().to_owned();
    let hash1 = v1["pack"]["pack_hash"].as_str().unwrap().to_owned();
    assert_eq!(hash1.len(), 64, "SHA-256 hex");

    // Editing content changes the hash (Draft only).
    let (status, edited) = send(
        &app,
        "PUT",
        &format!("/api/v1/work-instructions/{v1_id}"),
        Some(json!({
            "name": name,
            "steps": [ { "step_type": "Move", "parameters": { "to": "dock-2" } } ]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_ne!(
        edited["pack"]["pack_hash"], hash1,
        "content edit must rehash"
    );
    assert_eq!(edited["steps"].as_array().unwrap().len(), 1);

    // Draft -> Review -> Approved (approved_by recorded).
    let (status, _) = send(
        &app,
        "POST",
        &format!("/api/v1/work-instructions/{v1_id}/submit"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, approved) = send(
        &app,
        "POST",
        &format!("/api/v1/work-instructions/{v1_id}/approve"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {approved}");
    assert_eq!(approved["approval_state"], "Approved");
    assert!(approved["approved_by"].is_string(), "approved_by set");

    // Editing an Approved pack is rejected (409) — must clone instead.
    let (status, _) = send(
        &app,
        "PUT",
        &format!("/api/v1/work-instructions/{v1_id}"),
        Some(json!({ "name": name, "steps": [] })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Clone -> new Draft in the SAME family.
    let (status, v2) = send(
        &app,
        "POST",
        &format!("/api/v1/work-instructions/{v1_id}/clone"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(v2["pack"]["approval_state"], "Draft");
    assert_eq!(v2["pack"]["family_id"], family);
    let v2_id = v2["pack"]["id"].as_str().unwrap().to_owned();

    // Approve v2 -> BR-SOL-08: v1 is auto-superseded.
    send(
        &app,
        "POST",
        &format!("/api/v1/work-instructions/{v2_id}/submit"),
        None,
    )
    .await;
    let (status, _) = send(
        &app,
        "POST",
        &format!("/api/v1/work-instructions/{v2_id}/approve"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, v1_now) = send(
        &app,
        "GET",
        &format!("/api/v1/work-instructions/{v1_id}"),
        None,
    )
    .await;
    assert_eq!(
        v1_now["pack"]["approval_state"], "Superseded",
        "prior approved version must be deactivated (BR-SOL-08)"
    );

    // Cleanup — Superseded allows delete. v1 carries a step, so this also guards
    // the delete FK order: `instruction_steps` must be removed before the pack
    // row, else the FK constraint rejects the delete.
    let (status, _) = send(
        &app,
        "DELETE",
        &format!("/api/v1/work-instructions/{v1_id}"),
        None,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::NO_CONTENT,
        "deleting a pack that still has steps must succeed (FK order)"
    );
    // v2 is Approved -> delete is 409; that is the invariant, leave it (test DB).
    let (status, _) = send(
        &app,
        "DELETE",
        &format!("/api/v1/work-instructions/{v2_id}"),
        None,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "approved pack cannot be deleted"
    );
}

/// Regression (#097): a content edit (name/steps) must NOT wipe `zone_binding`.
/// The edit form does not carry `zone_binding`, so `UpsertPack.zone_binding`
/// arrives as `None`; `update()` must leave the create-time value intact rather
/// than binding NULL over it.
#[tokio::test]
async fn work_instruction_pack_update_preserves_zone_binding() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let name = common::name("wi-zb");

    // Create a Draft pack WITH a zone_binding.
    let (status, created) = send(
        &app,
        "POST",
        "/api/v1/work-instructions",
        Some(json!({
            "name": name,
            "steps": [ { "step_type": "Move", "parameters": { "to": "dock-1" } } ],
            "zone_binding": { "zone": "A-3", "mode": "exclusive" }
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {created}");
    assert_eq!(created["pack"]["zone_binding"]["zone"], "A-3");
    let id = created["pack"]["id"].as_str().unwrap().to_owned();

    // Edit name/steps WITHOUT sending zone_binding (mirrors the client save body).
    let (status, edited) = send(
        &app,
        "PUT",
        &format!("/api/v1/work-instructions/{id}"),
        Some(json!({
            "name": format!("{name}-v2"),
            "steps": [ { "step_type": "Move", "parameters": { "to": "dock-2" } } ]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {edited}");
    assert_eq!(
        edited["pack"]["zone_binding"]["zone"], "A-3",
        "content edit must preserve zone_binding, not NULL it out"
    );

    // Confirm via a fresh read too.
    let (_, fetched) = send(
        &app,
        "GET",
        &format!("/api/v1/work-instructions/{id}"),
        None,
    )
    .await;
    assert_eq!(fetched["pack"]["zone_binding"]["mode"], "exclusive");

    // Cleanup (Draft -> deletable).
    send(
        &app,
        "DELETE",
        &format!("/api/v1/work-instructions/{id}"),
        None,
    )
    .await;
}

#[tokio::test]
async fn job_template_lifecycle_and_skeleton_validation() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    let pack_ref = uuid::Uuid::new_v4().to_string();

    // Create with a mixed skeleton — Primitive + PackRef steps.
    let (status, created) = send(
        &app,
        "POST",
        "/api/v1/job-templates",
        Some(json!({
            "name": "pick-and-place",
            "description": "샘플 임무 골격",
            "mission_skeleton": [
                { "kind": "Primitive", "action": "navigate", "params": { "to": "A1" } },
                { "kind": "PackRef", "pack_id": pack_ref }
            ]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {created}");
    let id = created["id"].as_str().expect("id").to_owned();
    assert_eq!(created["name"], "pick-and-place");
    assert_eq!(created["version"], 1);
    assert_eq!(created["mission_skeleton"].as_array().unwrap().len(), 2);

    // Get.
    let (status, got) = send(&app, "GET", &format!("/api/v1/job-templates/{id}"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(got["id"], created["id"]);

    // Update (full replace) — version bumps, skeleton may be emptied.
    let (status, updated) = send(
        &app,
        "PUT",
        &format!("/api/v1/job-templates/{id}"),
        Some(json!({ "name": "pick-and-place-v2", "mission_skeleton": [] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["name"], "pick-and-place-v2");
    assert_eq!(updated["version"], 2);
    assert_eq!(updated["mission_skeleton"], json!([]));

    // Invalid skeleton — a Primitive step with no action -> 422.
    let (status, _) = send(
        &app,
        "POST",
        "/api/v1/job-templates",
        Some(json!({
            "name": "bad",
            "mission_skeleton": [{ "kind": "Primitive" }]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // Invalid skeleton — a PackRef step with a non-UUID pack_id -> 422.
    let (status, _) = send(
        &app,
        "POST",
        "/api/v1/job-templates",
        Some(json!({
            "name": "bad2",
            "mission_skeleton": [{ "kind": "PackRef", "pack_id": "not-a-uuid" }]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // Delete.
    let (status, _) = send(&app, "DELETE", &format!("/api/v1/job-templates/{id}"), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    // Gone -> 404.
    let (status, _) = send(&app, "GET", &format!("/api/v1/job-templates/{id}"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn unknown_id_is_404() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let missing = "00000000-0000-0000-0000-000000000000";
    let (status, _) = send(&app, "GET", &format!("/api/v1/equipments/{missing}"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn robot_instance_duplicate_serial_is_409() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    // A model to hang the instances off of.
    let (_, model) = send(
        &app,
        "POST",
        "/api/v1/robot-models",
        Some(json!({ "name": "m", "robot_type": "AGV" })),
    )
    .await;
    let model_id = model["id"].as_str().unwrap().to_owned();

    let serial = "SR-DUP-TEST-0001";
    let make = json!({ "model_id": model_id, "serial_number": serial });

    let (status, first) = send(&app, "POST", "/api/v1/robot-instances", Some(make.clone())).await;
    assert_eq!(status, StatusCode::CREATED);
    let first_id = first["id"].as_str().unwrap().to_owned();

    // Same serial -> unique violation -> 409.
    let (status, _) = send(&app, "POST", "/api/v1/robot-instances", Some(make)).await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Cleanup.
    send(
        &app,
        "DELETE",
        &format!("/api/v1/robot-instances/{first_id}"),
        None,
    )
    .await;
    send(
        &app,
        "DELETE",
        &format!("/api/v1/robot-models/{model_id}"),
        None,
    )
    .await;
}
