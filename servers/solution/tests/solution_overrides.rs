//! 운영 오버라이드 — ADR-068 / TASK-179 S0 / 마이그레이션 0064.
//!
//! `enabled` 는 라이브에서 유일하게 실시간으로 바뀌는 속성이고, 두 층으로 산다:
//! **설계값**(오버레이 → 승격 시 월드팩에 동결)과 **운영 오버라이드**(라이브 솔루션에
//! 붙고 즉시 적용). 이 스위트가 지키는 규칙 넷:
//!
//! 1. **라이브만** — 초안의 `enabled` 는 편집기가 바꾼다. 오버라이드는 운영 표면이다.
//! 2. **매니저 이상** — 끄고 켜는 것은 운영 행위다(결정 5ⓑ).
//! 3. **지우면 설계값으로 돌아간다** — 「되돌리기」가 따로 있는 것이 아니라 행이 없으면 설계값이다.
//! 4. **재승격을 넘어 따라간다** — 수리가 끝나지 않았으면 새 설계에서도 끊긴 채다(결정 5ⓐ).
//!
//! `TEST_DATABASE_URL` 이 없으면 건너뛴다(`crud.rs` 와 같은 게이트).
//!
//! ```bash
//! cargo test -p probe-solution-server --test solution_overrides
//! ```
// 통합 테스트 바이너리 — 픽스처 헬퍼의 panic 은 이 스위트의 실패 그 자체다.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use axum::http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

mod common;
use common::{Fixture, Opts, fixture, name, request, role_token, send};

/// 배경 한 장 + 발행 버전 하나 + 그 위의 솔루션 하나(초안).
async fn seed_solution(fx: &Fixture, label: &str) -> (Uuid, String) {
    let map_id: Uuid = sqlx::query_scalar("INSERT INTO maps (name) VALUES ($1) RETURNING id")
        .bind(name(label))
        .fetch_one(&fx.pool)
        .await
        .expect("seed map");
    common::seed_map_version(&fx.pool, map_id, 1).await;
    let (status, sol) = send(
        &fx.app,
        "POST",
        "/api/v1/solutions",
        Some(json!({ "name": name(label), "map_id": map_id })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {sol}");
    (map_id, sol["id"].as_str().expect("id").to_owned())
}

/// 게이트를 지나 라이브로. 오버라이드는 라이브에서만 서므로 모든 테스트의 전제다.
async fn promote(fx: &Fixture, id: &str) {
    let (status, body) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/promote"),
        Some(json!({ "force_approved": true, "force_reason": "override suite" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "promote: {body}");
    assert_eq!(body["promoted"], json!(true), "promote: {body}");
}

fn uri(id: &str, kind: &str, object_id: &str) -> String {
    format!("/api/v1/solutions/{id}/overrides/{kind}/{object_id}")
}

/// 규칙 1 · 3 — **라이브만 들고, 지우면 설계값으로 돌아간다.**
///
/// 초안에서 거절될 때 **어디서 바꾸는지**를 함께 말해야 한다: 「안 됩니다」만으로는
/// 편집기로 가야 한다는 것을 알 수 없다.
#[tokio::test]
async fn overrides_are_a_live_surface_and_deleting_one_restores_the_design() {
    let Some(fx) = fixture().await else { return };
    let (_, id) = seed_solution(&fx, "ovr-live").await;
    let node = Uuid::new_v4().to_string();

    // ① 초안에는 서지 않는다 — 사유가 편집기를 가리킨다.
    let (status, body) = send(
        &fx.app,
        "PUT",
        &uri(&id, "node", &node),
        Some(json!({ "enabled": false })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");
    assert!(
        body.to_string().contains("layout editor"),
        "says where the value is changed instead: {body}"
    );

    promote(&fx, &id).await;

    // ② 라이브에서는 선다. 사유는 선택이고, 누가 언제인지는 서버가 채운다.
    let (status, row) = send(
        &fx.app,
        "PUT",
        &uri(&id, "node", &node),
        Some(json!({ "enabled": false, "reason": "  컨베이어 수리 중  " })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {row}");
    assert_eq!(row["enabled"], json!(false));
    assert_eq!(
        row["reason"],
        json!("컨베이어 수리 중"),
        "reason is trimmed: {row}"
    );
    assert!(row["changed_by_name"].is_string(), "names who: {row}");

    // ③ 목록에 하나. 「지금 꺼진 것」이 읽는 자리다.
    let (status, list) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/solutions/{id}/overrides"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {list}");
    assert_eq!(list.as_array().expect("array").len(), 1, "list = {list}");

    // ④ 같은 대상에 다시 쓰면 덮는다 — 행이 둘이 되지 않는다(같은 객체의 지금 값은 하나다).
    let (status, row) = send(
        &fx.app,
        "PUT",
        &uri(&id, "node", &node),
        Some(json!({ "enabled": true })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {row}");
    assert_eq!(row["enabled"], json!(true));
    assert_eq!(
        row["reason"],
        json!(null),
        "a value without a reason clears it"
    );
    let (_, list) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/solutions/{id}/overrides"),
        None,
    )
    .await;
    assert_eq!(
        list.as_array().expect("array").len(),
        1,
        "replaced, not added"
    );

    // ⑤ 지우면 **행이 사라진다** — 설계값으로 돌아가는 길이 그것 하나다.
    let (status, _) = send(&fx.app, "DELETE", &uri(&id, "node", &node), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, list) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/solutions/{id}/overrides"),
        None,
    )
    .await;
    assert!(
        list.as_array().expect("array").is_empty(),
        "back to the design: {list}"
    );

    // ⑥ 이미 지운 것을 또 지우는 것은 **요청한 상태 그대로**다 — 204.
    let (status, _) = send(&fx.app, "DELETE", &uri(&id, "node", &node), None).await;
    assert_eq!(
        status,
        StatusCode::NO_CONTENT,
        "clearing what is clear is idempotent"
    );
}

/// 규칙 2 — **매니저 이상.** 오퍼레이터는 라이브를 돌릴 수는 있어도 객체를 끄지 못한다.
///
/// 거절 문구가 **무엇을 하려다 막혔는지**를 말해야 한다 — 「솔루션 운영」이라고만 하면
/// 맵의 스위치가 왜 안 눌리는지 알 수 없다.
#[tokio::test]
async fn turning_things_off_needs_a_manager() {
    let Some(fx) = fixture().await else { return };
    let (_, id) = seed_solution(&fx, "ovr-rbac").await;
    promote(&fx, &id).await;
    let link = Uuid::new_v4().to_string();

    let operator = role_token(&fx, "ovr-op", "Operator").await;
    let reply = request(
        &fx.app,
        "PUT",
        &uri(&id, "link", &link),
        Some(json!({ "enabled": false })),
        Opts {
            token: Some(&operator),
            ..Opts::default()
        },
    )
    .await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN, "body = {}", reply.body);
    assert!(
        reply.body.to_string().contains("Manager"),
        "names the rung: {}",
        reply.body
    );

    // 읽기는 전 역할이다 — 무엇이 꺼져 있는지는 모두가 알아야 한다.
    let reply = request(
        &fx.app,
        "GET",
        &format!("/api/v1/solutions/{id}/overrides"),
        None,
        Opts {
            token: Some(&operator),
            ..Opts::default()
        },
    )
    .await;
    assert_eq!(
        reply.status,
        StatusCode::OK,
        "reading is open: {}",
        reply.body
    );

    // 매니저는 쓴다.
    let manager = role_token(&fx, "ovr-mgr", "Manager").await;
    let reply = request(
        &fx.app,
        "PUT",
        &uri(&id, "link", &link),
        Some(json!({ "enabled": false })),
        Opts {
            token: Some(&manager),
            ..Opts::default()
        },
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "body = {}", reply.body);
}

/// 어휘 밖의 종류는 **무엇을 보냈는지와 여섯이 무엇인지**를 함께 말하며 거절한다.
#[tokio::test]
async fn an_unknown_kind_names_the_six() {
    let Some(fx) = fixture().await else { return };
    let (_, id) = seed_solution(&fx, "ovr-kind").await;
    promote(&fx, &id).await;

    let (status, body) = send(
        &fx.app,
        "PUT",
        &uri(&id, "aisle", "whatever"),
        Some(json!({ "enabled": false })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");
    let message = body.to_string();
    assert!(message.contains("aisle"), "names what was sent: {message}");
    for kind in ["zone", "node", "link", "port", "equipment", "robot"] {
        assert!(message.contains(kind), "lists {kind}: {message}");
    }
}

/// 규칙 4 — **재승격을 넘어 따라간다** (결정 5ⓐ).
///
/// 수리가 끝나지 않았으면 새 설계에서도 끊긴 채다. 그리고 **옮겨 간다** — 보관된 쪽에
/// 남으면 손댈 수 없는 「지금 꺼진 것」 목록이 하나 더 생긴다.
#[tokio::test]
async fn overrides_follow_the_site_across_a_re_promotion() {
    let Some(fx) = fixture().await else { return };
    let (_, first) = seed_solution(&fx, "ovr-carry").await;
    promote(&fx, &first).await;

    let equipment = Uuid::new_v4().to_string();
    let (status, _) = send(
        &fx.app,
        "PUT",
        &uri(&first, "equipment", &equipment),
        Some(json!({ "enabled": false, "reason": "수리 중" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // 같은 배경의 다음 라이브 = 복제본. 오버레이를 그대로 복사하므로 객체 id 가 산다.
    let (status, copy) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{first}/clone"),
        Some(json!({ "name": name("ovr-carry-2") })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {copy}");
    let second = copy["id"].as_str().expect("id").to_owned();
    promote(&fx, &second).await;

    // 새 라이브가 들고 있다 — 사유까지.
    let (_, list) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/solutions/{second}/overrides"),
        None,
    )
    .await;
    let rows = list.as_array().expect("array");
    assert_eq!(rows.len(), 1, "carried across: {list}");
    assert_eq!(rows[0]["object_id"], json!(equipment));
    assert_eq!(
        rows[0]["reason"],
        json!("수리 중"),
        "the why comes too: {list}"
    );

    // 보관된 쪽은 **비어 있다** — 목록이 둘이 되지 않는다.
    let (_, old) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/solutions/{first}/overrides"),
        None,
    )
    .await;
    assert!(
        old.as_array().expect("array").is_empty(),
        "moved, not copied: {old}"
    );

    // 승격 기록이 몇 건이 따라왔는지 말한다 — 「왜 저 설비가 아직 꺼져 있지」의 답이
    // 이력 탭에 있다.
    let (status, history) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/solutions/{second}/history"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {history}");
    let carried = history
        .as_array()
        .expect("history rows")
        .iter()
        .find(|e| e["action"] == json!("solution.promote"))
        .and_then(|e| e["detail"].get("overrides_carried").cloned())
        .unwrap_or(Value::Null);
    assert_eq!(
        carried,
        json!(1),
        "the promotion record counts them: {history}"
    );
}
