//! The generic → real type swap on robot and payload units (ADR-069, TASK-180
//! S8): `PUT /robot-instances/{id}/model` · `PUT /payload-instances/{id}/type`.
//! The unit keeps its id and references; the swap is recorded; the kind stays;
//! a real unit never goes back to a generic type; a generic type cannot be
//! deleted. The equipment side of the same rule is in `equipment_types.rs`.
//!
//! Gated on `TEST_DATABASE_URL` like the other suites: unset ⇒ skip.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use axum::Router;
use axum::http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

mod common;
use common::{Fixture, fixture};

async fn send(app: &Router, method: &str, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
    let reply = common::admin_request(app, method, uri, body, None).await;
    (reply.status, reply.body)
}

async fn create_model(app: &Router, tag: &str, kind: &str) -> Value {
    let (status, model) = send(
        app,
        "POST",
        "/api/v1/robot-models",
        Some(json!({ "name": common::name(tag), "robot_kind": kind })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {model}");
    model
}

async fn create_robot(app: &Router, model_id: &str, tag: &str) -> Value {
    let (status, row) = send(
        app,
        "POST",
        "/api/v1/robot-instances",
        Some(json!({ "model_id": model_id, "serial_number": common::name(tag) })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {row}");
    row
}

fn id_of(v: &Value) -> String {
    v["id"].as_str().unwrap().to_owned()
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn robot_unit_swaps_model_within_its_kind_and_keeps_its_assignment() {
    let Some(Fixture { app, pool }) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let app = &app;
    let amr_a = create_model(app, "swap-amr-a", "amr").await;
    let amr_b = create_model(app, "swap-amr-b", "amr").await;
    let forklift = create_model(app, "swap-forklift", "forklift").await;
    let unit = create_robot(app, &id_of(&amr_a), "swap-unit").await;
    let unit_id = id_of(&unit);
    assert!(unit["type_swapped_from"].is_null());
    let swap = |model: &Value| {
        let path = format!("/api/v1/robot-instances/{unit_id}/model");
        let body = json!({ "model_id": model["id"] });
        async move { send(app, "PUT", &path, Some(body)).await }
    };

    // A draft solution has the unit on model A's row.
    let map_id: Uuid = sqlx::query_scalar("INSERT INTO maps (name) VALUES ($1) RETURNING id")
        .bind(common::name("swap-map"))
        .fetch_one(&pool)
        .await
        .unwrap();
    let (status, sol) = send(
        app,
        "POST",
        "/api/v1/solutions",
        Some(json!({ "name": common::name("swap-sol"), "map_id": map_id })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {sol}");
    let sol_id = id_of(&sol);
    let (status, body) = send(
        app,
        "PUT",
        &format!("/api/v1/solutions/{sol_id}/robot-assignments"),
        Some(json!({ "robot_assignments": [
            { "model_id": amr_a["id"], "count": 2 },
            { "model_id": amr_a["id"], "instances": [unit_id] },
        ] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {body}");

    // Refused: the kind differs · the model it already has · an unknown model.
    let (status, body) = swap(&forklift).await;
    assert_eq!(status, StatusCode::CONFLICT, "kind: {body}");
    let (status, body) = swap(&amr_a).await;
    assert_eq!(status, StatusCode::CONFLICT, "same model: {body}");
    let (status, body) = swap(&json!({ "id": Uuid::new_v4() })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "unknown: {body}");

    // Same kind: the unit points at B, remembers A, keeps its serial — and
    // the assignment row moved with it (the count row stays where it was).
    let (status, swapped) = swap(&amr_b).await;
    assert_eq!(status, StatusCode::OK, "body = {swapped}");
    assert_eq!(swapped["id"], unit_id);
    assert_eq!(swapped["model_id"], amr_b["id"]);
    assert_eq!(swapped["serial_number"], unit["serial_number"]);
    assert_eq!(swapped["type_swapped_from"]["id"], amr_a["id"]);
    assert_eq!(swapped["type_swapped_from"]["name"], amr_a["name"]);
    assert!(swapped["type_swapped_from"]["at"].is_string());
    assert!(swapped["type_swapped_from"]["by"].is_string());
    let (status, sol) = send(app, "GET", &format!("/api/v1/solutions/{sol_id}"), None).await;
    assert_eq!(status, StatusCode::OK, "body = {sol}");
    assert_eq!(
        sol["robot_assignments"],
        json!([
            { "model_id": amr_a["id"], "count": 2 },
            { "model_id": amr_b["id"], "instances": [unit_id] },
        ])
    );
    assert_eq!(swapped["placements"][0]["solution_id"], sol_id);

    // The reverse direction is a swap too (real → real); a generic model is
    // not — mark B generic and try to go back onto it from a real unit.
    let (status, back) = swap(&amr_a).await;
    assert_eq!(status, StatusCode::OK, "body = {back}");
    assert_eq!(back["type_swapped_from"]["id"], amr_b["id"]);
    sqlx::query("UPDATE robot_models SET is_system = true WHERE id = $1")
        .bind(Uuid::parse_str(&id_of(&amr_b)).unwrap())
        .execute(&pool)
        .await
        .unwrap();
    let (status, body) = swap(&amr_b).await;
    assert_eq!(status, StatusCode::CONFLICT, "real → generic: {body}");
    // …and a generic model cannot be deleted.
    let (status, body) = send(
        app,
        "DELETE",
        &format!("/api/v1/robot-models/{}", id_of(&amr_b)),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "delete generic: {body}");
    // A unit that *is* on a generic model moves to a real one — the intended
    // direction (simulation first, then the vendor decides).
    let generic_unit = create_robot(app, &id_of(&amr_b), "swap-generic-unit").await;
    let (status, real) = send(
        app,
        "PUT",
        &format!("/api/v1/robot-instances/{}/model", id_of(&generic_unit)),
        Some(json!({ "model_id": amr_a["id"] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "generic → real: {real}");

    // Tidy: units, solution, models (B back to real so it can go).
    for unit in [&unit_id, &id_of(&generic_unit)] {
        let (status, _) = send(
            app,
            "DELETE",
            &format!("/api/v1/robot-instances/{unit}"),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }
    sqlx::query("DELETE FROM solutions WHERE id = $1")
        .bind(Uuid::parse_str(&sol_id).unwrap())
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE robot_models SET is_system = false WHERE id = $1")
        .bind(Uuid::parse_str(&id_of(&amr_b)).unwrap())
        .execute(&pool)
        .await
        .unwrap();
    for model in [&amr_a, &amr_b, &forklift] {
        let (status, _) = send(
            app,
            "DELETE",
            &format!("/api/v1/robot-models/{}", id_of(model)),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }
}

async fn create_payload(app: &Router, tag: &str, tracked: bool) -> Value {
    let (status, row) = send(
        app,
        "POST",
        "/api/v1/payloads",
        Some(json!({ "name": common::name(tag), "instance_tracking": tracked })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {row}");
    row
}

#[tokio::test]
async fn payload_unit_swaps_type_onto_a_tracked_real_type_only() {
    let Some(Fixture { app, pool }) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let app = &app;
    let tote_a = create_payload(app, "swap-tote-a", true).await;
    let tote_b = create_payload(app, "swap-tote-b", true).await;
    let by_type_only = create_payload(app, "swap-box", false).await;
    let (status, unit) = send(
        app,
        "POST",
        "/api/v1/payload-instances",
        Some(json!({ "payload_id": tote_a["id"], "serial_number": common::name("swap-pl") })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {unit}");
    let unit_id = id_of(&unit);
    let swap = |target: &Value| {
        let path = format!("/api/v1/payload-instances/{unit_id}/type");
        let body = json!({ "payload_id": target["id"] });
        async move { send(app, "PUT", &path, Some(body)).await }
    };

    // Refused: a type run by type only · the type it already has · unknown.
    let (status, body) = swap(&by_type_only).await;
    assert_eq!(status, StatusCode::CONFLICT, "untracked: {body}");
    let (status, body) = swap(&tote_a).await;
    assert_eq!(status, StatusCode::CONFLICT, "same type: {body}");
    let (status, body) = swap(&json!({ "id": Uuid::new_v4() })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "unknown: {body}");

    // Tracked real type: the unit moves and remembers.
    let (status, swapped) = swap(&tote_b).await;
    assert_eq!(status, StatusCode::OK, "body = {swapped}");
    assert_eq!(swapped["payload_id"], tote_b["id"]);
    assert_eq!(swapped["serial_number"], unit["serial_number"]);
    assert_eq!(swapped["type_swapped_from"]["id"], tote_a["id"]);
    assert_eq!(swapped["type_swapped_from"]["name"], tote_a["name"]);

    // Generic is not a way back; and a generic type stays.
    sqlx::query("UPDATE payloads SET is_system = true WHERE id = $1")
        .bind(Uuid::parse_str(&id_of(&tote_a)).unwrap())
        .execute(&pool)
        .await
        .unwrap();
    let (status, body) = swap(&tote_a).await;
    assert_eq!(status, StatusCode::CONFLICT, "real → generic: {body}");
    let (status, body) = send(
        app,
        "DELETE",
        &format!("/api/v1/payloads/{}", id_of(&tote_a)),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "delete generic: {body}");
    let (status, page) = send(
        app,
        "GET",
        "/api/v1/payloads?filter[is_system]=true&page_size=100",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        page["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["id"] == tote_a["id"])
    );

    // Tidy.
    let (status, _) = send(
        app,
        "DELETE",
        &format!("/api/v1/payload-instances/{unit_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    sqlx::query("UPDATE payloads SET is_system = false WHERE id = $1")
        .bind(Uuid::parse_str(&id_of(&tote_a)).unwrap())
        .execute(&pool)
        .await
        .unwrap();
    for payload in [&tote_a, &tote_b, &by_type_only] {
        let (status, _) = send(
            app,
            "DELETE",
            &format!("/api/v1/payloads/{}", id_of(payload)),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }
}
