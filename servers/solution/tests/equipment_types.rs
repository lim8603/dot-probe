//! Equipment reference tier (ADR-062): the seeded generic types, an instance
//! pointing at a type, and the two refusals that keep the tier honest (system
//! rows stay; a type with instances stays).
//!
//! Gated on `TEST_DATABASE_URL` like the other suites: unset ⇒ skip.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use axum::Router;
use axum::http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

mod common;
use common::{router, send};

fn name(stem: &str) -> String {
    format!(
        "{}-{}",
        common::stable_name(stem),
        &Uuid::new_v4().to_string()[..8]
    )
}

async fn system_type(app: &Router, kind: &str) -> Value {
    let uri = format!("/api/v1/equipment-types?filter[kind]={kind}&filter[is_system]=true");
    let (status, page) = send(app, "GET", &uri, None).await;
    assert_eq!(status, StatusCode::OK, "body = {page}");
    page["items"][0].clone()
}

/// The seed migration plants one generic system type per catalogue kind, and the
/// catalogue (`/equipment-kinds`) and the seed must name the same kinds.
#[tokio::test]
async fn seeded_system_types_mirror_the_kind_catalogue() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let (status, kinds) = send(&app, "GET", "/api/v1/equipment-kinds", None).await;
    assert_eq!(status, StatusCode::OK, "body = {kinds}");
    let kinds: Vec<&str> = kinds
        .as_array()
        .expect("kinds array")
        .iter()
        .map(|k| k["kind"].as_str().expect("kind"))
        .collect();
    assert_eq!(kinds.len(), 7);

    let (status, page) = send(
        &app,
        "GET",
        "/api/v1/equipment-types?filter[is_system]=true&page_size=100",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {page}");
    let mut seeded: Vec<&str> = page["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|t| t["kind"].as_str().expect("kind"))
        .collect();
    seeded.sort_unstable();
    let mut expected = kinds.clone();
    expected.sort_unstable();
    assert_eq!(seeded, expected, "seed and catalogue drifted");
}

/// Type to instance: the instance row reads its kind, type name and
/// manufacturer from the type; a type in use cannot be deleted; the instance
/// can move to another type (the vendor decided later, ADR-062).
#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn instance_points_at_a_type_and_protects_it() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    // A vendor type of kind Charger.
    let type_name = name("type");
    let (status, created) = send(
        &app,
        "POST",
        "/api/v1/equipment-types",
        Some(json!({
            "name": type_name,
            "kind": "Charger",
            "spec": { "rated_power_kw": 7.5 }
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {created}");
    let type_id = created["id"].as_str().expect("id").to_owned();
    assert_eq!(created["is_system"], false);
    assert_eq!(created["instance_count"], 0);

    // An instance of it.
    let equipment_name = name("equip");
    let (status, equipment) = send(
        &app,
        "POST",
        "/api/v1/equipments",
        Some(json!({ "name": equipment_name, "type_id": type_id })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {equipment}");
    let equipment_id = equipment["id"].as_str().expect("id").to_owned();
    assert_eq!(equipment["type_id"], type_id);
    assert_eq!(equipment["type_name"], type_name);
    assert_eq!(equipment["equipment_type"], "Charger");
    assert_eq!(equipment["type_is_system"], false);

    // The type now counts it — and refuses to go while it is there.
    let (status, fetched) = send(
        &app,
        "GET",
        &format!("/api/v1/equipment-types/{type_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(fetched["instance_count"], 1);
    let (status, body) = send(
        &app,
        "DELETE",
        &format!("/api/v1/equipment-types/{type_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");

    // `filter[type_id]` lists the instances of a type; `filter[placed]=false`
    // is the "unplaced" view, and a freshly registered unit is on no drawing yet.
    let (status, page) = send(
        &app,
        "GET",
        &format!("/api/v1/equipments?filter[type_id]={type_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page["total"], 1);
    assert_eq!(page["items"][0]["placed"], false);
    assert_eq!(page["items"][0]["placements"], json!([]));
    let (status, page) = send(
        &app,
        "GET",
        &format!("/api/v1/equipments?filter[type_id]={type_id}&filter[placed]=false"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page["total"], 1);
    let (status, page) = send(
        &app,
        "GET",
        &format!("/api/v1/equipments?filter[type_id]={type_id}&filter[placed]=true"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page["total"], 0);

    // A type swap keeps the kind and does not go back to generic (ADR-069):
    // the generic Door is the wrong kind, the generic Charger is generic.
    for (target, why) in [
        (system_type(&app, "Door").await, "kind differs"),
        (system_type(&app, "Charger").await, "real → generic"),
    ] {
        let (status, body) = send(
            &app,
            "PUT",
            &format!("/api/v1/equipments/{equipment_id}"),
            Some(json!({ "name": equipment_name, "type_id": target["id"] })),
        )
        .await;
        assert_eq!(status, StatusCode::CONFLICT, "{why}: body = {body}");
    }

    // Vendor changed: another real Charger type takes the unit, the derived
    // columns follow, and the unit remembers where it came from.
    let (status, other) = send(
        &app,
        "POST",
        "/api/v1/equipment-types",
        Some(json!({ "name": name("type-b"), "kind": "Charger" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {other}");
    let (status, moved) = send(
        &app,
        "PUT",
        &format!("/api/v1/equipments/{equipment_id}"),
        Some(json!({ "name": equipment_name, "type_id": other["id"] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {moved}");
    assert_eq!(moved["type_id"], other["id"]);
    assert_eq!(moved["equipment_type"], "Charger");
    assert_eq!(moved["type_swapped_from"]["id"], type_id);
    assert_eq!(moved["type_swapped_from"]["name"], type_name);
    assert!(moved["type_swapped_from"]["at"].is_string());

    // Released, the first vendor type can be deleted; the unit goes before
    // the type it now points at.
    let (status, _) = send(
        &app,
        "DELETE",
        &format!("/api/v1/equipment-types/{type_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = send(
        &app,
        "DELETE",
        &format!("/api/v1/equipments/{equipment_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = send(
        &app,
        "DELETE",
        &format!("/api/v1/equipment-types/{}", other["id"].as_str().unwrap()),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

/// System rows are the kinds' generic types: undeletable, kind fixed, spec
/// and name editable.
#[tokio::test]
async fn system_types_keep_their_kind_and_cannot_be_deleted() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let charger = system_type(&app, "Charger").await;
    let id = charger["id"].as_str().expect("id");
    let path = format!("/api/v1/equipment-types/{id}");

    let (status, body) = send(&app, "DELETE", &path, None).await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");
    assert_eq!(
        body["reason_code"], "equipment_type.system_undeletable",
        "{body}"
    );

    let (status, body) = send(
        &app,
        "PUT",
        &path,
        Some(json!({ "name": charger["name"], "kind": "Door", "spec": {} })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");
    assert_eq!(
        body["reason_code"], "equipment_type.system_keeps_kind",
        "{body}"
    );

    // Spec edits are fine — the generic charger can carry a default spec.
    let (status, body) = send(
        &app,
        "PUT",
        &path,
        Some(json!({ "name": charger["name"], "kind": "Charger", "spec": charger["spec"] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {body}");

    // An instance cannot point at nothing.
    let (status, body) = send(
        &app,
        "POST",
        "/api/v1/equipments",
        Some(json!({ "name": name("orphan"), "type_id": Uuid::new_v4() })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");
}
