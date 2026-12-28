//! Baseline-data CRUD integration tests.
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
            "capabilities": ["navigation", "docking"]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {created}");
    let id = created["id"].as_str().expect("id").to_owned();
    assert_eq!(created["name"], "test-amr");
    assert_eq!(created["capabilities"], json!(["navigation", "docking"]));
    // capability_params defaulted to {}, the curve radius floor to 50 mm and the
    // safety fields' side margin to 300 mm.
    assert_eq!(created["capability_params"], json!({}));
    assert_eq!(created["curve_radius_floor_mm"], 50);
    assert_eq!(created["field_side_margin_mm"], 300);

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
            "capabilities": ["navigation"]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["name"], "test-amr-v2");
    assert_eq!(updated["capabilities"], json!(["navigation"]));

    // A floor is set as sent, and only a positive one.
    for (floor, expected) in [(120, StatusCode::OK), (0, StatusCode::UNPROCESSABLE_ENTITY)] {
        let (status, body) = send(
            &app,
            "PUT",
            &format!("/api/v1/robot-models/{id}"),
            Some(json!({ "name": "test-amr-v2", "curve_radius_floor_mm": floor })),
        )
        .await;
        assert_eq!(status, expected, "floor {floor}: {body}");
        if status == StatusCode::OK {
            assert_eq!(body["curve_radius_floor_mm"], floor);
        }
    }

    // List contains it (paged envelope). Sort newest-first so the just-created
    // row is on page 0 even when a shared test DB has leftovers.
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
    let (status, body) = send(&app, "GET", &format!("/api/v1/robot-models/{id}"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["reason_code"], "resource.not_found", "{body}");
}

/// The fields nothing reads are gone: a console that still sends them is answered as
/// if it had not, no list sorts or filters by them, and no values are suggested.
#[tokio::test]
async fn a_robot_model_has_no_field_that_nothing_reads() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let (status, created) = send(
        &app,
        "POST",
        "/api/v1/robot-models",
        Some(json!({
            "name": common::name("unread"),
            "robot_type": "AMR",
            "kinematics_model": "Differential",
            "localization_strategy": "SLAM2D",
            "robot_kind": "agv"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {created}");
    assert_eq!(created["robot_kind"], "agv");
    for field in ["robot_type", "kinematics_model", "localization_strategy"] {
        assert!(created.get(field).is_none(), "{field}: {created}");
    }
    for uri in [
        "/api/v1/robot-models?sort=robot_type:asc",
        "/api/v1/robot-models?filter[robot_type]=AMR",
    ] {
        let (status, body) = send(&app, "GET", uri, None).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{uri}: {body}");
    }
    let uri = "/api/v1/robot-models/field-values/robot_type";
    let (status, body) = send(&app, "GET", uri, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
}

/// A model's safety field margins are kept as sent within what a scanner
/// draws, and a front margin left out is none.
#[tokio::test]
async fn robot_model_field_margins_are_checked() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let name = format!("test-amr-margins-{}", uuid::Uuid::new_v4());
    let (status, created) = send(
        &app,
        "POST",
        "/api/v1/robot-models",
        Some(json!({ "name": name })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {created}");
    let id = created["id"].as_str().expect("id").to_owned();
    assert!(created["field_front_margin_mm"].is_null());

    // A side margin is set as sent, from 0 to 1000 mm.
    for (margin, expected) in [
        (0, StatusCode::OK),
        (200, StatusCode::OK),
        (1001, StatusCode::UNPROCESSABLE_ENTITY),
        (-1, StatusCode::UNPROCESSABLE_ENTITY),
    ] {
        let (status, body) = send(
            &app,
            "PUT",
            &format!("/api/v1/robot-models/{id}"),
            Some(json!({ "name": name, "field_side_margin_mm": margin })),
        )
        .await;
        assert_eq!(status, expected, "margin {margin}: {body}");
        if status == StatusCode::OK {
            assert_eq!(body["field_side_margin_mm"], margin);
        }
    }

    // A front margin is set as sent, from 0 to 5000 mm, and left out it is
    // none: the side margin stands for it.
    for (margin, expected) in [
        (json!(1400), StatusCode::OK),
        (json!(null), StatusCode::OK),
        (json!(5001), StatusCode::UNPROCESSABLE_ENTITY),
        (json!(-1), StatusCode::UNPROCESSABLE_ENTITY),
    ] {
        let (status, body) = send(
            &app,
            "PUT",
            &format!("/api/v1/robot-models/{id}"),
            Some(json!({ "name": name, "field_front_margin_mm": margin })),
        )
        .await;
        assert_eq!(status, expected, "front margin {margin}: {body}");
        if status == StatusCode::OK {
            assert_eq!(body["field_front_margin_mm"], margin);
        }
    }

    let (status, _) = send(&app, "DELETE", &format!("/api/v1/robot-models/{id}"), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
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
        Some(json!({ "name": format!("Center 1 {code}"), "code": code, "location": "Site A, Bldg 3" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {created}");
    let id = created["id"].as_str().expect("id").to_owned();
    assert_eq!(created["name"], format!("Center 1 {code}"));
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
        Some(json!({ "name": format!("Other organization {code}"), "code": code })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {dup}");

    // Update (full replace) — code may be cleared to null.
    let (status, updated) = send(
        &app,
        "PUT",
        &format!("/api/v1/organizations/{id}"),
        Some(json!({ "name": format!("Center 1 v2 {code}"), "description": "label only" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["name"], format!("Center 1 v2 {code}"));
    assert_eq!(updated["code"], Value::Null);
    assert_eq!(updated["description"], "label only");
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
        Some(json!({ "name": format!("Label test organization {code}"), "code": code })),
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
        Some(json!({ "name": "Bad state", "state": "Archived" })),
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
        // 13 = 10 owner references (8 threaded by ADR-030, installs by ADR-046,
        // protocols by ADR-063) + 3 manufacturer references (robot models, equipment
        // types, software packages). An equipment's owner sits on the instance
        // (`equipments`) and its manufacturer on the type (`equipment_types`)
        // (ADR-062), so the two roles report separately.
        13,
        "both roles report, including the empty ones"
    );

    // Hang one map on the label.
    let (status, map) = send(
        &app,
        "POST",
        "/api/v1/maps",
        Some(json!({ "name": "Label test background", "organization_id": org_id })),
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

    // Deleting a worn label is refused, and the refusal names what wears it:
    // "cannot delete" alone would send the operator hunting through every view.
    let (status, err) = send(
        &app,
        "DELETE",
        &format!("/api/v1/organizations/{org_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {err}");
    assert_eq!(err["reason_code"], "organization.referenced", "{err}");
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
        Some(json!({ "name": format!("Label test organization {code}"), "state": "Inactive" })),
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
async fn work_instruction_pack_is_a_head_with_snapshots() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let name = common::name("wi");

    // Create the head (v1) with two steps; server computes the hash and freezes v1.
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
    assert_eq!(v1["pack"]["version"], 1);
    assert_eq!(v1["pack"]["referenced_by_count"], 0);
    assert!(
        v1["pack"].get("approval_state").is_none(),
        "approval axis is gone"
    );
    assert_eq!(v1["steps"].as_array().unwrap().len(), 2);
    assert_eq!(v1["steps"][0]["sequence"], 0);
    let id = v1["pack"]["id"].as_str().unwrap().to_owned();
    let hash1 = v1["pack"]["pack_hash"].as_str().unwrap().to_owned();
    assert_eq!(hash1.len(), 64, "SHA-256 hex");

    let (status, versions) = send(
        &app,
        "GET",
        &format!("/api/v1/work-instructions/{id}/versions"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {versions}");
    let rows = versions.as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["version"], 1);
    assert_eq!(rows[0]["pack_hash"], hash1);
    assert_eq!(rows[0]["steps"].as_array().unwrap().len(), 2);
    assert_eq!(
        rows[0]["created_by_name"],
        common::admin_username(),
        "the publisher is the caller"
    );
    assert!(rows[0]["restored_from"].is_null());
    assert_eq!(rows[0]["referenced_by"], 0);

    // Unpinned head: the edit lands in place (still v1, the snapshot refreshed;
    // ADR-065), and the content edit rehashes.
    let (status, edited) = send(
        &app,
        "PUT",
        &format!("/api/v1/work-instructions/{id}"),
        Some(json!({
            "name": name,
            "steps": [ { "step_type": "Move", "parameters": { "to": "dock-2" } } ]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {edited}");
    assert_eq!(edited["pack"]["version"], 1, "no pin ⇒ in place");
    assert_ne!(
        edited["pack"]["pack_hash"], hash1,
        "content edit must rehash"
    );
    assert_eq!(edited["steps"].as_array().unwrap().len(), 1);
    let (_, versions) = send(
        &app,
        "GET",
        &format!("/api/v1/work-instructions/{id}/versions"),
        None,
    )
    .await;
    let rows = versions.as_array().unwrap();
    assert_eq!(rows.len(), 1, "in-place save refreshes v1, adds nothing");
    assert_eq!(rows[0]["pack_hash"], edited["pack"]["pack_hash"]);
    assert_eq!(rows[0]["steps"].as_array().unwrap().len(), 1);

    // Restoring the head version is refused — there is nothing to restore.
    let (status, _) = send(
        &app,
        "POST",
        &format!("/api/v1/work-instructions/{id}/versions/1/restore"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // The approval routes are gone.
    let (status, _) = send(
        &app,
        "POST",
        &format!("/api/v1/work-instructions/{id}/submit"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Cleanup — the head carries a step and a snapshot (CASCADE); this also
    // guards the delete FK order: `instruction_steps` before the pack row.
    let (status, _) = send(
        &app,
        "DELETE",
        &format!("/api/v1/work-instructions/{id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

/// A content edit (name/steps) must NOT wipe `zone_binding`.
/// The edit form does not carry `zone_binding`, so `UpsertPack.zone_binding`
/// arrives as `None`; the update must leave the create-time value intact rather
/// than binding NULL over it.
#[tokio::test]
async fn work_instruction_pack_update_preserves_zone_binding() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let name = common::name("wi-zb");

    // Create a pack WITH a zone_binding.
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

    // Cleanup.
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
            "description": "Sample mission skeleton",
            "mission_skeleton": [
                { "kind": "Primitive", "action": "navigate", "target": "A1", "params": { "to": "A1" } },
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

/// A unit's own capability parameters are checked against the capabilities it
/// declares: its model's, when it lists none of its own.
#[tokio::test]
async fn a_units_parameters_name_the_capabilities_it_inherits() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let (status, model) = send(
        &app,
        "POST",
        "/api/v1/robot-models",
        Some(json!({"name": "params-amr", "capabilities": ["manipulation"]})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {model}");
    // One no earlier run left behind.
    let serial = format!("t-{}", uuid::Uuid::new_v4().simple());
    for (params, expected) in [
        (
            json!({"manipulation": {"max_reach_mm": 900}}),
            StatusCode::CREATED,
        ),
        (json!({"docking": {}}), StatusCode::UNPROCESSABLE_ENTITY),
        (
            json!({"manipulation": 900}),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
    ] {
        let (status, body) = send(
            &app,
            "POST",
            "/api/v1/robot-instances",
            Some(json!({
                "model_id": model["id"], "serial_number": serial,
                "capability_params_override": params,
            })),
        )
        .await;
        assert_eq!(status, expected, "{serial}: {body}");
    }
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
        Some(json!({ "name": "m" })),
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

#[tokio::test]
async fn a_structured_capability_entry_is_refused_naming_its_position() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    let (status, body) = send(
        &app,
        "POST",
        "/api/v1/robot-models",
        Some(json!({
            "name": "structured-capability",
            "capabilities": ["navigation", { "id": "legacy", "param": 3 }]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");
    let text = body.to_string();
    assert!(text.contains("entry 1"), "the position is named: {text}");
    assert!(text.contains("string"), "{text}");
}

/// An error the HTTP framework words before a handler is reached, a path or a body
/// it refuses, answers the same JSON error body as a handler's own.
#[tokio::test]
async fn an_error_the_framework_words_is_the_json_error_body() {
    use axum::body::{Body, to_bytes};
    use axum::http::{Request, StatusCode, header};
    use tower::ServiceExt;

    let Some(app) = router().await else {
        return; // TEST_DATABASE_URL unset — skip.
    };
    let token = common::auth_token().await;
    for (method, uri, body, status) in [
        (
            "GET",
            "/api/v1/maps/not-a-uuid",
            "",
            StatusCode::BAD_REQUEST,
        ),
        ("POST", "/api/v1/maps", "{", StatusCode::BAD_REQUEST),
        (
            "POST",
            "/api/v1/maps",
            "{}",
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        ("PATCH", "/api/v1/maps", "", StatusCode::METHOD_NOT_ALLOWED),
        ("GET", "/api/v1/no-such-thing", "", StatusCode::NOT_FOUND),
    ] {
        let request = Request::builder()
            .method(method)
            .uri(uri)
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body))
            .unwrap();
        let answer = app.clone().oneshot(request).await.unwrap();
        assert_eq!(answer.status(), status, "{method} {uri}");
        let kind = answer.headers().get(header::CONTENT_TYPE).cloned();
        let bytes = to_bytes(answer.into_body(), usize::MAX).await.unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert_eq!(
            kind.as_ref().and_then(|k| k.to_str().ok()),
            Some("application/json"),
            "{method} {uri} answers {status} as plain text: {text}"
        );
        let body: Value = serde_json::from_str(&text).expect("json");
        assert!(
            body["error"].as_str().is_some_and(|e| !e.is_empty()),
            "{text}"
        );
    }
}
