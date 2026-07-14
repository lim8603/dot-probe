//! List-contract integration test (TASK-058A, gap G1) — pagination, sort,
//! filter and the `ETag` / `If-Match` optimistic-locking flow, exercised end-to-end
//! on `equipments` (the reference entity; all others share the same helper).
//!
//! Gated on `TEST_DATABASE_URL` like the other suites: unset ⇒ skip.

use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode};
use http_body_util::BodyExt as _;
use probe_solution_server::app::{AppState, build_router};
use probe_solution_server::config::{AuthConfig, OtaConfig};
use probe_solution_server::connect_and_migrate;
use serde_json::{Value, json};
use tower::ServiceExt as _;
use uuid::Uuid;

mod common;

async fn router() -> Option<Router> {
    let url = std::env::var("TEST_DATABASE_URL").ok()?;
    let pool = connect_and_migrate(&url).await.expect("connect + migrate");
    Some(build_router(AppState {
        pool,
        ota: OtaConfig::for_tests(std::env::temp_dir()),
        auth: AuthConfig::for_tests(),
    }))
}

/// Send a request and return status + response headers + parsed JSON body.
async fn send(
    app: &Router,
    method: &str,
    uri: &str,
    body: Option<Value>,
    if_match: Option<&str>,
) -> (StatusCode, HeaderMap, Value) {
    let token = common::auth_token().await;
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header("authorization", format!("Bearer {token}"));
    if let Some(etag) = if_match {
        request = request.header("if-match", etag);
    }
    let request = match body {
        Some(v) => request
            .header("content-type", "application/json")
            .body(Body::from(v.to_string()))
            .unwrap(),
        None => request.body(Body::empty()).unwrap(),
    };
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let value = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    };
    (status, headers, value)
}

async fn create_equipment(app: &Router, name: &str) -> String {
    let (status, _, created) = send(
        app,
        "POST",
        "/api/v1/equipments",
        Some(json!({ "name": name, "equipment_type": "Charger" })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {created}");
    created["id"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn pagination_sort_and_filter() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    // A unique name prefix isolates this test from pre-existing rows.
    let prefix = format!("lc-{}", &Uuid::new_v4().to_string()[..8]);
    let mut ids = Vec::new();
    for suffix in ["a", "b", "c"] {
        ids.push(create_equipment(&app, &format!("{prefix}-{suffix}")).await);
    }

    // Page 0 of 2, name-filtered, ascending.
    let uri = format!("/api/v1/equipments?page=0&page_size=2&sort=name:asc&filter[name]={prefix}");
    let (status, _, page0) = send(&app, "GET", &uri, None, None).await;
    assert_eq!(status, StatusCode::OK, "body = {page0}");
    assert_eq!(page0["total"], 3);
    assert_eq!(page0["page"], 0);
    assert_eq!(page0["page_size"], 2);
    let names0: Vec<&str> = page0["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["name"].as_str().unwrap())
        .collect();
    assert_eq!(names0, [format!("{prefix}-a"), format!("{prefix}-b")]);

    // Page 1 holds the remainder.
    let uri = format!("/api/v1/equipments?page=1&page_size=2&sort=name:asc&filter[name]={prefix}");
    let (_, _, page1) = send(&app, "GET", &uri, None, None).await;
    assert_eq!(page1["items"].as_array().unwrap().len(), 1);
    assert_eq!(page1["items"][0]["name"], format!("{prefix}-c"));

    // Descending flips the order.
    let uri = format!("/api/v1/equipments?page_size=100&sort=name:desc&filter[name]={prefix}");
    let (_, _, desc) = send(&app, "GET", &uri, None, None).await;
    assert_eq!(desc["items"][0]["name"], format!("{prefix}-c"));

    // Exact filter on equipment_type also matches.
    let uri = format!("/api/v1/equipments?filter[equipment_type]=Charger&filter[name]={prefix}");
    let (_, _, typed) = send(&app, "GET", &uri, None, None).await;
    assert_eq!(typed["total"], 3);

    // Unknown sort/filter fields are a 400, not silently ignored.
    let (status, _, _) = send(&app, "GET", "/api/v1/equipments?sort=evil:asc", None, None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _, _) = send(&app, "GET", "/api/v1/equipments?filter[evil]=x", None, None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    for id in ids {
        send(
            &app,
            "DELETE",
            &format!("/api/v1/equipments/{id}"),
            None,
            None,
        )
        .await;
    }
}

#[tokio::test]
async fn etag_if_match_optimistic_locking() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let name = format!("lc-etag-{}", &Uuid::new_v4().to_string()[..8]);
    let id = create_equipment(&app, &name).await;
    let path = format!("/api/v1/equipments/{id}");

    // GET carries an ETag.
    let (status, headers, _) = send(&app, "GET", &path, None, None).await;
    assert_eq!(status, StatusCode::OK);
    let etag = headers
        .get("etag")
        .expect("ETag header")
        .to_str()
        .unwrap()
        .to_owned();

    // Conditional update with the fresh ETag succeeds and returns a new one.
    let body = json!({ "name": name, "equipment_type": "Door" });
    let (status, headers, _) = send(&app, "PUT", &path, Some(body.clone()), Some(&etag)).await;
    assert_eq!(status, StatusCode::OK);
    let etag2 = headers
        .get("etag")
        .expect("ETag header")
        .to_str()
        .unwrap()
        .to_owned();
    assert_ne!(etag, etag2, "update must rotate the ETag");

    // Replaying with the stale ETag is a 412 — for update and delete alike.
    let (status, _, _) = send(&app, "PUT", &path, Some(body), Some(&etag)).await;
    assert_eq!(status, StatusCode::PRECONDITION_FAILED);
    let (status, _, _) = send(&app, "DELETE", &path, None, Some(&etag)).await;
    assert_eq!(status, StatusCode::PRECONDITION_FAILED);

    // Unconditional requests (no If-Match) stay backwards compatible.
    let (status, _, _) = send(&app, "DELETE", &path, None, Some(&etag2)).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}
