//! Baseline-data CRUD integration test (TASK-015).
//!
//! Exercises the router end-to-end against a live `PostgreSQL` database via
//! tower's `oneshot`. Gated on `TEST_DATABASE_URL`: if unset, the test skips
//! (so `cargo test --workspace` stays green in environments without a database).
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution
//! cargo test -p probe-solution-server --test crud
//! ```

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt as _;
use probe_solution_server::app::{AppState, build_router};
use probe_solution_server::config::OtaConfig;
use probe_solution_server::connect_and_migrate;
use serde_json::{Value, json};
use tower::ServiceExt as _; // for `oneshot`

mod common;

async fn router() -> Option<Router> {
    let url = std::env::var("TEST_DATABASE_URL").ok()?;
    let pool = connect_and_migrate(&url)
        .await
        .expect("connect + migrate test database");
    let ota = OtaConfig::for_tests(std::env::temp_dir());
    Some(build_router(AppState {
        pool,
        ota,
        auth: probe_solution_server::config::AuthConfig::for_tests(),
    }))
}

async fn send(app: &Router, method: &str, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
    let token = common::auth_token().await;
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header("authorization", format!("Bearer {token}"));
    let request = match body {
        Some(v) => request
            .header("content-type", "application/json")
            .body(Body::from(v.to_string()))
            .unwrap(),
        None => request.body(Body::empty()).unwrap(),
    };
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let value = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    };
    (status, value)
}

#[tokio::test]
async fn health_ok() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let (status, body) = send(&app, "GET", "/health", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ok");
}

#[tokio::test]
async fn robot_models_full_lifecycle() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    // Create.
    let (status, created) = send(
        &app,
        "POST",
        "/api/v1/robot-models",
        Some(json!({
            "name": "test-amr",
            "manufacturer": "probe",
            "robot_type": "AMR",
            "capabilities": ["NAVIGATION", "DOCKING"],
            "kinematics_model": "Differential"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {created}");
    let id = created["id"].as_str().expect("id").to_owned();
    assert_eq!(created["name"], "test-amr");
    assert_eq!(created["capabilities"], json!(["NAVIGATION", "DOCKING"]));
    // capability_params defaulted to {}.
    assert_eq!(created["capability_params"], json!({}));

    // Get.
    let (status, got) = send(&app, "GET", &format!("/api/v1/robot-models/{id}"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(got["id"], created["id"]);

    // Update (full replace).
    let (status, updated) = send(
        &app,
        "PUT",
        &format!("/api/v1/robot-models/{id}"),
        Some(json!({
            "name": "test-amr-v2",
            "manufacturer": "probe",
            "robot_type": "AMR",
            "capabilities": ["NAVIGATION"]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["name"], "test-amr-v2");
    assert_eq!(updated["capabilities"], json!(["NAVIGATION"]));

    // List contains it (paged envelope, TASK-058A). Sort newest-first so the
    // just-created row is on page 0 even when a shared test DB has leftovers.
    let (status, list) = send(
        &app,
        "GET",
        "/api/v1/robot-models?page_size=100&sort=created_at:desc",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        list["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["id"] == got["id"])
    );
    assert!(list["total"].as_i64().unwrap() >= 1);

    // Delete.
    let (status, _) = send(&app, "DELETE", &format!("/api/v1/robot-models/{id}"), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    // Gone -> 404.
    let (status, _) = send(&app, "GET", &format!("/api/v1/robot-models/{id}"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn organization_full_lifecycle_and_unique_code() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    // A unique code isolates this test from a shared test DB's leftovers.
    let code = format!("ORG-{}", &uuid::Uuid::new_v4().to_string()[..8]);

    // Create.
    let (status, created) = send(
        &app,
        "POST",
        "/api/v1/organizations",
        Some(json!({ "name": "물류1센터", "code": code, "contact": "김현수 010-0000-0000" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {created}");
    let id = created["id"].as_str().expect("id").to_owned();
    assert_eq!(created["name"], "물류1센터");
    assert_eq!(created["code"], code);

    // Get.
    let (status, got) = send(&app, "GET", &format!("/api/v1/organizations/{id}"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(got["id"], created["id"]);

    // Duplicate code -> unique violation -> 409.
    let (status, _) = send(
        &app,
        "POST",
        "/api/v1/organizations",
        Some(json!({ "name": "다른 조직", "code": code })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Update (full replace) — code may be cleared to null.
    let (status, updated) = send(
        &app,
        "PUT",
        &format!("/api/v1/organizations/{id}"),
        Some(json!({ "name": "물류1센터(개편)", "notes": "라벨 전용" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["name"], "물류1센터(개편)");
    assert_eq!(updated["code"], Value::Null);
    assert_eq!(updated["notes"], "라벨 전용");

    // Delete.
    let (status, _) = send(&app, "DELETE", &format!("/api/v1/organizations/{id}"), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    // Gone -> 404.
    let (status, _) = send(&app, "GET", &format!("/api/v1/organizations/{id}"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn unknown_id_is_404() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let missing = "00000000-0000-0000-0000-000000000000";
    let (status, _) = send(&app, "GET", &format!("/api/v1/equipments/{missing}"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn robot_instance_duplicate_serial_is_409() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    // A model to hang the instances off of.
    let (_, model) = send(
        &app,
        "POST",
        "/api/v1/robot-models",
        Some(json!({ "name": "m", "manufacturer": "probe", "robot_type": "AGV" })),
    )
    .await;
    let model_id = model["id"].as_str().unwrap().to_owned();

    let serial = "SR-DUP-TEST-0001";
    let make = json!({ "model_id": model_id, "serial_number": serial });

    let (status, first) = send(&app, "POST", "/api/v1/robot-instances", Some(make.clone())).await;
    assert_eq!(status, StatusCode::CREATED);
    let first_id = first["id"].as_str().unwrap().to_owned();

    // Same serial -> unique violation -> 409.
    let (status, _) = send(&app, "POST", "/api/v1/robot-instances", Some(make)).await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Cleanup.
    send(
        &app,
        "DELETE",
        &format!("/api/v1/robot-instances/{first_id}"),
        None,
    )
    .await;
    send(
        &app,
        "DELETE",
        &format!("/api/v1/robot-models/{model_id}"),
        None,
    )
    .await;
}
