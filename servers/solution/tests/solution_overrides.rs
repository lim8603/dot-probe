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
    common::make_assemblable(&fx.pool, id).await;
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

/// A live solution running on a stand-in fleet of its own.
async fn running_on_stand_in(fx: &Fixture) -> (String, common::stand_in_fleet::StandIn) {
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
    sqlx::query(
        "UPDATE solutions SET fleet_sw_instance_id = $2, state = 'Running(Live)'
          WHERE id = $1::uuid",
    )
    .bind(&id)
    .bind(install)
    .execute(&fx.pool)
    .await
    .expect("running live");
    (id, fleet)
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

/// Rule 6: **a change the fleet missed is shown and sent again until it
/// answers.** A save the fleet never heard of leaves robots driving a link the
/// console draws as off, so the console must see it and nobody must have to
/// write again for the fleet to catch up.
#[tokio::test]
async fn a_change_the_fleet_missed_is_shown_and_sent_again_until_it_answers() {
    use common::stand_in_fleet::Answer;
    use probe_solution_server::override_delivery;

    let Some(fx) = fixture().await else { return };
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

    let Some(fx) = fixture().await else { return };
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

    let Some(fx) = fixture().await else { return };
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
