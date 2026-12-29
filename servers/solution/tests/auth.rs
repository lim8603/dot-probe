//! Users and auth integration tests.
//!
//! Drives user CRUD, login/refresh/me, and the account-lock policy end-to-end
//! against a live `PostgreSQL` database via tower's `oneshot`. Gated on
//! `TEST_DATABASE_URL`: if unset, the tests skip (so `cargo test --workspace`
//! stays green without a database).
//!
//! Usernames are randomized because delete is logical (BR-SOL-05): a fixed
//! name would stay taken across re-runs. They are minted by [`common::name`]
//! so they land in this suite's namespace and the fixture reclaims them on the
//! next run; building one by hand would leak.
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution_test
//! export PROBE_REQUIRE_DB=1
//! cargo test -p probe-solution-server --test auth
//! ```
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use axum::Router;
use axum::http::StatusCode;
use probe_auth::TokenVerifier;
use probe_solution_server::config::AuthConfig;
use probe_solution_server::connect_and_migrate;
use serde_json::{Value, json};
use uuid::Uuid;

mod common;
use common::{Fixture, router};

/// Send a request, optionally with a Bearer token; returns (status, json body).
/// (Auth tests exercise both authenticated and anonymous sides, so the token
/// stays an explicit parameter rather than defaulting to the admin.)
async fn send(
    app: &Router,
    method: &str,
    uri: &str,
    body: Option<Value>,
    token: Option<&str>,
) -> (StatusCode, Value) {
    let reply = common::request(
        app,
        method,
        uri,
        body,
        common::Opts {
            token,
            ..common::Opts::default()
        },
    )
    .await;
    (reply.status, reply.body)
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
    let username = common::name("login");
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

    // The fleet's token comes with every pair, and opens nothing here: the
    // console sends it to fleet addresses that master data names.
    for answer in [&tokens, &refreshed] {
        let fleet = answer["fleet_token"].as_str().expect("fleet_token");
        let (status, _) = send(&app, "GET", "/api/v1/auth/me", None, Some(fleet)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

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
    let username = common::name("lock");
    let id = create_user(&app, &username, "right-pw", "Manager").await;

    // for_tests policy locks at 5 consecutive failures. The first four are 401,
    // the fifth trips the lock -> 423.
    for attempt in 1..=5 {
        let (status, body) = send(
            &app,
            "POST",
            "/api/v1/auth/login",
            Some(json!({ "username": username, "password": "nope" })),
            None,
        )
        .await;
        let (expected, code) = if attempt < 5 {
            (StatusCode::UNAUTHORIZED, "auth.invalid_credentials")
        } else {
            (StatusCode::LOCKED, "account.locked_after_failures")
        };
        assert_eq!(status, expected, "attempt {attempt}");
        assert_eq!(body["reason_code"], code, "attempt {attempt}: {body}");
    }

    // Even the correct password is refused while locked.
    let (status, body) = send(
        &app,
        "POST",
        "/api/v1/auth/login",
        Some(json!({ "username": username, "password": "right-pw" })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::LOCKED);
    assert_eq!(body["reason_code"], "account.locked", "{body}");

    // A name no account has answers like a wrong password.
    let (status, body) = send(
        &app,
        "POST",
        "/api/v1/auth/login",
        Some(json!({ "username": common::name("nobody"), "password": "nope" })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["reason_code"], "auth.invalid_credentials", "{body}");

    send(&app, "DELETE", &format!("/api/v1/users/{id}"), None, None).await;
}

#[tokio::test]
async fn duplicate_username_and_bad_role() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let admin = common::auth_token().await;
    let username = common::name("dup");
    let id = create_user(&app, &username, "pw123456", "Manager").await;

    // Same username -> unique violation -> 409, named for what is taken.
    let (status, body) = send(
        &app,
        "POST",
        "/api/v1/users",
        Some(json!({ "username": username, "password": "pw123456", "role": "Manager" })),
        Some(&admin),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["reason_code"], "user.username_taken", "{body}");

    // Unknown role -> 422.
    let (status, _) = send(
        &app,
        "POST",
        "/api/v1/users",
        Some(json!({ "username": common::name("role"), "password": "pw123456", "role": "Wizard" })),
        Some(&admin),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // Password shorter than the minimum -> 422.
    let (status, body) = send(
        &app,
        "POST",
        "/api/v1/users",
        Some(json!({ "username": common::name("short"), "password": "short", "role": "Operator" })),
        Some(&admin),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["reason_code"], "user.password_too_short", "{body}");
    assert_eq!(body["reason_params"]["min"], "8", "{body}");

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
    let opname = common::name("op");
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

    let (status, body) = send(
        &app,
        "POST",
        "/api/v1/users",
        Some(json!({ "username": "escalate", "password": "pw123456", "role": "Administrator" })),
        Some(&op_token),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["reason_code"], "permission.user_management", "{body}");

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
    let username = common::name("lockref");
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
    let username = common::name("del");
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

/// An account carries an optional free-text note: kept trimmed, blank or
/// `null` as none, and refused past its length.
#[tokio::test]
async fn an_account_carries_an_optional_note() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let admin = common::auth_token().await;
    let username = common::name("note");
    let (status, created) = send(
        &app,
        "POST",
        "/api/v1/users",
        Some(json!({
            "username": username, "password": "pw123456", "role": "Operator",
            "note": "  night shift lead  ",
        })),
        Some(&admin),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {created}");
    assert_eq!(created["note"], "night shift lead");
    let path = format!("/api/v1/users/{}", created["id"].as_str().unwrap());

    let put = |note: Value| {
        send(
            &app,
            "PUT",
            &path,
            Some(json!({ "username": username, "role": "Operator", "note": note })),
            Some(&admin),
        )
    };
    let (status, body) = put(json!("x".repeat(1_001))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");
    let (status, body) = put(json!("   ")).await;
    assert_eq!(status, StatusCode::OK, "body = {body}");
    assert_eq!(body["note"], Value::Null, "blank is none");

    // PUT replaces the account: a note left out is cleared, as `null` is.
    let (status, body) = put(json!("night shift lead")).await;
    assert_eq!(status, StatusCode::OK, "body = {body}");
    assert_eq!(body["note"], "night shift lead");
    let (status, body) = send(
        &app,
        "PUT",
        &path,
        Some(json!({ "username": username, "role": "Operator" })),
        Some(&admin),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {body}");
    assert_eq!(body["note"], Value::Null, "left out is cleared");
}

/// The bootstrap seeder must be a no-op while an active `Administrator`
/// exists; otherwise renaming the bootstrap account would let a restart
/// silently resurrect a default-credential admin. The administrator here is
/// seeded under a non-default name, as after such a rename.
///
/// This also pins the developer seat's gate: it rides the admin gate, so a
/// database past first boot gains **no** `developer` account; otherwise every
/// restart of an established deployment would mint default credentials.
///
/// Runs on a database of its own: the assertion is about every row in `users`,
/// which sibling binaries write to concurrently on the shared database.
#[tokio::test]
async fn bootstrap_seeder_noops_while_an_active_admin_exists() {
    let Some(db) = common::scratch_database().await else {
        return;
    };
    sqlx::query(
        "INSERT INTO users (username, password_hash, role)
         VALUES ('renamed-admin', 'x', 'Administrator')",
    )
    .execute(&db.pool)
    .await
    .expect("seed an administrator");

    probe_solution_server::ensure_bootstrap_accounts(&db.pool)
        .await
        .expect("bootstrap accounts");
    let users: Vec<String> = sqlx::query_scalar("SELECT username FROM users")
        .fetch_all(&db.pool)
        .await
        .expect("read users");
    assert_eq!(
        users,
        vec!["renamed-admin".to_owned()],
        "seeder must not create rows while an active admin exists"
    );
}

/// First boot seeds **both** seats: `admin`/Administrator and
/// `developer`/Developer.
///
/// Needs a database of its own: the gate is "no active administrator", and the
/// shared test database cannot be put into that state without wrecking every
/// other test in the suite.
#[tokio::test]
async fn first_boot_seeds_both_bootstrap_seats() {
    let Some(db) = common::scratch_database().await else {
        return;
    };
    probe_solution_server::ensure_bootstrap_accounts(&db.pool)
        .await
        .expect("bootstrap accounts");
    let seats: Vec<(String, String)> =
        sqlx::query_as("SELECT username, role FROM users ORDER BY role")
            .fetch_all(&db.pool)
            .await
            .expect("read the seeded seats");

    assert_eq!(
        seats,
        vec![
            ("admin".to_owned(), "Administrator".to_owned()),
            ("developer".to_owned(), "Developer".to_owned()),
        ],
        "first boot must seed the administrator and developer seats together"
    );
}

/// A role is handed out only by someone at or above it, and an account is
/// edited only by someone at or above its rung. An Administrator gets 403
/// minting, editing, re-passwording, locking or deleting a Developer, while a
/// Developer may mint and edit one; once demoted to Operator the account is back
/// within the Administrator's reach.
#[tokio::test]
async fn role_assignment_stays_within_actor_reach() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let admin = common::auth_token().await;
    let developer = common::developer_token().await;
    let username = common::name("reach");
    let mint = json!({ "username": username, "password": "pw123456", "role": "Developer" });

    let (status, body) = send(
        &app,
        "POST",
        "/api/v1/users",
        Some(mint.clone()),
        Some(&admin),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "admin minting a developer: {body}"
    );
    let (status, body) = send(&app, "POST", "/api/v1/users", Some(mint), Some(&developer)).await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "developer minting a developer: {body}"
    );
    let id = body["id"].as_str().expect("id").to_owned();
    let uri = format!("/api/v1/users/{id}");

    // Password, lock and delete act on the account too — an Administrator
    // resetting a Developer's password would otherwise sign in as one.
    for (method, path, body, code) in [
        (
            "PUT",
            format!("{uri}/password"),
            Some(json!({ "password": "pw654321" })),
            "permission.set_password",
        ),
        (
            "PUT",
            format!("{uri}/lock"),
            Some(json!({ "locked": true })),
            "permission.lock_account",
        ),
        ("DELETE", uri.clone(), None, "permission.delete_account"),
    ] {
        let (status, resp) = send(&app, method, &path, body, Some(&admin)).await;
        assert_eq!(
            status,
            StatusCode::FORBIDDEN,
            "admin {method} {path} on a developer: {resp}"
        );
        assert_eq!(resp["reason_code"], code, "{resp}");
    }

    // Editing an account above one's own rung is refused even when the new
    // role would be within reach — that is the demotion hole.
    let demote = json!({ "username": username, "role": "Operator" });
    let (status, body) = send(&app, "PUT", &uri, Some(demote.clone()), Some(&admin)).await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "admin demoting a developer: {body}"
    );
    let (status, body) = send(&app, "PUT", &uri, Some(demote), Some(&developer)).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "developer demoting a developer: {body}"
    );

    // Now an Operator: back within the administrator's reach.
    let promote = json!({ "username": username, "role": "Manager" });
    let (status, body) = send(&app, "PUT", &uri, Some(promote), Some(&admin)).await;
    assert_eq!(status, StatusCode::OK, "admin editing an operator: {body}");

    send(&app, "DELETE", &uri, None, Some(&admin)).await;
}

/// Usernames colliding with the bootstrap admin or a role name are rejected
/// with 422 on create and on rename, case-insensitively, but a row that
/// already holds a reserved name may keep it EXACTLY as-is: a case-changed
/// variant is a real rename (login and the unique index are case-sensitive)
/// and must be rejected too.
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
        assert_eq!(body["reason_code"], "user.username_reserved", "{body}");
    }

    // Renaming an existing user TO a reserved name is rejected too.
    let username = common::name("rsv");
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

/// A person's console language is kept on their record: the next sign-in and `/me` carry
/// it, a refresh leaves it alone, and only the console's languages are taken.
#[tokio::test]
async fn a_user_keeps_the_language_they_chose() {
    let Some(app) = router().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let username = common::name("lang");
    create_user(&app, &username, "s3cret-pw", "Operator").await;
    let login = || {
        send(
            &app,
            "POST",
            "/api/v1/auth/login",
            Some(json!({ "username": username, "password": "s3cret-pw" })),
            None,
        )
    };

    let (_, tokens) = login().await;
    assert!(tokens.get("language").is_none(), "never chosen: {tokens}");
    let access = tokens["access_token"].as_str().expect("access").to_owned();

    let (status, _) = send(
        &app,
        "PUT",
        "/api/v1/auth/me/language",
        Some(json!({ "language": "en" })),
        Some(&access),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, me) = send(&app, "GET", "/api/v1/auth/me", None, Some(&access)).await;
    assert_eq!(me["language"], "en");
    let (_, again) = login().await;
    assert_eq!(again["language"], "en");

    let (status, _) = send(
        &app,
        "PUT",
        "/api/v1/auth/me/language",
        Some(json!({ "language": "fr" })),
        Some(&access),
    )
    .await;
    assert!(status.is_client_error(), "{status}");
    let (status, _) = send(
        &app,
        "PUT",
        "/api/v1/auth/me/language",
        Some(json!({ "language": "en" })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

/// What a setting's row reads as: its value, and whether anyone saved it.
async fn setting(app: &Router, token: &str, key: &str) -> (Value, bool) {
    let uri = format!("/api/v1/settings/{key}");
    let (status, body) = send(app, "GET", &uri, None, Some(token)).await;
    assert_eq!(status, StatusCode::OK, "{key}: {body}");
    (body["value"].clone(), !body["updated_at"].is_null())
}

/// Saves `value` under `key` as `token`'s holder; returns the status.
async fn set(app: &Router, token: &str, key: &str, value: Value) -> StatusCode {
    let uri = format!("/api/v1/settings/{key}");
    let body = json!({ "value": value });
    send(app, "PUT", &uri, Some(body), Some(token)).await.0
}

async fn login(app: &Router, username: &str, password: &str) -> (StatusCode, Value) {
    let body = json!({ "username": username, "password": password });
    send(app, "POST", "/api/v1/auth/login", Some(body), None).await
}

/// How long the token in `field` of a sign-in's answer lasts, in seconds.
fn lifetime(tokens: &Value, field: &str) -> i64 {
    let secret = AuthConfig::for_tests().secret;
    let claims = TokenVerifier::from_secret(&secret)
        .requiring_iat()
        .decode(tokens[field].as_str().expect("a token"))
        .expect("a valid token");
    claims.exp - claims.iat
}

/// Sign-in settings a host gave its server, some outside the console's ranges.
fn host_sign_in() -> AuthConfig {
    AuthConfig {
        max_failed_logins: 4,
        lock_duration_secs: 30,
        access_ttl_secs: 7_000,
        refresh_ttl_secs: 9_000,
        ..AuthConfig::for_tests()
    }
}

/// Sign-in settings nobody saved are listed as the host gave them, with the range
/// a saved one must keep to.
#[tokio::test]
async fn unsaved_sign_in_settings_read_as_the_hosts() {
    let Some((Fixture { pool, .. }, _db)) = common::scratch_fixture().await else {
        return;
    };
    let app = common::router_with_auth(pool.clone(), host_sign_in());
    let admin = common::auth_token().await;
    let (_, all) = send(&app, "GET", "/api/v1/settings", None, Some(&admin)).await;
    let listed = |key: &str| {
        let rows = all.as_array().expect("a list");
        rows.iter().find(|s| s["key"] == key).cloned()
    };
    for (key, value, range) in [
        ("auth.max_failed_logins", 4, (3, 20, 5)),
        ("auth.lock_duration_secs", 30, (60, 86_400, 900)),
        ("auth.access_ttl_secs", 7_000, (300, 3_600, 900)),
        ("auth.refresh_ttl_secs", 9_000, (7_200, 2_592_000, 604_800)),
    ] {
        let row = listed(key).unwrap_or_else(|| panic!("{key} is not listed"));
        let (min, max, default) = range;
        assert_eq!(row["value"], value, "{row}");
        assert_eq!(row["updated_at"], Value::Null, "{row}");
        assert_eq!(
            row["range"],
            json!({ "min": min, "max": max, "default": default }),
            "{row}"
        );
        for refused in [min - 1, max + 1, 0] {
            let status = set(&app, &admin, key, json!(refused)).await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{key} {refused}");
        }
    }
    assert_eq!(
        listed("clock.warn_ms").expect("seeded")["range"],
        Value::Null
    );
    pool.close().await;
}

/// A sign-in setting an administrator saves stands over the host's from the next
/// sign-in and after a restart. A shorter lifetime leaves the tokens already
/// issued as they are, so whoever saves it is not signed out by it.
#[tokio::test]
async fn saved_sign_in_settings_stand_over_the_hosts() {
    let Some((Fixture { pool, .. }, _db)) = common::scratch_fixture().await else {
        return;
    };
    let app = common::router_with_auth(pool.clone(), host_sign_in());
    let admin = common::auth_token().await;
    let (first, second) = (common::name("first"), common::name("second"));
    create_user(&app, &first, "right-pw", "Manager").await;
    create_user(&app, &second, "right-pw", "Manager").await;
    let (_, before) = login(&app, &first, "right-pw").await;
    assert_eq!(before["expires_in"], 7_000);
    assert_eq!(lifetime(&before, "refresh_token"), 9_000);
    let manager = before["access_token"].as_str().expect("a token");
    let status = set(&app, manager, "auth.max_failed_logins", json!(3)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    for (key, value) in [
        ("auth.max_failed_logins", 3),
        ("auth.lock_duration_secs", 600),
        ("auth.access_ttl_secs", 300),
        ("auth.refresh_ttl_secs", 7_200),
    ] {
        let status = set(&app, &admin, key, json!(value)).await;
        assert_eq!(status, StatusCode::OK, "{key}");
    }
    let (_, after) = login(&app, &first, "right-pw").await;
    assert_eq!(after["expires_in"], 300);
    assert_eq!(lifetime(&after, "access_token"), 300);
    assert_eq!(lifetime(&after, "fleet_token"), 300);
    assert_eq!(lifetime(&after, "refresh_token"), 7_200);
    let (status, _) = send(&app, "GET", "/api/v1/auth/me", None, Some(manager)).await;
    assert_eq!(status, StatusCode::OK, "an earlier token stays good");
    let body = json!({ "refresh_token": before["refresh_token"] });
    let (status, renewed) = send(&app, "POST", "/api/v1/auth/refresh", Some(body), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(lifetime(&renewed, "refresh_token"), 7_200);

    let restarted = common::router_with_auth(pool.clone(), host_sign_in());
    assert_eq!(
        setting(&restarted, &admin, "auth.max_failed_logins").await,
        (json!(3), true)
    );
    for expected in [
        StatusCode::UNAUTHORIZED,
        StatusCode::UNAUTHORIZED,
        StatusCode::LOCKED,
    ] {
        assert_eq!(login(&restarted, &first, "nope").await.0, expected);
    }
    let until: chrono::DateTime<chrono::Utc> =
        sqlx::query_scalar("SELECT locked_until FROM users WHERE username = $1")
            .bind(&first)
            .fetch_one(&pool)
            .await
            .expect("locked");
    // By the server's clock, which set it: the database's may be some way off.
    let left = (until - chrono::Utc::now()).as_seconds_f64();
    assert!((500.0..=600.0).contains(&left), "locked for {left} s");

    // Rows no save could have written: the host's hold, and the lock with them.
    sqlx::query(
        "UPDATE solution_settings SET value = '0' \
          WHERE key IN ('auth.max_failed_logins', 'auth.lock_duration_secs')",
    )
    .execute(&pool)
    .await
    .expect("write by hand");
    for expected in [
        StatusCode::UNAUTHORIZED,
        StatusCode::UNAUTHORIZED,
        StatusCode::UNAUTHORIZED,
        StatusCode::LOCKED,
    ] {
        assert_eq!(login(&restarted, &second, "nope").await.0, expected);
    }
    pool.close().await;
}

/// Who changed a setting, and from what to what, is on record.
#[tokio::test]
async fn a_setting_that_is_saved_leaves_a_trail() {
    let Some((Fixture { pool, .. }, _db)) = common::scratch_fixture().await else {
        return;
    };
    let app = common::router_with_auth(pool.clone(), host_sign_in());
    let admin = common::auth_token().await;
    for value in [3, 7] {
        let status = set(&app, &admin, "auth.max_failed_logins", json!(value)).await;
        assert_eq!(status, StatusCode::OK);
    }
    let trail: Vec<Value> = sqlx::query_scalar(
        "SELECT detail FROM audit_log
          WHERE action = 'setting.set' AND target_type = 'setting' AND user_id IS NOT NULL
          ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .expect("trail");
    assert_eq!(
        trail,
        [
            json!({ "key": "auth.max_failed_logins", "before": null, "after": 3 }),
            json!({ "key": "auth.max_failed_logins", "before": 3, "after": 7 }),
        ]
    );
    pool.close().await;
}

/// One who has no account asks for it, is told to wait at login, and signs in once an
/// administrator gave it a role.
#[tokio::test]
async fn an_account_that_signed_up_signs_in_once_it_is_activated() {
    let Some(fx) = common::fixture().await else {
        return;
    };
    let app = fx.app.clone();
    let admin = common::auth_token().await;
    let name = common::name("signup");
    let ask = json!({ "username": name, "password": "longenough", "contact": " ext. 12 " });
    let (status, body) = send(&app, "POST", "/api/v1/auth/signup", Some(ask.clone()), None).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body, json!({ "username": name }), "nothing else is told");
    let (status, body) = send(&app, "POST", "/api/v1/auth/signup", Some(ask), None).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["reason_code"], "user.username_taken");

    let (status, body) = login(&app, &name, "wrong password").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["reason_code"], "auth.invalid_credentials");
    let (status, body) = login(&app, &name, "longenough").await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["reason_code"], "auth.awaiting_activation");

    let uri = format!("/api/v1/users?filter[username]={name}&filter[state]=Inactive");
    let (_, listed) = send(&app, "GET", &uri, None, Some(&admin)).await;
    let row = &listed["items"][0];
    assert_eq!(row["contact"], "ext. 12");
    let one = format!("/api/v1/users/{}", row["id"].as_str().unwrap());
    // Whoever has an account sees that someone waits, not what they wrote to the administrators.
    let manager = common::role_token(&fx, "reads-signups", "Manager").await;
    let (_, listed) = send(&app, "GET", &uri, None, Some(&manager)).await;
    assert_eq!(listed["items"][0]["username"], name);
    assert_eq!(listed["items"][0]["contact"], Value::Null);
    let (_, read) = send(&app, "GET", &one, None, Some(&manager)).await;
    assert_eq!(read["contact"], Value::Null);
    for (part, body) in [
        ("password", json!({ "password": "another-one" })),
        ("lock", json!({ "locked": true })),
    ] {
        let uri = format!("{one}/{part}");
        let (status, body) = send(&app, "PUT", &uri, Some(body), Some(&admin)).await;
        assert_eq!(status, StatusCode::CONFLICT, "{part}: {body}");
        assert_eq!(body["reason_code"], "user.awaiting_activation");
    }
    let change = json!({ "username": name, "role": "Administrator" });
    let (status, body) = send(&app, "PUT", &one, Some(change), Some(&admin)).await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "its role is given by the activation"
    );
    assert_eq!(body["reason_code"], "user.awaiting_activation");

    let activation = format!("{one}/activation");
    let given = |role: &str| Some(json!({ "role": role, "organization_id": null }));
    let (status, _) = send(&app, "PUT", &activation, given("Manager"), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, body) = send(&app, "PUT", &activation, given("Developer"), Some(&admin)).await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "out of an administrator's reach: {body}"
    );
    let (status, body) = send(&app, "PUT", &activation, given("Manager"), Some(&admin)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        (&body["state"], &body["role"]),
        (&json!("Active"), &json!("Manager"))
    );
    let (status, body) = login(&app, &name, "longenough").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["role"], "Manager");
    let (status, body) = send(&app, "PUT", &activation, given("Operator"), Some(&admin)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["reason_code"], "user.not_awaiting_activation");
}

/// Turned down, an account that signed up leaves its name to the next one who asks, though it
/// failed to sign in meanwhile.
#[tokio::test]
async fn an_account_turned_down_leaves_its_name() {
    let Some(fx) = common::fixture().await else {
        return;
    };
    let app = fx.app.clone();
    let admin = common::auth_token().await;
    let name = common::name("refused");
    let ask = json!({ "username": name, "password": "longenough" });
    for _ in 0..2 {
        let (status, body) =
            send(&app, "POST", "/api/v1/auth/signup", Some(ask.clone()), None).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        login(&app, &name, "wrong password").await;
        let id: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE username = $1")
            .bind(&name)
            .fetch_one(&fx.pool)
            .await
            .unwrap();
        let uri = format!("/api/v1/users/{id}");
        let (status, body) = send(&app, "DELETE", &uri, None, Some(&admin)).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
        let trail: Vec<String> =
            sqlx::query_scalar("SELECT action FROM audit_log WHERE target_id = $1 ORDER BY id")
                .bind(id)
                .fetch_all(&fx.pool)
                .await
                .unwrap();
        assert_eq!(
            trail,
            ["user.signup", "auth.login_failed", "user.signup_refuse"]
        );
    }
}

/// What nobody could sign in with is refused, and so is one more account than may wait.
#[tokio::test]
async fn signing_up_is_refused_for_a_useless_name_and_past_the_accounts_that_may_wait() {
    let Some((fx, _db)) = common::scratch_fixture().await else {
        return;
    };
    let app = fx.app.clone();
    let ask = async |name: &str, password: &str| {
        let body = json!({ "username": name, "password": password });
        let (status, body) = send(&app, "POST", "/api/v1/auth/signup", Some(body), None).await;
        (
            status,
            body["reason_code"].as_str().unwrap_or_default().to_owned(),
        )
    };
    let long = "x".repeat(101);
    for (name, password, code) in [
        ("", "longenough", "user.username_invalid"),
        (" padded", "longenough", "user.username_invalid"),
        (&long, "longenough", "user.username_invalid"),
        ("Admin", "longenough", "user.username_reserved"),
        ("someone", "short", "user.password_too_short"),
    ] {
        let refused = (StatusCode::UNPROCESSABLE_ENTITY, code.to_owned());
        assert_eq!(ask(name, password).await, refused, "{name}");
    }
    sqlx::query(
        "INSERT INTO users (username, password_hash, role, state)
         SELECT 'waits-' || n, 'x', 'Operator', 'Inactive' FROM generate_series(1, $1) n",
    )
    .bind(probe_solution_server::entities::signups::MAX_PENDING - 2)
    .execute(&fx.pool)
    .await
    .unwrap();
    let full = (
        StatusCode::TOO_MANY_REQUESTS,
        "auth.signups_full".to_owned(),
    );
    // One who hangs up while the password is hashed has asked all the same.
    let waits = std::time::Duration::from_millis(50);
    let hung_up = tokio::time::timeout(waits, ask("hangs-up", "longenough")).await;
    assert!(hung_up.is_err(), "answered already: {hung_up:?}");
    // Of those who ask for the last place at once, one gets it.
    let (a, b, c) = tokio::join!(
        ask("first", "longenough"),
        ask("second", "longenough"),
        ask("third", "longenough"),
    );
    let mut got = [a, b, c];
    got.sort();
    assert_eq!(got[0].0, StatusCode::CREATED, "{got:?}");
    assert_eq!(&got[1..], [full.clone(), full.clone()]);
    assert_eq!(ask("one-more", "longenough").await, full);
}
