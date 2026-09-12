//! 솔루션이 시뮬레이터를 소유한다 — ADR-070 결정 2 / TASK-180 S13 / 마이그레이션 0059.
//!
//! 지키는 규칙 셋:
//!
//! 1. **LIVE 프로파일은 시뮬레이터를 갖지 않는다** — 생성·수정 모두 409.
//! 2. **LIVE 로 바꾸면 서버가 비운다** — 두 필드를 먼저 지우라고 요구하지 않는다.
//! 3. **시뮬레이션 모드로 시작하려면 둘 다 있어야 한다** — 없으면 무엇이 빠졌는지 말한다.
//!
//! `TEST_DATABASE_URL` 이 없으면 건너뛴다(`crud.rs` 와 같은 게이트).
//!
//! ```bash
//! cargo test -p probe-solution-server --test solution_simulators
//! ```
// 통합 테스트 바이너리: `clippy.toml` 의 allow-*-in-tests 는 `#[test]` 함수에만 닿고
// 픽스처 헬퍼에는 닿지 않는다. 셋업에서의 panic 은 이 스위트의 실패 그 자체다.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use axum::http::StatusCode;
use serde_json::json;
use uuid::Uuid;

mod common;
use common::{Fixture, fixture, name, send};

/// 설치본 한 행 — 시드는 `common` 이 든다(다른 스위트도 같은 픽스처가 필요하다).
async fn seed_sw_instance(fx: &Fixture, label: &str) -> Uuid {
    common::seed_sw_instance(&fx.pool, label).await
}

/// 배경 한 장 + 발행된 버전 하나. 솔루션이 핀할 대상이다.
async fn seed_map(fx: &Fixture) -> Uuid {
    let map_id: Uuid = sqlx::query_scalar("INSERT INTO maps (name) VALUES ($1) RETURNING id")
        .bind(name("sim-owner-map"))
        .fetch_one(&fx.pool)
        .await
        .expect("seed map");
    common::seed_map_version(&fx.pool, map_id, 1).await;
    map_id
}

/// 생성 요청 본문 — 시뮬레이터 둘은 호출자가 채운다.
fn create_body(
    map_id: Uuid,
    profile: &str,
    order_sw: Option<Uuid>,
    robot_sw: Option<Uuid>,
) -> serde_json::Value {
    json!({
        "name": name("sim-owner"),
        "map_id": map_id,
        "environment_profile": profile,
        "sim_order_sw_instance_id": order_sw,
        "sim_robot_sw_instance_id": robot_sw,
    })
}

/// 규칙 1 — **LIVE 는 시뮬레이터를 갖지 않는다.**
///
/// 생성과 수정 양쪽에서 막는다. 라이브는 「플래그로 금지된 것」이 아니라 **그 경로가
/// 없는 상태**이므로, 값이 들어오는 문 두 개를 다 닫아야 뜻이 성립한다(ADR-070 결정 2).
#[tokio::test]
async fn a_live_solution_owns_no_simulators() {
    let Some(fx) = fixture().await else { return };
    let map_id = seed_map(&fx).await;
    let order_sw = seed_sw_instance(&fx, "ordersim").await;

    // ① 생성 — LIVE 인데 시뮬레이터를 실어 보내면 409.
    let (status, body) = send(
        &fx.app,
        "POST",
        "/api/v1/solutions",
        Some(create_body(map_id, "LIVE", Some(order_sw), None)),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");

    // ② 수정 — 먼저 LIVE 솔루션을 시뮬레이터 없이 만들고,
    let (status, live) = send(
        &fx.app,
        "POST",
        "/api/v1/solutions",
        Some(create_body(map_id, "LIVE", None, None)),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {live}");
    let live_id = live["id"].as_str().unwrap().to_owned();
    assert!(live["sim_order_sw_instance_id"].is_null(), "created empty");

    // 나중에 시뮬레이터를 붙이려 해도 같은 답이다.
    let (status, body) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{live_id}"),
        Some(json!({
            "name": "renamed",
            "sim_order_sw_instance_id": order_sw,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");

    cleanup(&fx, &live_id).await;
}

/// 규칙 2 — **LIVE 로 바꾸면 서버가 비운다.**
///
/// 거절이 아니라 정리인 이유: 운영자의 지시(「이제 라이브다」)에 모호함이 없다. 다른 필드
/// 둘을 먼저 지우게 만드는 것은 절차를 위한 절차다. 반대 방향(규칙 1)만 명시적이면 된다.
#[tokio::test]
async fn going_live_clears_the_simulators() {
    let Some(fx) = fixture().await else { return };
    let map_id = seed_map(&fx).await;
    let order_sw = seed_sw_instance(&fx, "ordersim").await;
    let robot_sw = seed_sw_instance(&fx, "robotsim").await;

    let (status, sol) = send(
        &fx.app,
        "POST",
        "/api/v1/solutions",
        Some(create_body(
            map_id,
            "SIMULATION",
            Some(order_sw),
            Some(robot_sw),
        )),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {sol}");
    let id = sol["id"].as_str().unwrap().to_owned();
    assert_eq!(sol["sim_order_sw_instance_id"], json!(order_sw));
    assert_eq!(sol["sim_robot_sw_instance_id"], json!(robot_sw));

    let (status, after) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{id}/environment-profile"),
        Some(json!({ "profile": "LIVE" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {after}");
    assert_eq!(after["environment_profile"], "LIVE");
    assert!(
        after["sim_order_sw_instance_id"].is_null(),
        "cleared: {after}"
    );
    assert!(
        after["sim_robot_sw_instance_id"].is_null(),
        "cleared: {after}"
    );

    cleanup(&fx, &id).await;
}

/// 규칙 3 — **시뮬레이션 시작 = 시뮬레이터 둘을 켜는 일**이므로, 지목이 없으면 켤 것이 없다.
///
/// 개념설계 §8.2 Step 5 의 괄호가 같은 말을 한다. 메시지가 **무엇이 빠졌는지** 말하는지도
/// 함께 본다 — 둘 중 하나만 빠졌는데 「둘 다 지정하세요」라고 하면 운영자가 두 번 고친다.
#[tokio::test]
async fn a_simulation_start_needs_both_simulators() {
    let Some(fx) = fixture().await else { return };
    let map_id = seed_map(&fx).await;
    let order_sw = seed_sw_instance(&fx, "ordersim").await;
    let robot_sw = seed_sw_instance(&fx, "robotsim").await;

    // ① 둘 다 없이 시작 → 거절 + 둘 다 이름이 불린다.
    let (status, sol) = send(
        &fx.app,
        "POST",
        "/api/v1/solutions",
        Some(create_body(map_id, "SIMULATION", None, None)),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {sol}");
    let id = sol["id"].as_str().unwrap().to_owned();

    let (status, body) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/start"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");
    let message = body.to_string();
    assert!(message.contains("오더 시뮬레이터"), "names both: {message}");
    assert!(message.contains("로봇 시뮬레이터"), "names both: {message}");

    // ② 하나만 채우면 **빠진 쪽만** 불린다.
    let (status, body) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{id}"),
        Some(json!({ "name": "half", "sim_order_sw_instance_id": order_sw })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {body}");

    let (status, body) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/start"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");
    let message = body.to_string();
    assert!(
        !message.contains("오더 시뮬레이터"),
        "only the missing one: {message}"
    );
    assert!(
        message.contains("로봇 시뮬레이터"),
        "only the missing one: {message}"
    );

    // ③ 둘 다 채우면 이 검사를 지난다. 이후 단계(커미셔닝 · 시나리오 push)는 실 Fleet ·
    //    order-sim 이 있어야 하므로, 여기서는 **시뮬레이터 부재가 더는 거절 사유가 아님**만
    //    확인한다 — 같은 422 가 다시 오면 규칙 3 이 통과 경로를 막고 있다는 뜻이다.
    let (status, body) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{id}"),
        Some(json!({
            "name": "both",
            "sim_order_sw_instance_id": order_sw,
            "sim_robot_sw_instance_id": robot_sw,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {body}");

    let (status, body) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/start"),
        None,
    )
    .await;
    let message = body.to_string();
    assert!(
        !message.contains("시뮬레이터"),
        "simulator absence is no longer the refusal ({status}): {message}"
    );

    cleanup(&fx, &id).await;
}

/// 복제는 시뮬레이터를 물려받지 않는다 (ADR-070 · ADR-043 — 시뮬레이터 하나는 솔루션
/// 하나에 붙는다). 물려받으면 사본이 **이미 임자 있는 소프트웨어**를 지목한 채 시작
/// 준비가 된 것처럼 보인다.
#[tokio::test]
async fn a_clone_does_not_inherit_the_simulators() {
    let Some(fx) = fixture().await else { return };
    let map_id = seed_map(&fx).await;
    let order_sw = seed_sw_instance(&fx, "ordersim").await;
    let robot_sw = seed_sw_instance(&fx, "robotsim").await;

    let (status, sol) = send(
        &fx.app,
        "POST",
        "/api/v1/solutions",
        Some(create_body(
            map_id,
            "SIMULATION",
            Some(order_sw),
            Some(robot_sw),
        )),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {sol}");
    let id = sol["id"].as_str().unwrap().to_owned();

    let (status, copy) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/clone"),
        Some(json!({ "name": name("copy") })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {copy}");
    let copy_id = copy["id"].as_str().unwrap().to_owned();
    assert!(
        copy["sim_order_sw_instance_id"].is_null(),
        "not inherited: {copy}"
    );
    assert!(
        copy["sim_robot_sw_instance_id"].is_null(),
        "not inherited: {copy}"
    );

    cleanup(&fx, &copy_id).await;
    cleanup(&fx, &id).await;
}

/// 솔루션 행만 지운다. 심어 둔 설치본·배경은 다른 스위트와 같은 정책으로 남긴다
/// (테스트 DB 는 스위트마다 새 이름을 쓴다).
async fn cleanup(fx: &Fixture, id: &str) {
    sqlx::query("DELETE FROM solutions WHERE id = $1")
        .bind(Uuid::parse_str(id).unwrap())
        .execute(&fx.pool)
        .await
        .expect("cleanup solution");
}
