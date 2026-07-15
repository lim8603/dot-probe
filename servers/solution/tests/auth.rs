//! Users + auth integration test (TASK-136).
//!
//! Drives user CRUD, login/refresh/me, and the account-lock policy end-to-end
//! against a live `PostgreSQL` database via tower's `oneshot`. Gated on
//! `TEST_DATABASE_URL`: if unset, the tests skip (so `cargo test --workspace`
//! stays green without a database).
//!
//! Usernames are randomized because delete is logical (BR-SOL-05) — a fixed
//! name would stay taken across re-runs.
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution
//! cargo test -p probe-solution-server --test auth
//! ```

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt as _;
use probe_solution_server::app::{AppState, build_router};
use probe_solution_server::config::{AuthConfig, OtaConfig};
use probe_solution_server::connect_and_migrate;
use serde_json::{Value, json};
use tower::ServiceExt as _; // for `oneshot`
use uuid::Uuid;

mod common;

async fn router() -> Option<Router> {
    let url = std::env::var("TEST_DATABASE_URL").ok()?;
    let pool = connect_and_migrate(&url)
        .await
        .expect("connect + migrate test database");
    Some(build_router(AppState {
        pool,
        ota: OtaConfig::for_tests(std::env::temp_dir()),
        auth: AuthConfig::for_tests(),
    }))
}

/// Send a request, optionally with a Bearer token; returns (status, json body).
async fn send(
    app: &Router,
    method: &str,
    uri: &str,
    body: Option<Value>,
    token: Option<&str>,
) -> (StatusCode, Value) {
    let mut request = Request::builder().method(method).uri(uri);
    if let Some(tok) = token {
        request = request.header("authorization", format!("Bearer {tok}"));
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
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let value = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    };
    (status, value)
}

/// Create a user (as an administrator — the endpoint is admin-gated), returning
/// its id.
async fn create_user(app: &Router, username: &str, password: &str, role: &str) -> String {
    let admin = common::auth_token().await;
    let (status, body) = send(
        app,
        "POST",
        "/api/v1/users",
        Some(json!({ "username": username, "password": password, "role": role })),
        Some(&admin),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "create user: {body}");
    // The password hash must never be serialized back out.
    assert!(body.get("password_hash").is_none(), "hash leaked: {body}");
    assert!(body.get("password").is_none(), "password leaked: {body}");
    body["id"].as_str().expect("id").to_owned()
}

#[tokio::test]
async fn login_refresh_and_me() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let username = format!("login-{}", Uuid::new_v4());
    let id = create_user(&app, &username, "s3cret-pw", "Operator").await;

    // /me without a token -> 401.
    let (status, _) = send(&app, "GET", "/api/v1/auth/me", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Wrong password -> 401.
    let (status, _) = send(
        &app,
        "POST",
        "/api/v1/auth/login",
        Some(json!({ "username": username, "password": "wrong" })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Correct password -> tokens.
    let (status, tokens) = send(
        &app,
        "POST",
        "/api/v1/auth/login",
        Some(json!({ "username": username, "password": "s3cret-pw" })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "login: {tokens}");
    let access = tokens["access_token"].as_str().expect("access").to_owned();
    let refresh = tokens["refresh_token"]
        .as_str()
        .expect("refresh")
        .to_owned();
    assert_eq!(tokens["token_type"], "Bearer");

    // /me with the access token -> identity.
    let (status, me) = send(&app, "GET", "/api/v1/auth/me", None, Some(&access)).await;
    assert_eq!(status, StatusCode::OK, "me: {me}");
    assert_eq!(me["user_id"], id);
    assert_eq!(me["role"], "Operator");

    // Refresh -> a fresh, working access token.
    let (status, refreshed) = send(
        &app,
        "POST",
        "/api/v1/auth/refresh",
        Some(json!({ "refresh_token": refresh })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "refresh: {refreshed}");
    let access2 = refreshed["access_token"].as_str().expect("access2");
    let (status, _) = send(&app, "GET", "/api/v1/auth/me", None, Some(access2)).await;
    assert_eq!(status, StatusCode::OK);

    // An access token is not a refresh token.
    let (status, _) = send(
        &app,
        "POST",
        "/api/v1/auth/refresh",
        Some(json!({ "refresh_token": access })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Cleanup (logical delete).
    send(&app, "DELETE", &format!("/api/v1/users/{id}"), None, None).await;
}

#[tokio::test]
async fn account_locks_after_repeated_failures() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let username = format!("lock-{}", Uuid::new_v4());
    let id = create_user(&app, &username, "right-pw", "Manager").await;

    // for_tests policy locks at 5 consecutive failures. The first four are 401,
    // the fifth trips the lock -> 423.
    for attempt in 1..=5 {
        let (status, _) = send(
            &app,
            "POST",
            "/api/v1/auth/login",
            Some(json!({ "username": username, "password": "nope" })),
            None,
        )
        .await;
        let expected = if attempt < 5 {
            StatusCode::UNAUTHORIZED
        } else {
            StatusCode::LOCKED
        };
        assert_eq!(status, expected, "attempt {attempt}");
    }

    // Even the correct password is refused while locked.
    let (status, _) = send(
        &app,
        "POST",
        "/api/v1/auth/login",
        Some(json!({ "username": username, "password": "right-pw" })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::LOCKED);

    send(&app, "DELETE", &format!("/api/v1/users/{id}"), None, None).await;
}

#[tokio::test]
async fn duplicate_username_and_bad_role() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let admin = common::auth_token().await;
    let username = format!("dup-{}", Uuid::new_v4());
    let id = create_user(&app, &username, "pw123456", "Developer").await;

    // Same username -> unique violation -> 409.
    let (status, _) = send(
        &app,
        "POST",
        "/api/v1/users",
        Some(json!({ "username": username, "password": "pw123456", "role": "Developer" })),
        Some(&admin),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Unknown role -> 422.
    let (status, _) = send(
        &app,
        "POST",
        "/api/v1/users",
        Some(json!({ "username": format!("role-{}", Uuid::new_v4()), "password": "pw123456", "role": "Wizard" })),
        Some(&admin),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // Password shorter than the minimum -> 422.
    let (status, _) = send(
        &app,
        "POST",
        "/api/v1/users",
        Some(json!({ "username": format!("short-{}", Uuid::new_v4()), "password": "short", "role": "Operator" })),
        Some(&admin),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    send(
        &app,
        "DELETE",
        &format!("/api/v1/users/{id}"),
        None,
        Some(&admin),
    )
    .await;
}

#[tokio::test]
async fn user_management_requires_auth_and_admin() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    // Unauthenticated create -> 401 (gated).
    let (status, _) = send(
        &app,
        "POST",
        "/api/v1/users",
        Some(json!({ "username": "nope", "password": "pw123456", "role": "Operator" })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // An authenticated non-admin (Operator) cannot create users -> 403.
    let opname = format!("op-{}", Uuid::new_v4());
    let op_id = create_user(&app, &opname, "operator-pw", "Operator").await;
    let (status, tokens) = send(
        &app,
        "POST",
        "/api/v1/auth/login",
        Some(json!({ "username": opname, "password": "operator-pw" })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let op_token = tokens["access_token"].as_str().unwrap().to_owned();

    let (status, _) = send(
        &app,
        "POST",
        "/api/v1/users",
        Some(json!({ "username": "escalate", "password": "pw123456", "role": "Administrator" })),
        Some(&op_token),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let admin = common::auth_token().await;
    send(
        &app,
        "DELETE",
        &format!("/api/v1/users/{op_id}"),
        None,
        Some(&admin),
    )
    .await;
}

#[tokio::test]
async fn refresh_is_blocked_while_locked() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let username = format!("lockref-{}", Uuid::new_v4());
    let id = create_user(&app, &username, "right-pw", "Operator").await;

    // Log in first to obtain a valid refresh token.
    let (_, tokens) = send(
        &app,
        "POST",
        "/api/v1/auth/login",
        Some(json!({ "username": username, "password": "right-pw" })),
        None,
    )
    .await;
    let refresh = tokens["refresh_token"].as_str().unwrap().to_owned();

    // Trip the lock with repeated wrong passwords.
    for _ in 0..5 {
        send(
            &app,
            "POST",
            "/api/v1/auth/login",
            Some(json!({ "username": username, "password": "nope" })),
            None,
        )
        .await;
    }

    // The pre-lock refresh token must not mint new tokens while locked -> 423.
    let (status, _) = send(
        &app,
        "POST",
        "/api/v1/auth/refresh",
        Some(json!({ "refresh_token": refresh })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::LOCKED);

    let admin = common::auth_token().await;
    send(
        &app,
        "DELETE",
        &format!("/api/v1/users/{id}"),
        None,
        Some(&admin),
    )
    .await;
}

#[tokio::test]
async fn update_cannot_revive_deleted_user() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let admin = common::auth_token().await;
    let username = format!("del-{}", Uuid::new_v4());
    let id = create_user(&app, &username, "pw123456", "Operator").await;

    // Logical delete.
    let (status, _) = send(
        &app,
        "DELETE",
        &format!("/api/v1/users/{id}"),
        None,
        Some(&admin),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    // A PUT must not resurrect the deleted row -> 404 (BR-SOL-05).
    let (status, _) = send(
        &app,
        "PUT",
        &format!("/api/v1/users/{id}"),
        Some(json!({ "username": username, "role": "Administrator", "password": "pw123456" })),
        Some(&admin),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// The bootstrap seeder must be a no-op while an active `Administrator`
/// exists (TASK-058B) — otherwise renaming the bootstrap account would let a
/// restart silently resurrect a default-credential admin. `common::auth_token`
/// guarantees the shared DB already has an active administrator (`test-admin`).
#[tokio::test]
async fn bootstrap_admin_noops_while_an_active_admin_exists() {
    let Some(_app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let _admin = common::auth_token().await;
    let url = std::env::var("TEST_DATABASE_URL").unwrap();
    let pool = connect_and_migrate(&url).await.expect("connect");

    let count = || async {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM users")
            .fetch_one(&pool)
            .await
            .expect("count users")
    };
    let before = count().await;
    probe_solution_server::ensure_bootstrap_admin(&pool)
        .await
        .expect("bootstrap admin");
    assert_eq!(
        before,
        count().await,
        "seeder must not create rows while an active admin exists"
    );
}

/// Usernames colliding with the bootstrap admin or a role name are rejected
/// with 422 on create and on rename, case-insensitively — but a row that
/// already holds a reserved name may keep it EXACTLY as-is (TASK-058B): a
/// case-changed variant is a real rename (login + unique index are
/// case-sensitive) and must be rejected too.
#[tokio::test]
async fn reserved_usernames_are_rejected() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let admin = common::auth_token().await;

    for reserved in ["admin", "ADMIN", "Administrator", "developer", "Manager"] {
        let (status, body) = send(
            &app,
            "POST",
            "/api/v1/users",
            Some(json!({ "username": reserved, "password": "pw123456", "role": "Operator" })),
            Some(&admin),
        )
        .await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "create '{reserved}': {body}"
        );
    }

    // Renaming an existing user TO a reserved name is rejected too.
    let username = format!("rsv-{}", Uuid::new_v4());
    let id = create_user(&app, &username, "pw123456", "Operator").await;
    let (status, body) = send(
        &app,
        "PUT",
        &format!("/api/v1/users/{id}"),
        Some(json!({ "username": "Operator", "role": "Operator" })),
        Some(&admin),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "rename: {body}");

    // A row that already holds the reserved name (seeded like the bootstrap
    // path, via SQL) may keep it — same-name PUT must succeed, otherwise its
    // password could never rotate. A case-changed variant must be rejected.
    let url = std::env::var("TEST_DATABASE_URL").unwrap();
    let pool = connect_and_migrate(&url).await.expect("connect");
    sqlx::query(
        "INSERT INTO users (username, password_hash, role)
         VALUES ('admin', 'not-a-real-hash', 'Administrator')
         ON CONFLICT (username) DO NOTHING",
    )
    .execute(&pool)
    .await
    .expect("seed reserved-name row");
    let boot_id: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE username = 'admin'")
        .fetch_one(&pool)
        .await
        .expect("query admin id");
    let (status, body) = send(
        &app,
        "PUT",
        &format!("/api/v1/users/{boot_id}"),
        Some(json!({ "username": "admin", "role": "Administrator" })),
        Some(&admin),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "same-name keep: {body}");
    let (status, body) = send(
        &app,
        "PUT",
        &format!("/api/v1/users/{boot_id}"),
        Some(json!({ "username": "ADMIN", "role": "Administrator" })),
        Some(&admin),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "case-changed rename must be rejected: {body}"
    );

    send(
        &app,
        "DELETE",
        &format!("/api/v1/users/{id}"),
        None,
        Some(&admin),
    )
    .await;
}
