//! Operational overrides (ADR-068).
//!
//! `enabled` is the only property that changes in real time on a live solution,
//! and it lives in two layers: the **design value** (overlay, frozen into the
//! world pack at promotion) and the **operational override** (attached to the
//! live solution, applied at once). The six rules this suite guards:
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
//! 6. **A change the fleet missed is shown and sent again** until the fleet
//!    answers.
//! 7. **Sent only while the fleet has taken the start** (ADR-084): a running
//!    solution whose start has not finished is refused `fleet_not_ready`; a
//!    stopped one keeps the write for its next start and sends nothing; the start
//!    opens a session before its `InitFleet`, every send carries it, and a send
//!    the fleet refuses as stale is not delivery.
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
use common::{Fixture, Opts, name, request, role_token, scratch_fixture, send};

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
///
/// The promotion needs a main fleet install (ADR-082); the live solution is then left with
/// none, the shape of one promoted before that rule, so these tests run it with nowhere to send
/// unless they give it a stand-in ([`live_on_stand_in`]).
async fn promote(fx: &Fixture, id: &str) {
    common::make_assemblable(&fx.pool, id).await;
    common::ensure_live_fleet(&fx.pool, id).await;
    let (status, body) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/promote"),
        Some(json!({ "force_approved": true, "force_reason": "override suite" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "promote: {body}");
    assert_eq!(body["promoted"], json!(true), "promote: {body}");
    sqlx::query("UPDATE solutions SET fleet_sw_instance_id = NULL WHERE id = $1::uuid")
        .bind(id)
        .execute(&fx.pool)
        .await
        .expect("nowhere to send");
}

fn uri(id: &str, kind: &str, object_id: &str) -> String {
    format!("/api/v1/solutions/{id}/overrides/{kind}/{object_id}")
}

/// Marks a live solution running with no fleet configured: there is nowhere to
/// send, so its overrides are taken and its next start carries them.
async fn run_without_fleet(fx: &Fixture, id: &str) {
    sqlx::query("UPDATE solutions SET state = 'Running(Live)' WHERE id = $1::uuid")
        .bind(id)
        .execute(&fx.pool)
        .await
        .expect("running");
}

/// Asserts a write was refused because the fleet has not taken the start.
fn assert_not_ready(status: StatusCode, body: &Value) {
    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");
    assert_eq!(
        body["reason_code"],
        json!("fleet_not_ready"),
        "body = {body}"
    );
}

/// Asserts a write to a stopped solution was taken: kept for the next start, the row
/// written as asked.
fn assert_kept(status: StatusCode, body: &Value) {
    assert_eq!(
        status,
        StatusCode::OK,
        "a stopped solution keeps the write: {body}"
    );
    assert_eq!(body["enabled"], json!(false), "body = {body}");
}

/// Rules 1 and 3: **live only, and deleting restores the design value.**
///
/// A refusal on a draft must say **where the value is changed instead**: "not
/// allowed" alone does not tell the user to go to the editor.
#[tokio::test]
async fn overrides_are_a_live_surface_and_deleting_one_restores_the_design() {
    let Some((fx, _db)) = scratch_fixture().await else {
        return;
    };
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

    // A live solution that is not running keeps the change for its next start
    // (rule 7): it is not sent, as its fleet may serve another solution now.
    let (status, body) = send(
        &fx.app,
        "PUT",
        &uri(&id, "node", &node),
        Some(json!({ "enabled": false })),
    )
    .await;
    assert_kept(status, &body);
    run_without_fleet(&fx, &id).await;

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
    let Some((fx, _db)) = scratch_fixture().await else {
        return;
    };
    let (_, id) = seed_solution(&fx, "ovr-rbac").await;
    promote(&fx, &id).await;
    run_without_fleet(&fx, &id).await;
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
    let Some((fx, _db)) = scratch_fixture().await else {
        return;
    };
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

/// A robot is turned off by its instance id, in whatever letters it was sent,
/// and stays off through a serial correction. Anything that names no robot is
/// refused: it would be stored and then turn nothing off.
#[tokio::test]
async fn a_robots_override_names_it_by_id() {
    let Some((fx, _db)) = scratch_fixture().await else {
        return;
    };
    let (_, id) = seed_solution(&fx, "ovr-robot").await;
    promote(&fx, &id).await;
    run_without_fleet(&fx, &id).await;
    let (model_id, robot, serial) = seed_robot(&fx, "SN-OLD").await;

    for stranger in [serial.clone(), Uuid::new_v4().to_string()] {
        let (status, body) = send(
            &fx.app,
            "PUT",
            &uri(&id, "robot", &stranger),
            Some(json!({ "enabled": false })),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    }

    turn_off(
        &fx,
        &id,
        "robot",
        &robot.to_string().to_uppercase(),
        "drive repair",
    )
    .await;
    let audited: Value = sqlx::query_scalar(
        "SELECT detail FROM audit_log
         WHERE action = 'solution.override.set' AND target_id = $1::uuid",
    )
    .bind(&id)
    .fetch_one(&fx.pool)
    .await
    .unwrap();
    assert_eq!(audited["serial_number"], json!(serial), "{audited}");

    let corrected = name("SN-NEW");
    let (status, body) = send(
        &fx.app,
        "PUT",
        &format!("/api/v1/robot-instances/{robot}"),
        Some(json!({ "model_id": model_id, "serial_number": corrected })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (rows, _) = overrides_of(&fx, &id).await;
    assert_eq!(
        rows,
        vec![(
            "robot".to_owned(),
            robot.to_string(),
            "drive repair".to_owned()
        )]
    );

    // A robot taken out of master data keeps its row: it may still be connected.
    // The row can still be cleared.
    let (status, body) = send(
        &fx.app,
        "DELETE",
        &format!("/api/v1/robot-instances/{robot}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    assert_eq!(overrides_of(&fx, &id).await.0.len(), 1);
    let (status, body) = send(
        &fx.app,
        "DELETE",
        &uri(&id, "robot", &robot.to_string().to_uppercase()),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    assert!(overrides_of(&fx, &id).await.0.is_empty());
    let (status, body) = send(&fx.app, "DELETE", &uri(&id, "robot", &serial), None).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
}

/// Seeds a robot: `(model_id, instance_id, serial)`.
async fn seed_robot(fx: &Fixture, label: &str) -> (Uuid, Uuid, String) {
    let model_id: Uuid =
        sqlx::query_scalar("INSERT INTO robot_models (name) VALUES ($1) RETURNING id")
            .bind(name(label))
            .fetch_one(&fx.pool)
            .await
            .unwrap();
    let serial = name(label);
    let robot: Uuid = sqlx::query_scalar(
        "INSERT INTO robot_instances (model_id, serial_number) VALUES ($1, $2) RETURNING id",
    )
    .bind(model_id)
    .bind(&serial)
    .fetch_one(&fx.pool)
    .await
    .unwrap();
    (model_id, robot, serial)
}

/// The fleet refuses a roster with a nameless robot whole, so master data does not
/// take one.
#[tokio::test]
async fn a_robot_is_not_saved_without_a_serial() {
    let Some((fx, _db)) = scratch_fixture().await else {
        return;
    };
    let (model, robot, serial) = seed_robot(&fx, "nameless").await;
    let one = format!("/api/v1/robot-instances/{robot}");
    for blank in ["", "  "] {
        for (method, uri) in [("POST", "/api/v1/robot-instances"), ("PUT", one.as_str())] {
            let body = json!({ "model_id": model, "serial_number": blank });
            let (status, body) = send(&fx.app, method, uri, Some(body)).await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{method} {body}");
        }
    }
    let kept: String =
        sqlx::query_scalar("SELECT serial_number FROM robot_instances WHERE id = $1")
            .bind(robot)
            .fetch_one(&fx.pool)
            .await
            .unwrap();
    assert_eq!(kept, serial);
}

/// Records that the fleet of `solution` has every change made so far.
async fn mark_all_delivered(pool: &sqlx::PgPool, solution: &str) {
    sqlx::query(
        "INSERT INTO solution_override_delivery (solution_id, generation, delivered)
         VALUES ($1::uuid, 4, 4)",
    )
    .bind(solution)
    .execute(pool)
    .await
    .unwrap();
}

/// The solutions whose fleet is to be sent the layer again, in id order.
async fn solutions_behind(pool: &sqlx::PgPool) -> Vec<String> {
    let mut behind: Vec<String> = sqlx::query_scalar(
        "SELECT solution_id::text FROM solution_override_delivery WHERE generation > delivered",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    behind.sort();
    behind
}

/// The robot rows an upgraded database holds: a serial becomes the robot's id,
/// a serial row and an id row of one solution become one that stays off, a row
/// naming no robot goes, and other kinds stand.
#[tokio::test]
async fn the_upgrade_moves_robot_overrides_from_serials_to_ids() {
    let Some((fx, _db)) = scratch_fixture().await else {
        return;
    };
    let (_, id) = seed_solution(&fx, "ovr-upgrade").await;
    let (_, other) = seed_solution(&fx, "ovr-upgrade-2").await;
    let mut robots = Vec::new();
    let mut serials = Vec::new();
    for _ in 0..3 {
        let (_, robot, serial) = seed_robot(&fx, "upgrade").await;
        robots.push(robot.to_string());
        serials.push(serial);
    }
    for (solution, kind, object_id, enabled, reason) in [
        (&id, "robot", serials[0].clone(), false, "serial row"),
        // Both sides of a collision, off on either one.
        (&id, "robot", serials[1].clone(), false, "off by serial"),
        (&id, "robot", robots[1].clone(), true, "on by id"),
        (&id, "robot", serials[2].clone(), true, "on by serial"),
        (&id, "robot", robots[2].to_uppercase(), false, "off by id"),
        (&id, "robot", "GONE".to_owned(), false, "no such robot"),
        (
            &id,
            "robot",
            Uuid::new_v4().to_string(),
            false,
            "no such id",
        ),
        (&id, "node", serials[0].clone(), false, "a node"),
        (&other, "robot", serials[0].clone(), true, "elsewhere"),
    ] {
        sqlx::query(
            "INSERT INTO solution_overrides (solution_id, kind, object_id, enabled, reason)
             VALUES ($1::uuid, $2, $3, $4, $5)",
        )
        .bind(solution)
        .bind(kind)
        .bind(object_id)
        .bind(enabled)
        .bind(reason)
        .execute(&fx.pool)
        .await
        .unwrap();
    }

    // The fleet of `id` has everything sent so far; `quiet` has no robot row.
    let (_, quiet) = seed_solution(&fx, "ovr-upgrade-3").await;
    for solution in [&id, &quiet] {
        mark_all_delivered(&fx.pool, solution).await;
    }

    let upgrade = probe_solution_server::MIGRATOR
        .iter()
        .find(|m| m.version == 15)
        .expect("migration 15");
    sqlx::raw_sql(&upgrade.sql)
        .execute(&fx.pool)
        .await
        .expect("apply");

    let mut concerned = [id.clone(), other.clone()];
    concerned.sort();
    assert_eq!(
        solutions_behind(&fx.pool).await,
        concerned,
        "their fleets are sent the layer again"
    );

    let row = |kind: &str, object_id: &str, enabled: bool, reason: &str| {
        (
            kind.to_owned(),
            object_id.to_owned(),
            enabled,
            reason.to_owned(),
        )
    };
    let rows_of = |solution: String| {
        let pool = fx.pool.clone();
        async move {
            sqlx::query_as::<_, (String, String, bool, String)>(
                "SELECT kind, object_id, enabled, reason FROM solution_overrides
                 WHERE solution_id = $1::uuid ORDER BY reason",
            )
            .bind(solution)
            .fetch_all(&pool)
            .await
            .unwrap()
        }
    };
    assert_eq!(
        rows_of(id).await,
        vec![
            row("node", &serials[0], false, "a node"),
            row("robot", &robots[2], false, "off by id"),
            row("robot", &robots[1], false, "off by serial"),
            row("robot", &robots[0], false, "serial row"),
        ]
    );
    assert_eq!(
        rows_of(other).await,
        vec![row("robot", &robots[0], true, "elsewhere")]
    );
}

/// Rule 4: **carried across a re-promotion.**
///
/// If the repair is not done, the object stays off in the new design too. And the
/// rows **move**: left behind on the archived side they would form a second "off
/// now" list nobody can touch.
#[tokio::test]
async fn overrides_follow_the_site_across_a_re_promotion() {
    let Some((fx, _db)) = scratch_fixture().await else {
        return;
    };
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
    run_without_fleet(&fx, &first).await;

    turn_off(&fx, &first, "node", "N-keep", "repair").await;
    turn_off(&fx, &first, "node", "N-gone", "floor repair").await;
    let (_, robot, _) = seed_robot(&fx, "SN-T1").await;
    let robot = robot.to_string();
    turn_off(&fx, &first, "robot", &robot, "battery swap").await;
    // Switching live needs the current live stopped.
    sqlx::query("UPDATE solutions SET state = 'Stopped' WHERE id = $1::uuid")
        .bind(&first)
        .execute(&fx.pool)
        .await
        .expect("stopped");
    // The next version takes the live solution's fleet, so it has to have one.
    common::ensure_live_fleet(&fx.pool, &first).await;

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
            ("robot".to_owned(), robot, "battery swap".to_owned()),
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

    // The incoming solution's fleet has not heard of what it took over: it is
    // behind until its start carries the layer.
    let behind: bool = sqlx::query_scalar(
        "SELECT generation > delivered FROM solution_override_delivery
          WHERE solution_id = $1::uuid",
    )
    .bind(&second)
    .fetch_one(&fx.pool)
    .await
    .expect("delivery row");
    assert!(
        behind,
        "the carried layer waits for the start that sends it"
    );
}

/// A stopped live solution on a stand-in fleet of its own.
async fn live_on_stand_in(fx: &Fixture) -> (String, common::stand_in_fleet::StandIn) {
    let (_, id) = seed_solution(fx, "ovr-deliver").await;
    promote(fx, &id).await;
    let (fleet, url) = common::stand_in_fleet::spawn_fleet().await;
    let install = common::seed_sw_instance(&fx.pool, "ovr-fleet").await;
    sqlx::query("UPDATE sw_instances SET service_url = $2 WHERE id = $1")
        .bind(install)
        .bind(&url)
        .execute(&fx.pool)
        .await
        .expect("fleet install");
    sqlx::query("UPDATE solutions SET fleet_sw_instance_id = $2 WHERE id = $1::uuid")
        .bind(&id)
        .bind(install)
        .execute(&fx.pool)
        .await
        .expect("fleet chosen");
    (id, fleet)
}

/// A live solution running on a stand-in fleet of its own that has taken its
/// start.
async fn running_on_stand_in(fx: &Fixture) -> (String, common::stand_in_fleet::StandIn) {
    let (id, fleet) = live_on_stand_in(fx).await;
    run_without_fleet(fx, &id).await;
    commission(fx, &id).await;
    (id, fleet)
}

/// The start's `InitFleet`, the way a start or a booted fleet's hand-over
/// sends it.
async fn commission(fx: &Fixture, id: &str) {
    probe_solution_server::fleet_client::commission_robots(&fx.pool, id.parse().unwrap())
        .await
        .expect("the start's InitFleet");
}

/// The solution's recorded fleet session: (session id, ready).
async fn session_row(fx: &Fixture, id: &str) -> Option<(Option<Uuid>, bool)> {
    sqlx::query_as(
        "SELECT session_id, ready_at IS NOT NULL FROM fleet_sessions WHERE solution_id = $1::uuid",
    )
    .bind(id)
    .fetch_optional(&fx.pool)
    .await
    .expect("session row")
}

/// `GET …/overrides/delivery`.
async fn delivery_of(fx: &Fixture, id: &str) -> Value {
    let (status, body) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/solutions/{id}/overrides/delivery"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {body}");
    body
}

/// Turns `link` off; the save answers whatever the fleet does.
async fn cut_link(fx: &Fixture, id: &str, link: &str) {
    let (status, body) = send(
        &fx.app,
        "PUT",
        &uri(id, "link", link),
        Some(json!({ "enabled": false })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "the save does not wait on the fleet: {body}"
    );
}

/// Taken by the tests that run the delivery worker: one round sends to every
/// solution behind, so another test's round would add a send to the counts a
/// test asserts.
static WORKER_ROUNDS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Rule 6: **a change the fleet missed is shown and sent again until it
/// answers.** A save the fleet never heard of leaves robots driving a link the
/// console draws as off, so the console must see it and nobody must have to
/// write again for the fleet to catch up.
#[tokio::test]
async fn a_change_the_fleet_missed_is_shown_and_sent_again_until_it_answers() {
    use common::stand_in_fleet::Answer;
    use probe_solution_server::override_delivery;

    let Some((fx, _db)) = scratch_fixture().await else {
        return;
    };
    let _rounds = WORKER_ROUNDS.lock().await;
    let (id, fleet) = running_on_stand_in(&fx).await;
    let link = Uuid::new_v4().to_string();
    let delivery = async || delivery_of(&fx, &id).await;
    let heard_off = |link: &str| {
        fleet
            .heard()
            .iter()
            .filter(|h| {
                h.starts_with(&format!("overrides {id} "))
                    && h.contains(&format!("link:{link}=off"))
            })
            .count()
    };

    assert_eq!(
        delivery().await["pending"],
        json!(false),
        "nothing changed yet"
    );

    // 1. The fleet is down when the link is cut: the save stands, and the
    //    console sees the fleet is behind and why.
    fleet.answer(Answer::Unavailable);
    cut_link(&fx, &id, &link).await;
    let state = delivery().await;
    assert_eq!(state["pending"], json!(true), "{state}");
    assert_eq!(state["failure"], json!("unreachable"), "{state}");
    assert!(state["attempted_at"].is_string(), "{state}");
    assert_eq!(heard_off(&link), 0);

    // 2. A refusal is told apart from a fleet that is out of reach.
    fleet.answer(Answer::Refuses);
    override_delivery::reconcile(&fx.pool).await;
    let state = delivery().await;
    assert_eq!(state["pending"], json!(true), "{state}");
    assert_eq!(state["failure"], json!("refused"), "{state}");

    // 3. The fleet comes back: the next retry delivers the layer with the
    //    link off, and nothing is behind any more.
    fleet.answer(Answer::Applies);
    override_delivery::reconcile(&fx.pool).await;
    assert_eq!(heard_off(&link), 1, "{:?}", fleet.heard());
    let state = delivery().await;
    assert_eq!(state["pending"], json!(false), "{state}");
    assert_eq!(state["failure"], json!(null), "{state}");
    override_delivery::reconcile(&fx.pool).await;
    assert_eq!(
        heard_off(&link),
        1,
        "a fleet that caught up is not sent to again"
    );

    // 4. The operator's "sync fleet" carries the live layer too.
    let (status, body) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/sync-fleet"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {body}");
    assert_eq!(heard_off(&link), 2, "{:?}", fleet.heard());

    // 5. A slow answer to an older send does not undo a newer delivery.
    let uuid = Uuid::parse_str(&id).unwrap();
    let older = override_delivery::generation(&fx.pool, uuid).await.unwrap();
    let (status, _) = send(&fx.app, "DELETE", &uri(&id, "link", &link), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        delivery().await["pending"],
        json!(false),
        "the clear was delivered"
    );
    override_delivery::record_delivered(&fx.pool, uuid, older).await;
    let state = delivery().await;
    assert_eq!(
        state["pending"],
        json!(false),
        "the late answer changed nothing: {state}"
    );

    // 6. A solution that is not running has no fleet to be behind; its next
    //    start carries the layer.
    fleet.answer(Answer::Unavailable);
    cut_link(&fx, &id, &link).await;
    assert_eq!(delivery().await["pending"], json!(true));
    sqlx::query("UPDATE solutions SET state = 'Stopped' WHERE id = $1")
        .bind(uuid)
        .execute(&fx.pool)
        .await
        .unwrap();
    let state = delivery().await;
    assert_eq!(state["pending"], json!(false), "{state}");
    assert_eq!(state["failure"], json!(null), "{state}");
}

/// Every send of the live layer says which change count it carries, so the
/// fleet can keep a later layer when an older send arrives after it.
#[tokio::test]
async fn every_send_of_the_live_layer_carries_its_change_count() {
    use probe_solution_server::override_delivery;

    let Some((fx, _db)) = scratch_fixture().await else {
        return;
    };
    let (id, fleet) = running_on_stand_in(&fx).await;
    let uuid = Uuid::parse_str(&id).unwrap();
    for _ in 0..2 {
        cut_link(&fx, &id, &Uuid::new_v4().to_string()).await;
        let generation = override_delivery::generation(&fx.pool, uuid).await.unwrap();
        assert!(generation > 0);
        let carried = format!("overrides-generation {id} {generation}");
        assert!(
            fleet.heard().contains(&carried),
            "{carried} in {:?}",
            fleet.heard()
        );
    }
}

/// A fleet that takes the call and never answers holds only its own send: the
/// worker's round ends, the others' fleets catch up, and the silent one is
/// recorded as unreachable and tried again.
#[tokio::test]
async fn one_fleet_that_never_answers_does_not_hold_the_others_back() {
    use common::stand_in_fleet::Answer;
    use probe_solution_server::{fleet_client::SYNC_DEADLINE, override_delivery};

    let Some((fx, _db)) = scratch_fixture().await else {
        return;
    };
    let _rounds = WORKER_ROUNDS.lock().await;
    let (first, mute) = running_on_stand_in(&fx).await;
    let (second, other) = running_on_stand_in(&fx).await;
    mute.answer(Answer::Unavailable);
    other.answer(Answer::Unavailable);
    cut_link(&fx, &first, &Uuid::new_v4().to_string()).await;
    cut_link(&fx, &second, &Uuid::new_v4().to_string()).await;
    assert_eq!(delivery_of(&fx, &first).await["pending"], json!(true));
    assert_eq!(delivery_of(&fx, &second).await["pending"], json!(true));

    mute.answer(Answer::Mute);
    other.answer(Answer::Applies);
    let round =
        tokio::time::timeout(SYNC_DEADLINE * 3, override_delivery::reconcile(&fx.pool)).await;
    assert!(round.is_ok(), "the round never ended");
    let caught_up = delivery_of(&fx, &second).await;
    assert_eq!(caught_up["pending"], json!(false), "{caught_up}");
    let silent = delivery_of(&fx, &first).await;
    assert_eq!(silent["pending"], json!(true), "{silent}");
    assert_eq!(silent["failure"], json!("unreachable"), "{silent}");
}

/// A master-data save re-syncs every running solution, so **one whose fleet is
/// gone stops neither the save nor the fleets after it**. The gone fleet comes
/// first in the walk, and its install points at a port nobody listens on, the
/// way a fleet process that died leaves it.
#[tokio::test]
async fn a_save_still_reaches_the_running_fleets_after_one_that_is_gone() {
    let Some((fx, _db)) = scratch_fixture().await else {
        return;
    };
    let (gone, _stand_in) = running_on_stand_in(&fx).await;
    let (live, fleet) = running_on_stand_in(&fx).await;
    let closed = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        format!("http://{}", listener.local_addr().unwrap())
    };
    sqlx::query(
        "UPDATE sw_instances SET service_url = $2
          WHERE id = (SELECT fleet_sw_instance_id FROM solutions WHERE id = $1::uuid)",
    )
    .bind(&gone)
    .bind(closed)
    .execute(&fx.pool)
    .await
    .expect("the fleet is gone");
    // The re-sync walks running solutions oldest first.
    sqlx::query("UPDATE solutions SET updated_at = now() - interval '1 hour' WHERE id = $1::uuid")
        .bind(&gone)
        .execute(&fx.pool)
        .await
        .expect("the gone fleet comes first");
    let synced = |fleet: &common::stand_in_fleet::StandIn| {
        let note = format!("sync {live}");
        fleet.heard().iter().filter(|h| **h == note).count()
    };
    let before = synced(&fleet);

    let (status, body) = send(
        &fx.app,
        "POST",
        "/api/v1/payloads",
        Some(json!({ "name": name("resync-payload") })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert!(synced(&fleet) > before, "{:?}", fleet.heard());
}

/// A master-data save sends to the running fleets **together**, so a fleet that
/// takes the call and never answers holds only itself: the next fleet hears the
/// sync while the first is still waiting out its deadline. The save itself
/// answers once that deadline ends.
#[tokio::test]
async fn a_save_does_not_wait_on_one_fleet_before_sending_to_the_next() {
    use common::stand_in_fleet::Answer;

    let Some((fx, _db)) = scratch_fixture().await else {
        return;
    };
    let (slow, mute) = running_on_stand_in(&fx).await;
    let (live, fleet) = running_on_stand_in(&fx).await;
    mute.answer(Answer::Mute);
    // The re-sync walks running solutions oldest first.
    sqlx::query("UPDATE solutions SET updated_at = now() - interval '1 hour' WHERE id = $1::uuid")
        .bind(&slow)
        .execute(&fx.pool)
        .await
        .expect("the mute fleet comes first");
    let synced = || {
        let note = format!("sync {live}");
        fleet.heard().iter().filter(|h| **h == note).count()
    };
    let before = synced();

    let save = send(
        &fx.app,
        "POST",
        "/api/v1/payloads",
        Some(json!({ "name": name("resync-together") })),
    );
    tokio::pin!(save);
    let heard = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while synced() == before {
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    });
    tokio::select! {
        waited = heard => waited.expect("the live fleet waited for the mute one"),
        (status, body) = &mut save => {
            panic!("the save answered ({status}, {body}) before the live fleet heard its sync")
        }
    }
    let (status, body) = save.await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
}

/// Rule 7: **a running solution takes overrides only once its fleet has taken
/// the start.** Running before its start has finished, a write is refused
/// `fleet_not_ready`, so the start's own layer never overtakes it. Stopped, a
/// write is kept for the next start and sent nowhere, so it never reaches a
/// fleet serving another solution. The start opens a session before its
/// `InitFleet`, and every send after it, the stop included, carries that session.
#[tokio::test]
#[allow(
    clippy::too_many_lines,
    reason = "one solution's stop, start and stop again, in order"
)]
async fn overrides_wait_for_the_fleet_to_take_the_start() {
    let Some((fx, _db)) = scratch_fixture().await else {
        return;
    };
    let (id, fleet) = live_on_stand_in(&fx).await;
    let link = Uuid::new_v4().to_string();
    let put = async || {
        send(
            &fx.app,
            "PUT",
            &uri(&id, "link", &link),
            Some(json!({ "enabled": false })),
        )
        .await
    };

    // Stopped: kept for the next start and sent nowhere (its fleet may serve
    // another solution); the switch is open.
    assert_eq!(delivery_of(&fx, &id).await["fleet_ready"], json!(true));
    let (status, body) = put().await;
    assert_kept(status, &body);
    assert!(
        fleet.heard().is_empty(),
        "sent while stopped: {:?}",
        fleet.heard()
    );

    // Running, but no start has finished: refused too, and so is a start whose
    // InitFleet is still under way.
    run_without_fleet(&fx, &id).await;
    let (status, body) = put().await;
    assert_not_ready(status, &body);
    let session = Uuid::new_v4();
    probe_solution_server::fleet_session::open(&fx.pool, id.parse().unwrap(), session)
        .await
        .unwrap();
    let (status, body) = put().await;
    assert_not_ready(status, &body);
    // A row an older build left, ready but with no session, is not a fleet that
    // took the start: there is no session to send in.
    sqlx::query("UPDATE fleet_sessions SET session_id = NULL, ready_at = now() WHERE solution_id = $1::uuid")
        .bind(&id)
        .execute(&fx.pool)
        .await
        .unwrap();
    let (status, body) = put().await;
    assert_not_ready(status, &body);
    sqlx::query(
        "UPDATE fleet_sessions SET session_id = $2, ready_at = NULL WHERE solution_id = $1::uuid",
    )
    .bind(&id)
    .bind(session)
    .execute(&fx.pool)
    .await
    .unwrap();
    // Nor does a retry send a layer it finds behind: the start carries it. (Its
    // own retry, not the worker's round, which reaches the other tests'
    // solutions as well.)
    sqlx::query(
        "INSERT INTO solution_override_delivery (solution_id, generation) VALUES ($1::uuid, 1)
         ON CONFLICT (solution_id) DO UPDATE SET generation = 1",
    )
    .bind(&id)
    .execute(&fx.pool)
    .await
    .unwrap();
    let sent = probe_solution_server::fleet_client::sync_overrides(&fx.pool, id.parse().unwrap())
        .await
        .expect("no send, no error");
    assert!(sent.is_none());
    assert!(
        fleet.heard().is_empty(),
        "nothing was sent: {:?}",
        fleet.heard()
    );

    // A real start: the session opens before the InitFleet, which carries it.
    sqlx::query("UPDATE solutions SET state = 'Stopped' WHERE id = $1::uuid")
        .bind(&id)
        .execute(&fx.pool)
        .await
        .unwrap();
    let (status, body) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/start"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "start: {body}");
    let heard = fleet.heard();
    let at = |what: &str| heard.iter().position(|h| *h == format!("{what} {id}"));
    assert!(
        at("open").is_some() && at("open") < at("init"),
        "OpenSession, then InitFleet: {heard:?}"
    );
    let opened = fleet.opened();
    assert_eq!(opened.len(), 1, "{opened:?}");
    assert_eq!(
        fleet.sessions_of("init"),
        opened,
        "the start carries its session"
    );
    assert_eq!(
        session_row(&fx, &id).await,
        Some((Some(opened[0].parse().unwrap()), true)),
        "recorded, and ready once the InitFleet finished"
    );
    assert_eq!(delivery_of(&fx, &id).await["fleet_ready"], json!(true));

    // Taken now, and the sync carries the session.
    let (status, body) = put().await;
    assert_eq!(status, StatusCode::OK, "body = {body}");
    // Every sync carries it; a worker round another test runs may add one.
    let syncs = fleet.sessions_of("sync");
    assert!(
        !syncs.is_empty() && syncs.iter().all(|s| *s == opened[0]),
        "{syncs:?}"
    );

    // The stop carries it as well, and a fleet that let the solution go ends it.
    let (status, body) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/stop"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "stop: {body}");
    assert_eq!(fleet.sessions_of("shutdown"), opened);
    // The fleet is told who stopped it, the person the audit log has.
    let who: (String, String) = sqlx::query_as(
        "SELECT u.id::text, u.role FROM audit_log a JOIN users u ON u.id = a.user_id
         WHERE a.action = 'solution.stop' AND a.target_id::text = $1",
    )
    .bind(&id)
    .fetch_one(&fx.pool)
    .await
    .unwrap();
    let asked = fleet.stopped_by().pop().flatten().expect("a person");
    assert_eq!((asked.sub, asked.role), who);
    assert_eq!(
        session_row(&fx, &id).await,
        None,
        "the session ended with the stop"
    );
    let heard = fleet.heard().len();
    let (status, body) = put().await;
    assert_kept(status, &body);
    assert_eq!(
        fleet.heard().len(),
        heard,
        "a stopped solution's write is not sent"
    );
}

/// Rule 7: **a send the fleet refuses as stale is not delivery.** The fleet has
/// moved on to another session (it restarted, or another solution took it
/// over): the change is recorded as refused, never delivered, the session is
/// over, and further writes wait for the next start, which carries the layer.
#[tokio::test]
async fn a_send_refused_as_stale_is_not_delivery_and_ends_the_session() {
    use common::stand_in_fleet::Answer;

    let Some((fx, _db)) = scratch_fixture().await else {
        return;
    };
    let (id, fleet) = running_on_stand_in(&fx).await;
    let uuid = Uuid::parse_str(&id).unwrap();
    assert!(session_row(&fx, &id).await.is_some());

    fleet.answer(Answer::Stale);
    cut_link(&fx, &id, &Uuid::new_v4().to_string()).await;
    let state = delivery_of(&fx, &id).await;
    assert_eq!(state["pending"], json!(true), "not delivered: {state}");
    assert_eq!(state["failure"], json!("refused"), "{state}");
    assert_eq!(state["fleet_ready"], json!(false), "{state}");
    let (generation, delivered): (i64, i64) = sqlx::query_as(
        "SELECT generation, delivered FROM solution_override_delivery WHERE solution_id = $1",
    )
    .bind(uuid)
    .fetch_one(&fx.pool)
    .await
    .unwrap();
    assert!(delivered < generation, "{delivered} < {generation}");
    assert_eq!(session_row(&fx, &id).await, None, "the session is over");

    // Nothing more is sent in the session that ended, and writes wait.
    let sends = fleet.sessions_of("sync").len();
    let sent = probe_solution_server::fleet_client::sync_overrides(&fx.pool, uuid)
        .await
        .expect("no send, no error");
    assert!(sent.is_none());
    assert_eq!(
        fleet.sessions_of("sync").len(),
        sends,
        "a retry waits for a start"
    );
    let (status, body) = send(
        &fx.app,
        "PUT",
        &uri(&id, "link", &Uuid::new_v4().to_string()),
        Some(json!({ "enabled": false })),
    )
    .await;
    assert_not_ready(status, &body);

    // The next hand-over opens a new session and carries the layer.
    fleet.answer(Answer::Applies);
    commission(&fx, &id).await;
    let state = delivery_of(&fx, &id).await;
    assert_eq!(state["pending"], json!(false), "{state}");
    assert_eq!(state["fleet_ready"], json!(true), "{state}");
    assert_eq!(fleet.opened().len(), 2);
}

/// A layout saved after the gate judged it stops the switch: otherwise the pack
/// would carry the judged drawing while the overrides were carried across against
/// the saved one, and an off link the pack still has would be dropped.
///
/// The save lands between the verdict and the switch: the gate row's insert is the
/// moment in between. An overlay save does not move the solution's version, so the
/// solution's own guard cannot see it.
#[tokio::test]
async fn a_layout_saved_after_the_verdict_keeps_the_live_overrides() {
    let Some((fx, _db)) = scratch_fixture().await else {
        return;
    };
    let (_, first) = seed_solution(&fx, "ovr-redrawn").await;
    let node =
        |id: &str, x: f64| json!({ "id": id, "position": { "x": x, "y": 1.0, "theta": 0.0 } });
    let drawing = json!({
        "zones": [],
        "nodes": [node("N-a", 1.0), node("N-b", 2.0)],
        "links": [{ "id": "L-1", "from": "N-a", "to": "N-b" }]
    });
    put_overlay(&fx, &first, drawing.clone()).await;
    promote(&fx, &first).await;
    run_without_fleet(&fx, &first).await;
    turn_off(&fx, &first, "link", "L-1", "repair").await;
    sqlx::query("UPDATE solutions SET state = 'Stopped' WHERE id = $1::uuid")
        .bind(&first)
        .execute(&fx.pool)
        .await
        .expect("stopped");
    // The next version takes the live solution's fleet, so it has to have one.
    common::ensure_live_fleet(&fx.pool, &first).await;

    let (status, copy) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{first}/clone"),
        Some(json!({ "name": name("ovr-redrawn-2") })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {copy}");
    let second = copy["id"].as_str().expect("id").to_owned();
    let version = |id: String| {
        let pool = fx.pool.clone();
        async move {
            sqlx::query_scalar::<_, i32>("SELECT version FROM solutions WHERE id = $1::uuid")
                .bind(id)
                .fetch_one(&pool)
                .await
                .expect("version")
        }
    };
    let before = version(second.clone()).await;
    put_overlay(&fx, &second, drawing).await;
    assert_eq!(
        version(second.clone()).await,
        before,
        "an overlay save leaves the solution's version alone"
    );
    common::make_assemblable(&fx.pool, &second).await;

    let suffix = Uuid::new_v4().simple().to_string();
    sqlx::raw_sql(&format!(
        "CREATE FUNCTION t_redraw_{suffix}() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN UPDATE overlays SET data = jsonb_set(data, '{{links}}', '[]'),
                                   version = version + 1
                WHERE solution_id = NEW.solution_id;
         RETURN NEW; END $$;
         CREATE TRIGGER t_redraw_{suffix} AFTER INSERT ON promotion_gates FOR EACH ROW
           WHEN (NEW.solution_id = '{second}') EXECUTE FUNCTION t_redraw_{suffix}();"
    ))
    .execute(&fx.pool)
    .await
    .expect("trigger");
    let (status, body) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{second}/promote"),
        Some(json!({ "force_approved": true, "force_reason": "override suite" })),
    )
    .await;
    sqlx::raw_sql(&format!(
        "DROP TRIGGER t_redraw_{suffix} ON promotion_gates; DROP FUNCTION t_redraw_{suffix}();"
    ))
    .execute(&fx.pool)
    .await
    .expect("drop trigger");

    assert_eq!(status, StatusCode::CONFLICT, "body = {body}");
    assert_eq!(body["reason_code"], "changed_while_promoting", "{body}");
    let lifecycle = |id: String| {
        let pool = fx.pool.clone();
        async move {
            sqlx::query_scalar::<_, String>("SELECT lifecycle FROM solutions WHERE id = $1::uuid")
                .bind(id)
                .fetch_one(&pool)
                .await
                .expect("lifecycle")
        }
    };
    assert_eq!(lifecycle(second.clone()).await, "draft");
    assert_eq!(lifecycle(first.clone()).await, "live");
    let (kept, list) = overrides_of(&fx, &first).await;
    assert_eq!(
        kept,
        vec![("link".to_owned(), "L-1".to_owned(), "repair".to_owned())],
        "the off link stays with the live solution: {list}"
    );
}

/// Two commissionings of one solution (a start and a booted fleet's hand-over)
/// take turns: the session a late `OpenSession` reply names cannot be recorded
/// over the one the fleet serves now, and the recorded session ends ready.
#[tokio::test]
async fn a_late_session_reply_does_not_overwrite_the_current_session() {
    let Some((fx, _db)) = scratch_fixture().await else {
        return;
    };
    let (id, fleet) = live_on_stand_in(&fx).await;
    run_without_fleet(&fx, &id).await;
    fleet.judge_sessions();
    fleet.hold_next_open();
    let uuid: Uuid = id.parse().unwrap();

    let pool = fx.pool.clone();
    let older = tokio::spawn(async move {
        probe_solution_server::fleet_client::commission_robots(&pool, uuid).await
    });
    fleet.open_held().await;
    let pool = fx.pool.clone();
    let newer = tokio::spawn(async move {
        probe_solution_server::fleet_client::commission_robots(&pool, uuid).await
    });
    // Time for the second to run through if nothing makes it wait.
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    fleet.release_open();
    older.await.unwrap().expect("the first commissioning");
    newer.await.unwrap().expect("the second commissioning");

    let opened = fleet.opened();
    assert_eq!(opened.len(), 2, "{opened:?}");
    assert_eq!(
        session_row(&fx, &id).await,
        Some((Some(opened[1].parse().unwrap()), true)),
        "the session the fleet serves, ready"
    );
    assert_eq!(delivery_of(&fx, &id).await["fleet_ready"], json!(true));
}

/// A stop the fleet answered late removes only its own session: the run
/// started after the solution stopped keeps the session it opened.
#[tokio::test]
async fn a_late_stop_reply_leaves_the_next_runs_session() {
    let Some((fx, _db)) = scratch_fixture().await else {
        return;
    };
    let (id, fleet) = running_on_stand_in(&fx).await;
    let uuid: Uuid = id.parse().unwrap();
    sqlx::query("UPDATE solutions SET state = 'Stopping' WHERE id = $1")
        .bind(uuid)
        .execute(&fx.pool)
        .await
        .unwrap();
    fleet.hold_next_shutdown();
    let pool = fx.pool.clone();
    let stop = tokio::spawn(async move {
        probe_solution_server::fleet_client::shutdown_fleet(&pool, uuid, false, None).await
    });
    fleet.shutdown_held().await;

    // The fleet's `FleetReleased` settles the stop, and the solution starts again.
    assert!(
        probe_solution_server::solution_stop::mark_stopped(&fx.pool, uuid)
            .await
            .unwrap()
    );
    let (status, body) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/solutions/{id}/start"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "start: {body}");
    let next = session_row(&fx, &id).await;
    assert!(matches!(next, Some((Some(_), true))), "{next:?}");

    fleet.release_shutdown();
    let progress = stop.await.unwrap().expect("the stop's reply");
    assert!(progress.is_some_and(|p| p.released));
    assert_eq!(session_row(&fx, &id).await, next, "the new run's session");
    assert_eq!(delivery_of(&fx, &id).await["fleet_ready"], json!(true));
}

/// A stop asked for a solution that has since stopped and started again asks
/// nothing: the new run's session never rides a stop.
#[tokio::test]
async fn a_stop_for_a_solution_running_again_is_not_sent() {
    let Some((fx, _db)) = scratch_fixture().await else {
        return;
    };
    let (id, fleet) = running_on_stand_in(&fx).await;
    let uuid: Uuid = id.parse().unwrap();
    let session = session_row(&fx, &id).await;

    let asked = probe_solution_server::solution_stop::ask(&fx.pool, uuid, false, false, None)
        .await
        .expect("nothing to ask");
    assert_eq!(
        asked,
        probe_solution_server::solution_stop::StopAsked::NotStopping
    );
    assert!(fleet.sessions_of("shutdown").is_empty(), "no stop was sent");
    assert_eq!(session_row(&fx, &id).await, session);
}

/// The commissioning turn does not take a connection from the pool the
/// commissioning reads and writes through: a pool of one still commissions.
#[tokio::test]
async fn a_pool_of_one_still_commissions() {
    let Some((fx, _db)) = scratch_fixture().await else {
        return;
    };
    let (id, _fleet) = live_on_stand_in(&fx).await;
    run_without_fleet(&fx, &id).await;
    let one = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(std::time::Duration::from_millis(500))
        .connect_with((*fx.pool.connect_options()).clone())
        .await
        .expect("a pool of one");

    probe_solution_server::fleet_client::commission_robots(&one, id.parse().unwrap())
        .await
        .expect("commissioned through a pool of one");

    assert!(matches!(session_row(&fx, &id).await, Some((Some(_), true))));
}

/// A release answered late for an earlier run does not settle the run started
/// since, when that run is stopping too: it stays stopping, its session kept.
#[tokio::test]
async fn a_late_release_does_not_settle_the_next_runs_stop() {
    let Some((fx, _db)) = scratch_fixture().await else {
        return;
    };
    let (id, fleet) = running_on_stand_in(&fx).await;
    let uuid: Uuid = id.parse().unwrap();
    fleet.hold_next_shutdown();
    let stop_path = format!("/api/v1/solutions/{id}/stop");
    let first_stop = send(&fx.app, "POST", &stop_path, None);
    let meanwhile = async {
        fleet.shutdown_held().await;
        // The fleet's `FleetReleased` settles the first stop; the solution
        // starts again and begins stopping once more, the fleet still draining.
        assert!(
            probe_solution_server::solution_stop::mark_stopped(&fx.pool, uuid)
                .await
                .unwrap()
        );
        let (status, body) = send(
            &fx.app,
            "POST",
            &format!("/api/v1/solutions/{id}/start"),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "start: {body}");
        let next = session_row(&fx, &id).await;
        assert!(matches!(next, Some((Some(_), true))), "{next:?}");
        sqlx::query("UPDATE solutions SET state = 'Stopping' WHERE id = $1")
            .bind(uuid)
            .execute(&fx.pool)
            .await
            .unwrap();
        fleet.release_shutdown();
        next
    };
    let (_, next) = tokio::join!(first_stop, meanwhile);

    let state: String = sqlx::query_scalar("SELECT state FROM solutions WHERE id = $1")
        .bind(uuid)
        .fetch_one(&fx.pool)
        .await
        .unwrap();
    assert_eq!(state, "Stopping", "the next run is still stopping");
    assert_eq!(session_row(&fx, &id).await, next, "its session is kept");
}

/// A late release from an earlier run does not settle the run started since
/// even before that run has opened its session: the release names the stop it
/// answered, not the session it finds.
#[tokio::test]
async fn a_late_release_does_not_settle_a_run_that_has_no_session_yet() {
    let Some((fx, _db)) = scratch_fixture().await else {
        return;
    };
    let (id, fleet) = running_on_stand_in(&fx).await;
    let uuid: Uuid = id.parse().unwrap();
    let a_stopped = tokio::sync::Notify::new();
    fleet.hold_next_shutdown();

    let first_stop = async {
        let reply = send(
            &fx.app,
            "POST",
            &format!("/api/v1/solutions/{id}/stop"),
            None,
        )
        .await;
        a_stopped.notify_one();
        reply
    };
    let next_start = async {
        fleet.shutdown_held().await;
        // The fleet's `FleetReleased` settles the first stop, and the solution
        // starts again; its session is not open yet.
        assert!(
            probe_solution_server::solution_stop::mark_stopped(&fx.pool, uuid)
                .await
                .unwrap()
        );
        fleet.hold_next_open();
        send(
            &fx.app,
            "POST",
            &format!("/api/v1/solutions/{id}/start"),
            None,
        )
        .await
    };
    let meanwhile = async {
        fleet.open_held().await;
        assert_eq!(session_row(&fx, &id).await, None, "no session yet");
        // The new run begins stopping as a stop request would move it.
        sqlx::query("UPDATE solutions SET state = 'Stopping', version = version + 1 WHERE id = $1")
            .bind(uuid)
            .execute(&fx.pool)
            .await
            .unwrap();
        fleet.release_shutdown();
        a_stopped.notified().await;
        let state: String = sqlx::query_scalar("SELECT state FROM solutions WHERE id = $1")
            .bind(uuid)
            .fetch_one(&fx.pool)
            .await
            .unwrap();
        fleet.release_open();
        state
    };
    let (_, _, state) = tokio::join!(first_stop, next_start, meanwhile);

    assert_eq!(state, "Stopping", "the new run's stop is its own");
}

/// Moves `id` to `state` the way a transition does: the version goes up.
async fn transition(fx: &Fixture, id: Uuid, state: &str) {
    sqlx::query("UPDATE solutions SET state = $2, version = version + 1 WHERE id = $1")
        .bind(id)
        .bind(state)
        .execute(&fx.pool)
        .await
        .expect("transition");
}

/// What an ask came to settles only the stop it read. An ask that found the
/// solution not stopping settles nothing, and an ask with no fleet to ask
/// settles its own stop, not a newer run's that began stopping since.
#[tokio::test]
async fn an_ask_settles_only_the_stop_it_read() {
    use probe_solution_server::solution_stop::{StopAsked, ask, settle_asked};

    let Some((fx, _db)) = scratch_fixture().await else {
        return;
    };
    let (_, id) = seed_solution(&fx, "stop-read").await;
    let uuid: Uuid = id.parse().unwrap();
    let state = || async {
        sqlx::query_scalar::<_, String>("SELECT state FROM solutions WHERE id = $1")
            .bind(uuid)
            .fetch_one(&fx.pool)
            .await
            .unwrap()
    };

    transition(&fx, uuid, "Running(Live)").await;
    let asked = ask(&fx.pool, uuid, false, false, None).await.unwrap();
    assert_eq!(asked, StopAsked::NotStopping);
    transition(&fx, uuid, "Stopping").await;
    assert!(!settle_asked(&fx.pool, uuid, &asked).await.unwrap());
    assert_eq!(
        state().await,
        "Stopping",
        "an ask that found it running settles nothing"
    );

    let asked = ask(&fx.pool, uuid, false, false, None).await.unwrap();
    assert!(
        matches!(asked, StopAsked::Unasked { .. }),
        "no fleet to ask: {asked:?}"
    );
    transition(&fx, uuid, "Stopped").await;
    transition(&fx, uuid, "Running(Live)").await;
    transition(&fx, uuid, "Stopping").await;
    assert!(!settle_asked(&fx.pool, uuid, &asked).await.unwrap());
    assert_eq!(state().await, "Stopping", "the newer run's stop is its own");

    let asked = ask(&fx.pool, uuid, false, false, None).await.unwrap();
    assert!(settle_asked(&fx.pool, uuid, &asked).await.unwrap());
    assert_eq!(state().await, "Stopped", "the stop it read settles");
}
