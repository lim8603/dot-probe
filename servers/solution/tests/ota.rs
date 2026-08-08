//! OTA package upload / signature / deploy integration test (TASK-017).
//!
//! Gated on `TEST_DATABASE_URL` (skips when unset, like `crud.rs`).
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution_test
//! cargo test -p probe-solution-server --test ota
//! ```

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use ed25519_dalek::{Signer as _, SigningKey};
use probe_solution_server::config::OtaConfig;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

mod common;
use common::{Fixture, send};

/// Seed shared with [`OtaConfig::for_tests`]; the test signs with the matching
/// private key so the server's trusted public key verifies it.
const SEED: [u8; 32] = [7u8; 32];

fn signing_key() -> SigningKey {
    SigningKey::from_bytes(&SEED)
}

async fn fixture() -> Option<Fixture> {
    common::fixture_with_ota(OtaConfig {
        storage_root: std::env::temp_dir().join("probe-ota-test"),
        verifying_key: signing_key().verifying_key(),
    })
    .await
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
    // Catalog registration is Developer-only (#141/#142).
    let token = common::developer_token().await;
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
    let reply = common::raw(app, request).await;
    (reply.status, reply.body)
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

    let (status, pkg) = upload(&fx.app, "agent-fw", "robot_controller", &signature, &file).await;
    assert_eq!(status, StatusCode::CREATED, "body = {pkg}");
    let hash = pkg["package_hash"].as_str().unwrap().to_owned();
    let id = pkg["id"].as_str().unwrap().to_owned();

    // Deploy to the matching device type -> validated.
    let (status, descriptor) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/sw-packages/{id}/deploy"),
        Some(json!({ "target_device_type": "robot_controller" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {descriptor}");
    assert_eq!(descriptor["status"], "validated");

    // Deploy to an incompatible device type -> 422.
    let (status, _) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/sw-packages/{id}/deploy"),
        Some(json!({ "target_device_type": "server" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    cleanup(&fx.pool, &hash).await;
}

/// TASK-154 ④ (#089 Sage): the S-SOL-05 deploy check is a plain string match,
/// so upload and deploy both refuse targets outside the server allowlist —
/// a typo would otherwise mint a package no deploy can ever match.
#[tokio::test]
async fn unknown_target_device_type_is_rejected() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let file = format!("firmware-{}", Uuid::new_v4()).into_bytes();
    let signature = hex::encode(signing_key().sign(&file).to_bytes());

    // Upload with a free-text target -> 422, no row.
    let (status, body) = upload(&fx.app, "agent-fw", "robot-controler", &signature, &file).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");
    let hash = hex::encode(<sha2::Sha256 as sha2::Digest>::digest(&file));
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM sw_packages WHERE package_hash = $1")
        .bind(&hash)
        .fetch_one(&fx.pool)
        .await
        .unwrap();
    assert_eq!(count, 0, "a rejected upload must not persist a row");

    // Deploy request with an unknown target -> 422 before any file I/O.
    let (status, pkg) = upload(&fx.app, "agent-fw", "robot_controller", &signature, &file).await;
    assert_eq!(status, StatusCode::CREATED, "body = {pkg}");
    let id = pkg["id"].as_str().unwrap().to_owned();
    let (status, _) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/sw-packages/{id}/deploy"),
        Some(json!({ "target_device_type": "robot-controler" })),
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
    let (status, _) = upload(&fx.app, "agent-fw", "robot_controller", &signature, &file).await;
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

    let (status, pkg) = upload(&fx.app, "agent-fw", "robot_controller", &signature, &file).await;
    assert_eq!(status, StatusCode::CREATED, "body = {pkg}");
    let hash = pkg["package_hash"].as_str().unwrap().to_owned();

    // Same content -> same package_hash -> unique-index conflict (409).
    let (status, _) = upload(&fx.app, "agent-fw", "robot_controller", &signature, &file).await;
    assert_eq!(status, StatusCode::CONFLICT);

    cleanup(&fx.pool, &hash).await;
}
