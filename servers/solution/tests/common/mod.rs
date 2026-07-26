//! Shared test support (TASK-136; suite helpers promoted in #102).
//!
//! Since master-data and users routes are behind the auth gate, integration
//! tests must present a Bearer token. This seeds an `Administrator` directly
//! (bypassing the gated create endpoint) and logs in once per test binary,
//! caching the access token. Callers attach it via `Authorization: Bearer`.
//!
//! It also hosts the fixture and request helpers every suite used to copy:
//! [`fixture`] / [`router`] (gated on `TEST_DATABASE_URL` — unset ⇒ `None` ⇒
//! caller skips), [`request`]/[`raw`] returning a full [`Reply`], and the
//! admin-token conveniences [`send`] / [`admin_request`].

// Each test binary compiles this module independently and uses its own subset
// of the helpers, so a per-binary dead-code lint is expected noise here.
#![allow(dead_code)]

use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode};
use http_body_util::BodyExt as _;
use probe_solution_server::app::{AppState, build_router};
use probe_solution_server::config::{AuthConfig, MapConfig, OtaConfig};
use probe_solution_server::connect_and_migrate;
use serde_json::{Value, json};
use sqlx::PgPool;
use tokio::sync::OnceCell;
use tower::ServiceExt as _;

// --- fixtures ---------------------------------------------------------------

/// Filesystem root for background assets under test (ADR-028 축 B). Everything
/// beneath it is keyed by UUID or content hash, so parallel suites sharing the
/// directory cannot collide.
pub fn map_storage_root() -> std::path::PathBuf {
    std::env::temp_dir().join("probe-map-storage-tests")
}

pub struct Fixture {
    pub app: Router,
    pub pool: PgPool,
}

/// Standard app + pool fixture. `None` when `TEST_DATABASE_URL` is unset so
/// `cargo test --workspace` stays green without a database.
pub async fn fixture() -> Option<Fixture> {
    fixture_with_ota(OtaConfig::for_tests(std::env::temp_dir())).await
}

/// Same gate, custom OTA config (the OTA/E2E suites pin their own storage
/// roots and signing keys).
pub async fn fixture_with_ota(ota: OtaConfig) -> Option<Fixture> {
    let url = require_database_url()?;
    let pool = connect_and_migrate(&url)
        .await
        .expect("connect + migrate test database");
    let app = build_router(AppState {
        pool: pool.clone(),
        ota,
        auth: AuthConfig::for_tests(),
        maps: MapConfig::for_tests(map_storage_root()),
    });
    Some(Fixture { app, pool })
}

/// App-only fixture for suites that never touch the pool directly.
pub async fn router() -> Option<Router> {
    Some(fixture().await?.app)
}

/// `TEST_DATABASE_URL`, or `None` to let the caller skip — unless
/// `PROBE_REQUIRE_DB` says the run was supposed to have a database (#113).
///
/// Skipping on an unset variable is what keeps `cargo test --workspace` green
/// without Postgres, but it also means a verification run that simply forgot to
/// export the variable reports every integration suite as passing. That has
/// already happened twice (#109, #112), so any run that means to exercise the
/// database sets `PROBE_REQUIRE_DB=1` and gets a panic instead of a silent
/// green.
fn require_database_url() -> Option<String> {
    let Ok(url) = std::env::var("TEST_DATABASE_URL") else {
        assert!(
            std::env::var("PROBE_REQUIRE_DB").is_err(),
            "PROBE_REQUIRE_DB is set but TEST_DATABASE_URL is not — this run would have \
             skipped every integration test and reported green"
        );
        return None;
    };
    Some(url)
}

// --- request helpers --------------------------------------------------------

pub struct Reply {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Value,
}

impl Reply {
    /// The response `ETag`, owned so tests can thread it into a later
    /// `If-Match`.
    pub fn etag(&self) -> Option<String> {
        self.headers
            .get("etag")
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned)
    }
}

/// Request knobs beyond method/uri/body; fill what you need and
/// `..Opts::default()` the rest. `token: None` sends unauthenticated.
#[derive(Default)]
pub struct Opts<'a> {
    pub token: Option<&'a str>,
    pub if_match: Option<&'a str>,
    /// `X-Forwarded-For` (exercises the audit `ip_address` path).
    pub forwarded_for: Option<&'a str>,
}

/// Fire one JSON request through the router and collect the full reply.
pub async fn request(
    app: &Router,
    method: &str,
    uri: &str,
    body: Option<Value>,
    opts: Opts<'_>,
) -> Reply {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(token) = opts.token {
        builder = builder.header("authorization", format!("Bearer {token}"));
    }
    if let Some(tag) = opts.if_match {
        builder = builder.header("if-match", tag);
    }
    if let Some(ip) = opts.forwarded_for {
        builder = builder.header("x-forwarded-for", ip);
    }
    let request = match body {
        Some(v) => builder
            .header("content-type", "application/json")
            .body(Body::from(v.to_string()))
            .unwrap(),
        None => builder.body(Body::empty()).unwrap(),
    };
    raw(app, request).await
}

/// Collect a prebuilt request (multipart uploads build their own).
pub async fn raw(app: &Router, request: Request<Body>) -> Reply {
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let body = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    };
    Reply {
        status,
        headers,
        body,
    }
}

/// Admin-token request with the `(status, body)` shape most suites use.
pub async fn send(
    app: &Router,
    method: &str,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let reply = admin_request(app, method, uri, body, None).await;
    (reply.status, reply.body)
}

/// Admin-token request returning the full [`Reply`] (header/`ETag` flows).
pub async fn admin_request(
    app: &Router,
    method: &str,
    uri: &str,
    body: Option<Value>,
    if_match: Option<&str>,
) -> Reply {
    let token = auth_token().await;
    request(
        app,
        method,
        uri,
        body,
        Opts {
            token: Some(&token),
            if_match,
            ..Opts::default()
        },
    )
    .await
}

// --- tokens -----------------------------------------------------------------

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
        maps: MapConfig::for_tests(map_storage_root()),
    });
    let reply = request(
        &app,
        "POST",
        "/api/v1/auth/login",
        Some(json!({ "username": "test-admin", "password": "test-admin-pw" })),
        Opts::default(),
    )
    .await;
    reply.body["access_token"]
        .as_str()
        .expect("access_token present")
        .to_owned()
}

/// Seed a user with `role` directly (the gated create endpoint is itself under
/// test in the governance suite) and log in.
///
/// The upsert overwrites `role` on conflict, and test binaries share one
/// database — use a suite-unique username prefix (`test-gov-*`,
/// `test-sweep-*`) so one suite can never repoint another's seeded user.
pub async fn role_token(fx: &Fixture, username: &str, role: &str) -> String {
    let hash = bcrypt::hash("test-role-pw", 4).expect("hash pw");
    sqlx::query(
        "INSERT INTO users (username, password_hash, role)
         VALUES ($1, $2, $3)
         ON CONFLICT (username) DO UPDATE
           SET password_hash = EXCLUDED.password_hash, role = EXCLUDED.role,
               state = 'Active', failed_login_count = 0, locked_until = NULL",
    )
    .bind(username)
    .bind(&hash)
    .bind(role)
    .execute(&fx.pool)
    .await
    .expect("seed role user");
    let reply = request(
        &fx.app,
        "POST",
        "/api/v1/auth/login",
        Some(json!({ "username": username, "password": "test-role-pw" })),
        Opts::default(),
    )
    .await;
    reply.body["access_token"]
        .as_str()
        .expect("token")
        .to_owned()
}
