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

/// 범용 시드가 인계 축을 **실제로 연다** (0060, HC-2026-09-12-001 Master 결정).
///
/// 0057 은 표식만 세우고 행은 비워 두었다. 시드가 없으면 ADR-069 의 전제
/// (「범용으로 시뮬을 돌리고, 실물이 정해지면 교체한다」)가 화면에서 성립하지 않는다 —
/// 교체는 **같은 종류 안에서만** 되므로, 종류마다 범용이 하나씩 있어야 어느 종류로
/// 시작하든 출발점이 있다.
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
    // **시드 행만** 센다. 이 스위트의 다른 테스트가 표식을 잠시 켰다 끄므로
    // (`UPDATE ... SET is_system = true` → 되돌림), `is_system` 전체를 세면 병렬
    // 실행 타이밍에 따라 남의 행이 섞인다 — 여기서 고정하려는 것은 **0060 이 심은
    // 것**이지 표식이 켜진 모든 행이 아니다.
    let rows: Vec<&Value> = page["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter(|r| r["name"].as_str().is_some_and(|n| n.starts_with("범용 ")))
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
        "one generic per kind, all seven (0056 종류)"
    );

    // 적재 자리 한 칸 — 자리 없는 모델은 아무것도 못 싣고, 운반물을 못 옮기는
    // 시뮬레이션은 현장의 예행이 아니다.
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
    // 로봇 쪽과 같은 이유로 시드 행만 센다.
    let rows: Vec<&Value> = page["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter(|r| r["name"].as_str().is_some_and(|n| n.starts_with("범용 ")))
        .collect();
    let mut tracking: Vec<bool> = rows
        .iter()
        .map(|r| r["instance_tracking"].as_bool().expect("instance_tracking"))
        .collect();
    tracking.sort_unstable();
    assert_eq!(
        tracking,
        [false, true],
        "추적 · 비추적 하나씩 — `instance_tracking` 이 교체 가능 여부를 가르므로 \
         한쪽만 있으면 나머지 절반이 시작조차 못 한다"
    );

    // 시드는 지워지지 않는다 — 지워지면 다음 시뮬레이션이 출발점을 잃는다.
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

/// 시드 위에서 인계가 **끝까지 돈다**: 범용 모델로 만든 개체가 실물 모델로 옮겨 가고,
/// 그 뒤로는 범용으로 되돌아가지 않는다 (ADR-069 결정 4).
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

    // 시뮬레이션은 범용 위에서 시작한다.
    let unit = create_robot(app, &id_of(&generic), "seed-handover").await;
    let unit_id = id_of(&unit);

    // 실물이 정해졌다 — 같은 종류의 실제 모델로 옮긴다.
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
    assert_eq!(moved["id"], json!(unit_id), "개체 id 는 그대로다");
    assert_eq!(
        moved["type_swapped_from"]["id"], generic["id"],
        "어디서 왔는지 남는다: {moved}"
    );

    // 되돌아가지 않는다 — 범용은 「아직 안 정해짐」이고 실물이 정해진 뒤의 상태가 아니다.
    let (status, body) = send(
        app,
        "PUT",
        &format!("/api/v1/robot-instances/{unit_id}/model"),
        Some(json!({ "model_id": generic["id"] })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");

    // 정리 — 시드는 남기고 이 테스트가 만든 것만 지운다.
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
