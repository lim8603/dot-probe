//! A charger type lists the robot models it can charge (`spec.charge_models`):
//! only registered models go in, a deleted one leaves the list, and a save
//! that names no list is kept as saying nothing.
//!
//! Gated on `TEST_DATABASE_URL` like the other suites: unset ⇒ skip.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use axum::Router;
use axum::http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

mod common;
use common::{router, send};

async fn model(app: &Router) -> String {
    let (status, body) = send(
        app,
        "POST",
        "/api/v1/robot-models",
        Some(json!({ "name": common::name("charged-model") })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {body}");
    body["id"].as_str().expect("id").to_owned()
}

async fn charger_type(app: &Router, spec: Value) -> (StatusCode, Value) {
    send(
        app,
        "POST",
        "/api/v1/equipment-types",
        Some(json!({ "name": common::name("charger"), "kind": "Charger", "spec": spec })),
    )
    .await
}

#[tokio::test]
async fn a_charger_type_takes_only_registered_robot_models() {
    let Some(app) = router().await else {
        return;
    };
    let known = model(&app).await;
    for bad in [
        json!({ "charge_models": [Uuid::new_v4().to_string()] }),
        json!({ "charge_models": ["a lift"] }),
        json!({ "charge_models": [known.to_uppercase()] }),
        json!({ "charge_models": [known, known] }),
        json!({ "charge_models": known }),
        json!({ "charge_models": null }),
    ] {
        let (status, body) = charger_type(&app, bad.clone()).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{bad}: {body}");
    }
    let (status, made) = charger_type(&app, json!({ "charge_models": [known] })).await;
    assert_eq!(status, StatusCode::CREATED, "body = {made}");
    assert_eq!(made["spec"]["charge_models"], json!([known]));
    // An empty list is a list: no robot charges there.
    let (status, none) = charger_type(&app, json!({ "charge_models": [] })).await;
    assert_eq!(status, StatusCode::CREATED, "body = {none}");
    assert_eq!(none["spec"]["charge_models"], json!([]));

    let uri = format!("/api/v1/equipment-types/{}", made["id"].as_str().unwrap());
    let (status, body) = send(
        &app,
        "PUT",
        &uri,
        Some(json!({ "name": made["name"], "kind": "Charger",
                     "spec": { "charge_models": [Uuid::new_v4().to_string()] } })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");
}

#[tokio::test]
async fn a_deleted_robot_model_leaves_every_charger_list() {
    let Some(app) = router().await else {
        return;
    };
    let (gone, kept) = (model(&app).await, model(&app).await);
    let (_, both) = charger_type(&app, json!({ "charge_models": [gone, kept] })).await;
    let (_, only) = charger_type(&app, json!({ "charge_models": [gone] })).await;

    let (status, body) = send(
        &app,
        "DELETE",
        &format!("/api/v1/robot-models/{gone}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "body = {body}");

    for (row, left) in [(&both, json!([kept])), (&only, json!([]))] {
        let uri = format!("/api/v1/equipment-types/{}", row["id"].as_str().unwrap());
        let (_, read) = send(&app, "GET", &uri, None).await;
        assert_eq!(read["spec"]["charge_models"], left, "{read}");
        assert_ne!(
            read["updated_at"], row["updated_at"],
            "an edit opened before must not put it back"
        );
    }
}

/// A charger typed in another case is a charger by its name, so a list filtered by the kind
/// has it.
#[tokio::test]
async fn a_known_kind_is_kept_as_it_is_named() {
    let Some(app) = router().await else {
        return;
    };
    for (written, kept) in [
        ("charger", "Charger"),
        (" CHARGER ", "Charger"),
        ("Dock-X", "Dock-X"),
    ] {
        let body = json!({ "name": common::name("kind"), "kind": written });
        let (status, row) = send(&app, "POST", "/api/v1/equipment-types", Some(body)).await;
        assert_eq!(status, StatusCode::CREATED, "{row}");
        assert_eq!(row["kind"], kept);
    }
}
