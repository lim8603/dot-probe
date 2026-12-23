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
