//! 삭제 계약 — TASK-188 S1.
//!
//! 원장 행의 삭제는 **막힐 때 이유와 수를 말한다**(설비 타입이 선례 · `equipment_types.rs`):
//!
//! 1. **로봇 모델** — 개체가 있으면 409(개체 수) · 솔루션 로봇 배정이 가리키면 409(솔루션 수).
//!    배정은 JSON 이라 FK 가 없고, 이 검사가 없으면 로스터 밑의 모델이 조용히 사라진다.
//! 2. **운반물 타입** — 개체가 있으면 409(개체 수). FK 의 일반 422 가 아니다.
//! 3. **배경** — 목록 행이 `solution_count` 를 들고(뷰 `maps_rows` · 0069), 삭제가 버전 폴더
//!    (`<root>/maps/<map_id>`)를 함께 치운다.
//!
//! `TEST_DATABASE_URL` 이 없으면 건너뛴다.
//!
//! ```bash
//! cargo test -p probe-solution-server --test delete_contracts
//! ```
#![allow(clippy::expect_used, clippy::unwrap_used)]

use axum::Router;
use axum::http::StatusCode;
use serde_json::{Value, json};

mod common;
use common::{fixture, name};

async fn send(app: &Router, method: &str, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
    let reply = common::admin_request(app, method, uri, body, None).await;
    (reply.status, reply.body)
}

async fn create(app: &Router, uri: &str, body: Value) -> String {
    let (status, row) = send(app, "POST", uri, Some(body)).await;
    assert_eq!(status, StatusCode::CREATED, "{uri}: {row}");
    row["id"].as_str().expect("id").to_owned()
}

async fn delete(app: &Router, uri: &str) -> (StatusCode, Value) {
    send(app, "DELETE", uri, None).await
}

/// 규칙 1 — 로봇 모델은 개체가 있으면, 그리고 솔루션 배정이 가리키면 지워지지 않는다.
#[tokio::test]
async fn a_robot_model_in_use_refuses_deletion_and_names_what_holds_it() {
    let Some(fx) = fixture().await else { return };
    let app = &fx.app;
    let model = create(
        app,
        "/api/v1/robot-models",
        json!({ "name": name("del-model"), "robot_kind": "amr" }),
    )
    .await;
    let robot = create(
        app,
        "/api/v1/robot-instances",
        json!({ "model_id": model, "serial_number": name("del-robot") }),
    )
    .await;

    // ① 개체가 든다 → 409 + 수.
    let (status, body) = delete(app, &format!("/api/v1/robot-models/{model}")).await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");
    assert!(
        body.to_string().contains("1 robot instance"),
        "names the count: {body}"
    );

    // ② 솔루션 배정이 가리킨다 → 개체를 지운 뒤에도 409 + 솔루션 수.
    let map = create(app, "/api/v1/maps", json!({ "name": name("del-map") })).await;
    let solution = create(
        app,
        "/api/v1/solutions",
        json!({
            "name": name("del-sol"),
            "map_id": map,
            "robot_assignments": [{ "model_id": model, "instances": [robot] }]
        }),
    )
    .await;
    let (status, _) = delete(app, &format!("/api/v1/robot-instances/{robot}")).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "the instance itself goes");
    let (status, body) = delete(app, &format!("/api/v1/robot-models/{model}")).await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");
    assert!(
        body.to_string().contains("1 solution"),
        "names the solution count: {body}"
    );

    // ③ 가리키는 것이 없어지면 지워진다.
    let (status, _) = delete(app, &format!("/api/v1/solutions/{solution}")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, body) = delete(app, &format!("/api/v1/robot-models/{model}")).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "body = {body}");
    let (status, _) = delete(app, &format!("/api/v1/maps/{map}")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

/// 규칙 2 — 운반물 타입은 개체가 있으면 409 + 수.
#[tokio::test]
async fn a_payload_type_in_use_refuses_deletion_with_the_count() {
    let Some(fx) = fixture().await else { return };
    let app = &fx.app;
    let payload = create(
        app,
        "/api/v1/payloads",
        json!({ "name": name("del-payload"), "instance_tracking": true }),
    )
    .await;
    let instance = create(
        app,
        "/api/v1/payload-instances",
        json!({ "payload_id": payload, "serial_number": name("del-tote") }),
    )
    .await;

    let (status, body) = delete(app, &format!("/api/v1/payloads/{payload}")).await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");
    assert!(
        body.to_string().contains("1 payload instance"),
        "names the count, not a bare FK error: {body}"
    );

    let (status, _) = delete(app, &format!("/api/v1/payload-instances/{instance}")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, body) = delete(app, &format!("/api/v1/payloads/{payload}")).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "body = {body}");
}

/// 규칙 3 — 배경 행은 참조 솔루션 수를 들고, 삭제가 버전 폴더를 치운다.
#[tokio::test]
async fn a_background_row_counts_its_solutions_and_its_delete_reclaims_the_folder() {
    let Some(fx) = fixture().await else { return };
    let app = &fx.app;
    let map = create(app, "/api/v1/maps", json!({ "name": name("del-bg") })).await;

    // 버전 폴더 흉내 — `map_versions::version_dir` 과 같은 자리.
    let folder = common::map_storage_root().join("maps").join(&map);
    let hash_dir = folder.join("hash-a");
    std::fs::create_dir_all(&hash_dir).expect("mkdir");
    std::fs::write(hash_dir.join("tiles.bin"), b"x").expect("write");

    let (status, row) = send(app, "GET", &format!("/api/v1/maps/{map}"), None).await;
    assert_eq!(status, StatusCode::OK, "body = {row}");
    assert_eq!(
        row["solution_count"],
        json!(0),
        "nothing pins it yet: {row}"
    );

    let solution = create(
        app,
        "/api/v1/solutions",
        json!({ "name": name("del-bg-sol"), "map_id": map }),
    )
    .await;
    let (_, row) = send(app, "GET", &format!("/api/v1/maps/{map}"), None).await;
    assert_eq!(
        row["solution_count"],
        json!(1),
        "the row says who pins it: {row}"
    );
    let (_, list) = send(
        app,
        "GET",
        &format!(
            "/api/v1/maps?page_size=5&filter[name]={}",
            row["name"].as_str().unwrap()
        ),
        None,
    )
    .await;
    let listed = list["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|m| m["id"] == json!(map))
        .expect("the map is listed");
    assert_eq!(
        listed["solution_count"],
        json!(1),
        "the list row too: {list}"
    );

    // 핀이 남아 있으면 409 — 폴더도 그대로다.
    let (status, body) = delete(app, &format!("/api/v1/maps/{map}")).await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");
    assert!(
        hash_dir.join("tiles.bin").exists(),
        "a refused delete touches nothing"
    );

    let (status, _) = delete(app, &format!("/api/v1/solutions/{solution}")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, body) = delete(app, &format!("/api/v1/maps/{map}")).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "body = {body}");
    assert!(!folder.exists(), "the background's version folder is gone");
}
