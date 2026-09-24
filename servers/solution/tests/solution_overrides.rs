//! Operational overrides (ADR-068).
//!
//! `enabled` is the only property that changes in real time on a live solution,
//! and it lives in two layers: the **design value** (overlay, frozen into the
//! world pack at promotion) and the **operational override** (attached to the
//! live solution, applied at once). The five rules this suite guards:
//!
//! 1. **Live only**: a draft's `enabled` is changed in the editor. Overrides are
//!    an operating surface.
//! 2. **Manager and above**: turning things off and on is operating.
//! 3. **Deleting restores the design value**: there is no separate "revert"; no
//!    row means the design value.
//! 4. **Carried across a re-promotion**: if the repair is not done, the object
//!    stays off in the new design too.
//! 5. **Promotion drops rows whose object is gone**: a "disabled" on an object
//!    missing from the new layout points at nothing, so it is not carried, and
//!    the promotion record keeps what was off and why (robots are the exception,
//!    since they are not layout objects).
//!
//! Skips without `TEST_DATABASE_URL` (the same gate as `crud.rs`).
//!
//! ```bash
//! cargo test -p probe-solution-server --test solution_overrides
//! ```
// Integration-test binary: a panic in a fixture helper *is* this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use axum::http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

mod common;
use common::{Fixture, Opts, fixture, name, request, role_token, send};

/// One background, one published version, and a draft solution on it.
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

/// Promotes past the gate to live. Overrides stand only on a live solution, so every test needs it.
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

/// Rules 1 and 3: **live only, and deleting restores the design value.**
///
/// A refusal on a draft must say **where the value is changed instead**: "not
/// allowed" alone does not tell the user to go to the editor.
#[tokio::test]
async fn overrides_are_a_live_surface_and_deleting_one_restores_the_design() {
    let Some(fx) = fixture().await else { return };
    let (_, id) = seed_solution(&fx, "ovr-live").await;
    let node = Uuid::new_v4().to_string();

    // 1. Not on a draft; the reason points to the editor.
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

    // 2. Stands on a live solution. The reason is optional; the server fills in who
    //    and when.
    let (status, row) = send(
        &fx.app,
        "PUT",
        &uri(&id, "node", &node),
        Some(json!({ "enabled": false, "reason": "  conveyor under repair  " })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {row}");
    assert_eq!(row["enabled"], json!(false));
    assert_eq!(
        row["reason"],
        json!("conveyor under repair"),
        "reason is trimmed: {row}"
    );
    assert!(row["changed_by_name"].is_string(), "names who: {row}");

    // 3. One in the list, which is where "what is off now" is read.
    let (status, list) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/solutions/{id}/overrides"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {list}");
    assert_eq!(list.as_array().expect("array").len(), 1, "list = {list}");

    // 4. Writing the same target again replaces it: no second row (an object has one
    // current value).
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

    // 5. Deleting **removes the row**; that is the only way back to the design value.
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

    // 6. Deleting what is already deleted is **the requested state as is**: 204.
    let (status, _) = send(&fx.app, "DELETE", &uri(&id, "node", &node), None).await;
    assert_eq!(
        status,
        StatusCode::NO_CONTENT,
        "clearing what is clear is idempotent"
    );
}

/// Rule 2: **Manager and above.** An Operator cannot turn an object off.
///
/// The refusal must name **what was attempted**: naming only "solution operation"
/// would not explain why the switch on the map does not respond.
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

    // Reading is open to every role: everyone needs to know what is off.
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

    // A Manager writes.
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

/// A kind outside the vocabulary is refused, naming **what was sent and the six kinds**.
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

/// Replaces a draft's whole overlay: the objects the overrides point at.
async fn put_overlay(fx: &Fixture, id: &str, data: Value) {
    let (status, body) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/solutions/{id}/overlay"),
        Some(json!({ "data": data })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "overlay: {body}");
}

/// Turns one object off on a live solution, with a reason.
async fn turn_off(fx: &Fixture, id: &str, kind: &str, object_id: &str, reason: &str) {
    let (status, body) = send(
        &fx.app,
        "PUT",
        &uri(id, kind, object_id),
        Some(json!({ "enabled": false, "reason": reason })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{kind}/{object_id}: {body}");
}

/// The list as `(kind, object_id, reason)`, sorted for comparison.
async fn overrides_of(fx: &Fixture, id: &str) -> (Vec<(String, String, String)>, Value) {
    let (_, list) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/solutions/{id}/overrides"),
        None,
    )
    .await;
    let mut rows: Vec<(String, String, String)> = list
        .as_array()
        .expect("array")
        .iter()
        .map(|r| {
            (
                r["kind"].as_str().unwrap().to_owned(),
                r["object_id"].as_str().unwrap().to_owned(),
                r["reason"].as_str().unwrap_or_default().to_owned(),
            )
        })
        .collect();
    rows.sort();
    (rows, list)
}

/// Rule 4: **carried across a re-promotion.**
///
/// If the repair is not done, the object stays off in the new design too. And the
/// rows **move**: left behind on the archived side they would form a second "off
/// now" list nobody can touch.
#[tokio::test]
async fn overrides_follow_the_site_across_a_re_promotion() {
    let Some(fx) = fixture().await else { return };
    let (_, first) = seed_solution(&fx, "ovr-carry").await;
    // Layout: two nodes and one link, the objects the overrides point at.
    let node =
        |id: &str, x: f64| json!({ "id": id, "position": { "x": x, "y": 1.0, "theta": 0.0 } });
    put_overlay(
        &fx,
        &first,
        json!({
            "zones": [],
            "nodes": [node("N-keep", 1.0), node("N-gone", 2.0)],
            "links": [{ "id": "L-1", "from": "N-keep", "to": "N-gone" }]
        }),
    )
    .await;
    promote(&fx, &first).await;

    turn_off(&fx, &first, "node", "N-keep", "repair").await;
    turn_off(&fx, &first, "node", "N-gone", "floor repair").await;
    turn_off(&fx, &first, "robot", "SN-T1", "battery swap").await;

    // The next live on the same background is a clone. The clone copies the
    // overlay as is, so object ids survive; N-gone is removed in that draft (with its
    // link). The live layout is frozen, so the only moment an object disappears is
    // when this draft is promoted.
    let (status, copy) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{first}/clone"),
        Some(json!({ "name": name("ovr-carry-2") })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {copy}");
    let second = copy["id"].as_str().expect("id").to_owned();
    put_overlay(
        &fx,
        &second,
        json!({ "zones": [], "nodes": [node("N-keep", 1.0)], "links": [] }),
    )
    .await;
    promote(&fx, &second).await;

    // The new live holds them, reasons included: the node whose object remains,
    // and the robot, which is not a layout object. The removed node's row does not
    // follow (rule 5).
    let (carried, list) = overrides_of(&fx, &second).await;
    assert_eq!(
        carried,
        vec![
            ("node".to_owned(), "N-keep".to_owned(), "repair".to_owned()),
            (
                "robot".to_owned(),
                "SN-T1".to_owned(),
                "battery swap".to_owned()
            ),
        ],
        "kept what still points at something, the why included: {list}"
    );

    // The archived side is **empty**: there are never two lists.
    let (old_rows, old) = overrides_of(&fx, &first).await;
    assert!(old_rows.is_empty(), "moved, not copied: {old}");

    // The promotion record says how many were carried, so "why is that equipment
    // still off" is answered in the history tab.
    let (status, history) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/solutions/{second}/history"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {history}");
    let promote_detail = history
        .as_array()
        .expect("history rows")
        .iter()
        .find(|e| e["action"] == json!("solution.promote"))
        .map_or(Value::Null, |e| e["detail"].clone());
    assert_eq!(
        promote_detail["overrides_carried"],
        json!(2),
        "the promotion record counts them: {history}"
    );
    // What was dropped is recorded too, answering "where did the disable I set
    // go".
    assert_eq!(
        promote_detail["overrides_dropped"],
        json!([{ "kind": "node", "object_id": "N-gone", "reason": "floor repair" }]),
        "the promotion record names what it dropped, reason included: {history}"
    );
}
