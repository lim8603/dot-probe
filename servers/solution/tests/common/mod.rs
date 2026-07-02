//! Shared test support (TASK-136).
//!
//! Since master-data and users routes are now behind the auth gate, integration
//! tests must present a Bearer token. This seeds an `Administrator` directly
//! (bypassing the gated create endpoint) and logs in once per test binary,
//! caching the access token. Callers attach it via `Authorization: Bearer`.

use axum::Router;
use axum::body::Body;
use axum::http::Request;
use http_body_util::BodyExt as _;
use probe_solution_server::app::{AppState, build_router};
use probe_solution_server::config::{AuthConfig, OtaConfig};
use probe_solution_server::connect_and_migrate;
use serde_json::{Value, json};
use tokio::sync::OnceCell;
use tower::ServiceExt as _;

static TOKEN: OnceCell<String> = OnceCell::const_new();

/// A Bearer access token for a seeded Administrator, cached for the test binary.
/// Requires `TEST_DATABASE_URL` (callers already gate on it before use).
pub async fn auth_token() -> String {
    TOKEN.get_or_init(mint_admin_token).await.clone()
}

async fn mint_admin_token() -> String {
    let url = std::env::var("TEST_DATABASE_URL").expect("TEST_DATABASE_URL set");
    let pool = connect_and_migrate(&url).await.expect("connect + migrate");

    // Low bcrypt cost keeps the seed fast; `verify` reads the cost from the hash.
    let hash = bcrypt::hash("test-admin-pw", 4).expect("hash admin pw");
    sqlx::query(
        "INSERT INTO users (username, password_hash, role)
         VALUES ('test-admin', $1, 'Administrator')
         ON CONFLICT (username) DO UPDATE
           SET password_hash = EXCLUDED.password_hash, state = 'Active',
               failed_login_count = 0, locked_until = NULL",
    )
    .bind(&hash)
    .execute(&pool)
    .await
    .expect("seed admin");

    let app: Router = build_router(AppState {
        pool,
        ota: OtaConfig::for_tests(std::env::temp_dir()),
        auth: AuthConfig::for_tests(),
    });
    let request = Request::builder()
        .method("POST")
        .uri("/api/v1/auth/login")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({ "username": "test-admin", "password": "test-admin-pw" }).to_string(),
        ))
        .unwrap();
    let response = app.oneshot(request).await.unwrap();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let value: Value = serde_json::from_slice(&bytes).expect("login json");
    value["access_token"]
        .as_str()
        .expect("access_token present")
        .to_owned()
}
