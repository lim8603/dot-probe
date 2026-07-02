//! OTA package upload / signature / deploy integration test (TASK-017).
//!
//! Gated on `TEST_DATABASE_URL` (skips when unset, like `crud.rs`).
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution
//! cargo test -p probe-solution-server --test ota
//! ```

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use ed25519_dalek::{Signer as _, SigningKey};
use http_body_util::BodyExt as _;
use probe_solution_server::app::{AppState, build_router};
use probe_solution_server::config::OtaConfig;
use probe_solution_server::connect_and_migrate;
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt as _;
use uuid::Uuid;

mod common;

/// Seed shared with [`OtaConfig::for_tests`]; the test signs with the matching
/// private key so the server's trusted public key verifies it.
const SEED: [u8; 32] = [7u8; 32];

fn signing_key() -> SigningKey {
    SigningKey::from_bytes(&SEED)
}

struct Fixture {
    app: Router,
    pool: PgPool,
}

async fn fixture() -> Option<Fixture> {
    let url = std::env::var("TEST_DATABASE_URL").ok()?;
    let pool = connect_and_migrate(&url)
        .await
        .expect("connect + migrate test database");
    let dir = std::env::temp_dir().join("probe-ota-test");
    let ota = OtaConfig {
        storage_root: dir,
        verifying_key: signing_key().verifying_key(),
    };
    let app = build_router(AppState {
        pool: pool.clone(),
        ota,
        auth: probe_solution_server::config::AuthConfig::for_tests(),
    });
    Some(Fixture { app, pool })
}

/// Build a `multipart/form-data` body from text fields plus a binary file part.
fn multipart_body(boundary: &str, fields: &[(&str, &str)], file: &[u8]) -> Vec<u8> {
    let mut body = Vec::new();
    for (name, value) in fields {
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        body.extend_from_slice(
            format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes(),
        );
        body.extend_from_slice(value.as_bytes());
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        b"Content-Disposition: form-data; name=\"file\"; filename=\"fw.bin\"\r\n",
    );
    body.extend_from_slice(b"Content-Type: application/octet-stream\r\n\r\n");
    body.extend_from_slice(file);
    body.extend_from_slice(b"\r\n");
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    body
}

async fn upload(
    app: &Router,
    name: &str,
    target: &str,
    signature_hex: &str,
    file: &[u8],
) -> (StatusCode, Value) {
    let boundary = "probe-ota-boundary";
    let body = multipart_body(
        boundary,
        &[
            ("name", name),
            ("version", "1.0.0"),
            ("target_device_type", target),
            ("signature", signature_hex),
        ],
        file,
    );
    let token = common::auth_token().await;
    let request = Request::builder()
        .method("POST")
        .uri("/api/v1/sw-packages")
        .header(
            "content-type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .header("authorization", format!("Bearer {token}"))
        .body(Body::from(body))
        .unwrap();
    response(app, request).await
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
    response(app, request).await
}

async fn response(app: &Router, request: Request<Body>) -> (StatusCode, Value) {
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

async fn cleanup(pool: &PgPool, hash: &str) {
    sqlx::query("DELETE FROM sw_packages WHERE package_hash = $1")
        .bind(hash)
        .execute(pool)
        .await
        .unwrap();
}

#[tokio::test]
async fn upload_and_deploy_with_valid_signature() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    // Unique content -> unique hash, so parallel tests/runs do not collide.
    let file = format!("firmware-{}", Uuid::new_v4()).into_bytes();
    let signature = hex::encode(signing_key().sign(&file).to_bytes());

    let (status, pkg) = upload(&fx.app, "agent-fw", "agv-x", &signature, &file).await;
    assert_eq!(status, StatusCode::CREATED, "body = {pkg}");
    let hash = pkg["package_hash"].as_str().unwrap().to_owned();
    let id = pkg["id"].as_str().unwrap().to_owned();

    // Deploy to the matching device type -> validated.
    let (status, descriptor) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/sw-packages/{id}/deploy"),
        Some(json!({ "target_device_type": "agv-x" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {descriptor}");
    assert_eq!(descriptor["status"], "validated");

    // Deploy to an incompatible device type -> 422.
    let (status, _) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/sw-packages/{id}/deploy"),
        Some(json!({ "target_device_type": "agv-y" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    cleanup(&fx.pool, &hash).await;
}

#[tokio::test]
async fn tampered_signature_is_rejected() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let file = format!("firmware-{}", Uuid::new_v4()).into_bytes();
    // Sign a different payload -> the signature does not match the file.
    let wrong = signing_key().sign(b"some other bytes");
    let signature = hex::encode(wrong.to_bytes());

    // BR-SOL-04: verification failure rejects the upload (422), no row created.
    let (status, _) = upload(&fx.app, "agent-fw", "agv-x", &signature, &file).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let hash = hex::encode(<sha2::Sha256 as sha2::Digest>::digest(&file));
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM sw_packages WHERE package_hash = $1")
        .bind(&hash)
        .fetch_one(&fx.pool)
        .await
        .unwrap();
    assert_eq!(count, 0, "a rejected upload must not persist a row");
}

#[tokio::test]
async fn duplicate_hash_conflicts() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let file = format!("firmware-{}", Uuid::new_v4()).into_bytes();
    let signature = hex::encode(signing_key().sign(&file).to_bytes());

    let (status, pkg) = upload(&fx.app, "agent-fw", "agv-x", &signature, &file).await;
    assert_eq!(status, StatusCode::CREATED, "body = {pkg}");
    let hash = pkg["package_hash"].as_str().unwrap().to_owned();

    // Same content -> same package_hash -> unique-index conflict (409).
    let (status, _) = upload(&fx.app, "agent-fw", "agv-x", &signature, &file).await;
    assert_eq!(status, StatusCode::CONFLICT);

    cleanup(&fx.pool, &hash).await;
}
