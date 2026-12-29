//! A solution's policy is checked against the site options' one definition when
//! it is saved: a value outside its key's vocabulary or range, and a key no
//! option has, are refused there and named, not found later when the fleet
//! takes the policy over.
//!
//! Gated on `TEST_DATABASE_URL` like the other suites: unset ⇒ skip.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use axum::http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

mod common;
use common::{fixture, send};

#[tokio::test]
async fn a_policy_is_checked_when_it_is_saved() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let app = &fx.app;
    let map_id: Uuid = sqlx::query_scalar("INSERT INTO maps (name) VALUES ($1) RETURNING id")
        .bind(common::name("policy-map"))
        .fetch_one(&fx.pool)
        .await
        .unwrap();
    let create = |policy: Value| {
        send(
            app,
            "POST",
            "/api/v1/solutions",
            Some(json!({
                "name": common::name("policy-sol"),
                "map_id": map_id,
                "policy_json": policy,
            })),
        )
    };

    let (status, body) = create(json!({ "charge": { "lowsoc": 0.2 }, "planner": "x" })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");
    assert_eq!(
        body["reason_code"], "solution.policy_unknown_keys",
        "body = {body}"
    );
    let said = body.to_string();
    assert!(
        said.contains("charge.lowsoc") && said.contains("planner"),
        "names each unknown key: {said}"
    );

    let (status, body) = create(json!({ "charge": { "low_soc": 1.5 } })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");
    assert_eq!(
        body["reason_code"], "solution.policy_out_of_range",
        "body = {body}"
    );
    assert_eq!(body["reason_params"]["key"], "charge.low_soc", "{body}");

    let (status, body) = create(json!({ "charge": { "low_soc": 0.95 } })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");
    assert_eq!(
        body["reason_code"], "solution.policy_low_soc_not_below_target",
        "body = {body}"
    );

    let (status, body) = create(json!({ "traffic": { "laden": "never" } })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");
    assert_eq!(
        body["reason_code"], "solution.policy_invalid",
        "body = {body}"
    );

    let (status, sol) = create(json!({
        "charge": { "low_soc": 0.25, "release_for_work_soc": 0.7 },
        "stop": { "unstarted": "hold" },
        "restart": { "quarantine": "off" }
    }))
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {sol}");
    let id = sol["id"].as_str().unwrap().to_owned();

    let (status, body) = send(
        app,
        "PUT",
        &format!("/api/v1/solutions/{id}"),
        Some(json!({
            "name": sol["name"],
            "policy_json": { "work": { "when_done": "stay", "later": true } },
        })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");
    assert!(body.to_string().contains("work.later"), "body = {body}");

    let (status, body) = send(
        app,
        "PUT",
        &format!("/api/v1/solutions/{id}"),
        Some(json!({ "name": sol["name"], "policy_json": { "work": { "when_done": "stay" } } })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {body}");

    sqlx::query("DELETE FROM solutions WHERE id = $1")
        .bind(Uuid::parse_str(&id).unwrap())
        .execute(&fx.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM maps WHERE id = $1")
        .bind(map_id)
        .execute(&fx.pool)
        .await
        .unwrap();
}

/// The promotion gate asks for a put-away port only where a declared payload type is read: it
/// is tracked by instance, by a label a robot can read.
#[tokio::test]
async fn a_put_away_port_is_asked_for_only_where_a_payload_is_read() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let app = &fx.app;
    let map_id: Uuid = sqlx::query_scalar("INSERT INTO maps (name) VALUES ($1) RETURNING id")
        .bind(common::name("put-away-map"))
        .fetch_one(&fx.pool)
        .await
        .unwrap();
    for (tracked, label_rule, code) in [
        (false, json!("qr"), "gate.nothing_put_away"),
        (true, json!("none"), "gate.nothing_put_away"),
        (true, Value::Null, "gate.nothing_put_away"),
        (true, json!("qr"), "gate.put_away_port_unnamed"),
    ] {
        let type_of = json!({
            "name": common::name("put-away"), "instance_tracking": tracked, "label_rule": label_rule
        });
        let (status, payload) = send(app, "POST", "/api/v1/payloads", Some(type_of)).await;
        assert_eq!(status, StatusCode::CREATED, "{payload}");
        let solution = json!({
            "name": common::name("put-away-sol"),
            "map_id": map_id,
            "payload_ids": [payload["id"]],
            "policy_json": { "payload_hold": { "on_mismatch": "put_away" } },
        });
        let (status, solution) = send(app, "POST", "/api/v1/solutions", Some(solution)).await;
        assert_eq!(status, StatusCode::CREATED, "{solution}");
        let id = solution["id"].as_str().unwrap();
        let promote = format!("/api/v1/solutions/{id}/promote");
        let (status, body) = send(app, "POST", &promote, Some(json!({}))).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let mut checks = body["gate"]["checks"].as_array().unwrap().iter();
        let check = checks.find(|check| check["key"] == "put_away_port_usable");
        let case = format!("{tracked} {label_rule}");
        assert_eq!(check.unwrap()["detail_code"], code, "{case}");
        assert_eq!(check.unwrap()["severity"], "advisory", "{case}");
    }
}
