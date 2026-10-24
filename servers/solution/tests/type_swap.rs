//! The generic-to-real type swap on robot and payload units (ADR-069):
//! `PUT /robot-instances/{id}/model` and `PUT /payload-instances/{id}/type`.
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
    let (status, other) = send(
        app,
        "POST",
        "/api/v1/robot-instances",
        Some(json!({ "model_id": amr_a["id"], "serial_number": common::name("swap-other") })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {other}");
    let other_id = id_of(&other);
    let (status, body) = send(
        app,
        "PUT",
        &format!("/api/v1/solutions/{sol_id}/robot-assignments"),
        Some(json!({ "robot_assignments": [
            { "model_id": amr_a["id"], "instances": [other_id] },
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
    // the assignment row moved with it (the other unit's row stays where it was).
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
            { "model_id": amr_a["id"], "instances": [other_id] },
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
    for unit in [&unit_id, &other_id, &id_of(&generic_unit)] {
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

/// A stale `If-Match` answers 412 on a server with **one database connection**.
/// These saves hold a transaction when they find the token stale, so telling a
/// stale token from a missing row must not wait for a second connection: on a
/// pool of one that wait ends in the acquire timeout and a 500. The equipment
/// type save is here too, since it shares the trap.
#[tokio::test]
async fn a_stale_if_match_is_412_on_a_pool_of_one() {
    let Some(Fixture { app, pool }) = fixture().await else {
        return;
    };
    let app = &app;
    let (status, charger) = send(
        app,
        "POST",
        "/api/v1/equipment-types",
        Some(json!({ "name": common::name("stale-type"), "kind": "Charger" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {charger}");
    let amr_a = create_model(app, "stale-amr-a", "amr").await;
    let amr_b = create_model(app, "stale-amr-b", "amr").await;
    let robot = create_robot(app, &id_of(&amr_a), "stale-amr").await;
    let tote_a = create_payload(app, "stale-tote-a", true).await;
    let tote_b = create_payload(app, "stale-tote-b", true).await;
    let (status, unit) = send(
        app,
        "POST",
        "/api/v1/payload-instances",
        Some(json!({ "payload_id": tote_a["id"], "serial_number": common::name("stale-pl") })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {unit}");

    let one = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(std::time::Duration::from_millis(250))
        .connect_with((*pool.connect_options()).clone())
        .await
        .expect("a pool of one");
    let one_app = common::router_on(one);
    let token = common::auth_token().await;
    let cases = [
        (
            format!("/api/v1/equipment-types/{}", id_of(&charger)),
            json!({ "name": charger["name"], "kind": "Charger", "ports": charger["ports"] }),
        ),
        (
            format!("/api/v1/robot-instances/{}/model", id_of(&robot)),
            json!({ "model_id": amr_b["id"] }),
        ),
        (
            format!("/api/v1/payload-instances/{}/type", id_of(&unit)),
            json!({ "payload_id": tote_b["id"] }),
        ),
    ];
    for (path, body) in cases {
        let reply = common::request(
            &one_app,
            "PUT",
            &path,
            Some(body),
            common::Opts {
                token: Some(&token),
                // A well-formed token older than any row.
                if_match: Some("\"0\""),
                ..common::Opts::default()
            },
        )
        .await;
        assert_eq!(
            reply.status,
            StatusCode::PRECONDITION_FAILED,
            "{path}: {}",
            reply.body
        );
    }

    let (_, robot_now) = send(
        app,
        "GET",
        &format!("/api/v1/robot-instances/{}", id_of(&robot)),
        None,
    )
    .await;
    assert_eq!(
        robot_now["model_id"], amr_a["id"],
        "the refused swap left the robot alone"
    );
    let (_, unit_now) = send(
        app,
        "GET",
        &format!("/api/v1/payload-instances/{}", id_of(&unit)),
        None,
    )
    .await;
    assert_eq!(
        unit_now["payload_id"], tote_a["id"],
        "the refused swap left the unit alone"
    );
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

/// The generic seeds **actually open** the handover.
///
/// Without the seeds the premise of ADR-069 (run the simulation on generics, swap
/// in the real thing once it is decided) does not hold on screen. A swap works
/// **only within one kind**, so each kind needs one generic for any kind to have
/// a starting point.
#[tokio::test]
async fn the_generic_seeds_open_the_handover_for_every_kind() {
    let Some(Fixture { app, pool: _ }) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let app = &app;

    let (status, page) = send(
        app,
        "GET",
        "/api/v1/robot-models?filter[is_system]=true&page_size=100",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {page}");
    // Count **only the seed rows**. Other tests in this suite briefly turn the flag
    // on and off (`UPDATE ... SET is_system = true`, then back), so counting every
    // `is_system` row would mix in other rows depending on parallel timing. What
    // this pins is **what the seed migration planted**, not every flagged row.
    let rows: Vec<&Value> = page["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter(|r| {
            r["name"]
                .as_str()
                .is_some_and(|n| n.starts_with("Generic "))
        })
        .collect();
    let mut kinds: Vec<&str> = rows
        .iter()
        .map(|r| r["robot_kind"].as_str().expect("robot_kind"))
        .collect();
    kinds.sort_unstable();
    assert_eq!(
        kinds,
        [
            "agv",
            "amr",
            "cobot",
            "forklift",
            "humanoid",
            "manipulator",
            "quadruped"
        ],
        "one generic per kind, all seven robot kinds"
    );

    // One load slot: a model without a slot carries nothing, and a simulation that
    // cannot move payloads is no rehearsal of the site.
    for row in rows {
        assert_eq!(row["multi_load"], json!(false), "row = {row}");
        let cells = row["payload_slots"]["cells"].as_array().expect("cells");
        assert_eq!(cells.len(), 1, "one slot: {row}");
    }

    let (status, page) = send(
        app,
        "GET",
        "/api/v1/payloads?filter[is_system]=true&page_size=100",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {page}");
    // Count only the seed rows, for the same reason as the robot side.
    let rows: Vec<&Value> = page["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter(|r| {
            r["name"]
                .as_str()
                .is_some_and(|n| n.starts_with("Generic "))
        })
        .collect();
    let mut tracking: Vec<bool> = rows
        .iter()
        .map(|r| r["instance_tracking"].as_bool().expect("instance_tracking"))
        .collect();
    tracking.sort_unstable();
    assert_eq!(
        tracking,
        [false, true],
        "one tracked and one untracked: `instance_tracking` decides whether a swap is \
         possible, so with only one the other half could not even start"
    );

    // A seed cannot be deleted: without it the next simulation loses its starting point.
    let generic = &rows[0];
    let (status, body) = send(
        app,
        "DELETE",
        &format!("/api/v1/payloads/{}", id_of(generic)),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");
}

/// On the seeds the handover **runs to the end**: a unit made on a generic model
/// moves to a real model and never goes back to the generic one (ADR-069).
#[tokio::test]
async fn a_unit_started_on_a_generic_model_moves_to_a_real_one() {
    let Some(Fixture { app, pool: _ }) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let app = &app;

    let (status, page) = send(
        app,
        "GET",
        "/api/v1/robot-models?filter[is_system]=true&filter[robot_kind]=amr",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {page}");
    let generic = page["items"][0].clone();
    assert_eq!(generic["is_system"], json!(true), "seeded: {generic}");

    // The simulation starts on the generic model.
    let unit = create_robot(app, &id_of(&generic), "seed-handover").await;
    let unit_id = id_of(&unit);

    // The real model is decided: move to a real model of the same kind.
    let real = create_model(app, "seed-handover-real", "amr").await;
    let (status, moved) = send(
        app,
        "PUT",
        &format!("/api/v1/robot-instances/{unit_id}/model"),
        Some(json!({ "model_id": real["id"] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {moved}");
    assert_eq!(moved["model_id"], real["id"]);
    assert_eq!(moved["id"], json!(unit_id), "the instance keeps its id");
    assert_eq!(
        moved["type_swapped_from"]["id"], generic["id"],
        "where it came from is recorded: {moved}"
    );

    // No going back: generic means "not decided yet", not a state after the real
    // model is decided.
    let (status, body) = send(
        app,
        "PUT",
        &format!("/api/v1/robot-instances/{unit_id}/model"),
        Some(json!({ "model_id": generic["id"] })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");

    // Cleanup: keep the seeds, delete only what this test made.
    let (status, _) = send(
        app,
        "DELETE",
        &format!("/api/v1/robot-instances/{unit_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = send(
        app,
        "DELETE",
        &format!("/api/v1/robot-models/{}", id_of(&real)),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

/// A unit exists only for an instance-tracked type: the single create refuses a
/// type run by type only, as the batch does, and the plain update cannot move a
/// unit to another type behind the swap rules.
#[tokio::test]
async fn payload_unit_create_and_update_follow_the_type_rules() {
    let Some(Fixture { app, pool: _ }) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let app = &app;
    let tracked = create_payload(app, "rule-tote", true).await;
    let by_type_only = create_payload(app, "rule-box", false).await;

    let (status, body) = send(
        app,
        "POST",
        "/api/v1/payload-instances",
        Some(json!({ "payload_id": by_type_only["id"], "serial_number": common::name("rule-pl") })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");
    assert!(
        body.to_string().contains("not instance-tracked"),
        "names the rule: {body}"
    );

    let (status, unit) = send(
        app,
        "POST",
        "/api/v1/payload-instances",
        Some(json!({ "payload_id": tracked["id"], "serial_number": common::name("rule-pl") })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {unit}");
    let unit_id = id_of(&unit);

    // The plain update keeps the type; changing it goes through the swap.
    let (status, body) = send(
        app,
        "PUT",
        &format!("/api/v1/payload-instances/{unit_id}"),
        Some(json!({ "payload_id": by_type_only["id"], "serial_number": unit["serial_number"] })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");
    let (status, body) = send(
        app,
        "PUT",
        &format!("/api/v1/payload-instances/{unit_id}"),
        Some(
            json!({ "payload_id": tracked["id"], "serial_number": unit["serial_number"],
                     "usage_count": 3 }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {body}");
    assert_eq!(body["usage_count"], 3);

    let (status, _) = send(
        app,
        "DELETE",
        &format!("/api/v1/payload-instances/{unit_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    for payload in [&tracked, &by_type_only] {
        let (status, body) = send(
            app,
            "DELETE",
            &format!("/api/v1/payloads/{}", id_of(payload)),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::NO_CONTENT, "body = {body}");
    }
}
