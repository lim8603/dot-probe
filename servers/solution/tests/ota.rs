//! Release registration, signature and deploy-check integration tests.
//!
//! Software has three tiers, so registration takes **two steps**: create the
//! package (`POST /sw-packages`), then upload an **OS build** under it
//! (`POST /sw-releases`). The deploy check's compatibility axis is the **OS**, not
//! `target_device_type`, which was only the caller's own claim.
//!
//! Gated on `TEST_DATABASE_URL` (skips when unset, like `crud.rs`).
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution_test
//! cargo test -p probe-solution-server --test ota
//! ```
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use ed25519_dalek::{Signer as _, SigningKey};
use probe_solution_server::config::OtaConfig;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

mod common;
use common::{Fixture, name, send};

/// Seed shared with [`OtaConfig::for_tests`]; the test signs with the matching
/// private key so the server's trusted public key verifies it.
const SEED: [u8; 32] = [7u8; 32];

fn signing_key() -> SigningKey {
    SigningKey::from_bytes(&SEED)
}

async fn fixture() -> Option<Fixture> {
    common::fixture_with_ota(OtaConfig {
        storage_root: std::env::temp_dir().join("probe-ota-test"),
        verifying_keys: vec![signing_key().verifying_key()],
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

/// Creates one package. The name must be **unique within the namespace**:
/// `sw_packages.name` is UNIQUE, so a fixed name would make the second test in
/// the file die with 409 (and escape the reclaim).
async fn create_package(app: &Router, target: &str) -> (StatusCode, Value) {
    let token = common::developer_token().await;
    let request = Request::builder()
        .method("POST")
        .uri("/api/v1/sw-packages")
        .header("content-type", "application/json")
        .header("authorization", format!("Bearer {token}"))
        .body(Body::from(
            json!({ "name": name("ota-pkg"), "target_device_type": target }).to_string(),
        ))
        .unwrap();
    let reply = common::raw(app, request).await;
    (reply.status, reply.body)
}

/// Uploads **one OS build** under a package.
async fn upload(
    app: &Router,
    package_id: &str,
    version: &str,
    os: &str,
    signature_hex: &str,
    file: &[u8],
) -> (StatusCode, Value) {
    let boundary = "probe-ota-boundary";
    let body = multipart_body(
        boundary,
        &[
            ("package_id", package_id),
            ("version", version),
            ("os", os),
            ("signature", signature_hex),
        ],
        file,
    );
    // Catalog registration is Developer-only.
    let token = common::developer_token().await;
    let request = Request::builder()
        .method("POST")
        .uri("/api/v1/sw-releases")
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

/// Whether those bytes are on the ledger. A refused upload **must leave no row**.
async fn artifact_rows(pool: &PgPool, hash: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM sw_release_artifacts WHERE package_hash = $1")
        .bind(hash)
        .fetch_one(pool)
        .await
        .unwrap()
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(<sha2::Sha256 as sha2::Digest>::digest(bytes))
}

/// Unique content gives a unique hash, so parallel runs and re-runs never collide.
fn unique_firmware() -> (Vec<u8>, String) {
    let file = format!("firmware-{}", Uuid::new_v4()).into_bytes();
    let signature = hex::encode(signing_key().sign(&file).to_bytes());
    (file, signature)
}

#[tokio::test]
async fn upload_and_deploy_with_valid_signature() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let (file, signature) = unique_firmware();

    let (status, pkg) = create_package(&fx.app, "robot_controller").await;
    assert_eq!(status, StatusCode::CREATED, "body = {pkg}");
    let package_id = pkg["id"].as_str().unwrap().to_owned();

    let (status, rel) = upload(&fx.app, &package_id, "1.0.0", "linux", &signature, &file).await;
    assert_eq!(status, StatusCode::CREATED, "body = {rel}");
    let id = rel["id"].as_str().unwrap().to_owned();
    assert_eq!(rel["artifacts"].as_array().unwrap().len(), 1);
    assert_eq!(rel["artifacts"][0]["os"], "linux");
    // The deploy target is inherited from the package; a release does not carry its own.
    assert_eq!(rel["target_device_type"], "robot_controller");

    // With a build for that OS the check passes.
    let (status, descriptor) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/sw-releases/{id}/deploy"),
        Some(json!({ "os": "linux" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {descriptor}");
    assert_eq!(descriptor["status"], "validated");
    assert_eq!(descriptor["os"], "linux");

    // No build for the OS, no deploy. `target_device_type`, which the check once
    // read, is the caller's own claim and could not guard this.
    let (status, body) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/sw-releases/{id}/deploy"),
        Some(json!({ "os": "windows" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");
}

/// **The positive control**: a second OS build of the same version is *not a new
/// release* but another build of the same one. If the version row were not kept
/// single, *"this version"* would exist on the ledger only as a string
/// comparison.
#[tokio::test]
async fn a_second_os_build_joins_the_same_release() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let (status, pkg) = create_package(&fx.app, "server").await;
    assert_eq!(status, StatusCode::CREATED, "body = {pkg}");
    let package_id = pkg["id"].as_str().unwrap().to_owned();

    let (linux, linux_sig) = unique_firmware();
    let (windows, windows_sig) = unique_firmware();

    let (status, first) = upload(&fx.app, &package_id, "2.4.1", "linux", &linux_sig, &linux).await;
    assert_eq!(status, StatusCode::CREATED, "body = {first}");
    let (status, second) = upload(
        &fx.app,
        &package_id,
        "2.4.1",
        "windows",
        &windows_sig,
        &windows,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "body = {second}");

    assert_eq!(
        first["id"], second["id"],
        "one (package, version) must be one release row"
    );
    let artifacts = second["artifacts"].as_array().unwrap();
    assert_eq!(artifacts.len(), 2, "both OS builds attach to one version");
    assert_eq!(second["os_list"], "linux,windows");

    // The package row carries the same union, which the banner's "supported OS"
    // reads.
    let (status, family) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/sw-packages/{package_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {family}");
    assert_eq!(family["os_list"], "linux,windows");

    // And the check passes for both OSes.
    for os in ["linux", "windows"] {
        let id = second["id"].as_str().unwrap();
        let (status, body) = send(
            &fx.app,
            "POST",
            &format!("/api/v1/sw-releases/{id}/deploy"),
            Some(json!({ "os": os })),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{os}: {body}");
    }
}

/// Two closed vocabularies: the deploy target (package) and the OS (build).
/// Accepting free text would put **a row no install can pick** on the ledger.
#[tokio::test]
async fn unknown_vocabulary_is_rejected() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    // Package: deploy target typo gives 422 and no row.
    let (status, body) = create_package(&fx.app, "robot-controler").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");

    let (status, pkg) = create_package(&fx.app, "robot_controller").await;
    assert_eq!(status, StatusCode::CREATED, "body = {pkg}");
    let package_id = pkg["id"].as_str().unwrap().to_owned();

    // Build: OS typo gives 422 and no artifact.
    let (file, signature) = unique_firmware();
    let (status, body) = upload(&fx.app, &package_id, "1.0.0", "linnux", &signature, &file).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");
    assert_eq!(
        artifact_rows(&fx.pool, &sha256_hex(&file)).await,
        0,
        "a rejected upload must not persist a row"
    );

    // Deploy check: an unknown OS is a 422 before any file I/O.
    let (status, rel) = upload(&fx.app, &package_id, "1.0.0", "linux", &signature, &file).await;
    assert_eq!(status, StatusCode::CREATED, "body = {rel}");
    let id = rel["id"].as_str().unwrap().to_owned();
    let (status, _) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/sw-releases/{id}/deploy"),
        Some(json!({ "os": "linnux" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn tampered_signature_is_rejected() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let (status, pkg) = create_package(&fx.app, "robot_controller").await;
    assert_eq!(status, StatusCode::CREATED, "body = {pkg}");
    let package_id = pkg["id"].as_str().unwrap().to_owned();

    let file = format!("firmware-{}", Uuid::new_v4()).into_bytes();
    // Sign a different payload -> the signature does not match the file.
    let wrong = signing_key().sign(b"some other bytes");
    let signature = hex::encode(wrong.to_bytes());

    // BR-SOL-04: verification failure rejects the upload (422), no row created.
    let (status, body) = upload(&fx.app, &package_id, "1.0.0", "linux", &signature, &file).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["reason_code"], "release.signature_invalid", "{body}");
    assert_eq!(
        artifact_rows(&fx.pool, &sha256_hex(&file)).await,
        0,
        "a rejected upload must not persist a row"
    );
}

/// Immutable once published: the same slot cannot be filled twice. Two axes each
/// refuse: the same bytes (hash UNIQUE) and the same `(release, OS)`.
#[tokio::test]
async fn duplicate_build_conflicts() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let (status, pkg) = create_package(&fx.app, "robot_controller").await;
    assert_eq!(status, StatusCode::CREATED, "body = {pkg}");
    let package_id = pkg["id"].as_str().unwrap().to_owned();

    let (file, signature) = unique_firmware();
    let (status, rel) = upload(&fx.app, &package_id, "1.0.0", "linux", &signature, &file).await;
    assert_eq!(status, StatusCode::CREATED, "body = {rel}");

    // Same content, same hash: a unique conflict (409).
    let (status, body) = upload(&fx.app, &package_id, "1.0.0", "linux", &signature, &file).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["reason_code"], "release.build_registered", "{body}");

    // Different content still hits a taken `(release, OS)` slot (409).
    let (other, other_sig) = unique_firmware();
    let (status, body) = upload(&fx.app, &package_id, "1.0.0", "linux", &other_sig, &other).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["reason_code"], "release.os_registered", "{body}");
    assert_eq!(
        artifact_rows(&fx.pool, &sha256_hex(&other)).await,
        0,
        "a conflicting upload must not persist a row"
    );
}

/// Re-uploading a file whose hash is already registered is refused *before* the
/// store is touched: the stored file belongs to the first artifact, and removing
/// it on the refusal would break that artifact's deploy.
#[tokio::test]
async fn reupload_of_a_registered_file_keeps_the_first_build_deployable() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let (status, pkg) = create_package(&fx.app, "robot_controller").await;
    assert_eq!(status, StatusCode::CREATED, "body = {pkg}");
    let package_id = pkg["id"].as_str().unwrap().to_owned();

    let (file, signature) = unique_firmware();
    let (status, rel) = upload(&fx.app, &package_id, "1.0.0", "linux", &signature, &file).await;
    assert_eq!(status, StatusCode::CREATED, "body = {rel}");
    let id = rel["id"].as_str().unwrap().to_owned();

    let (status, _) = upload(&fx.app, &package_id, "1.0.0", "linux", &signature, &file).await;
    assert_eq!(status, StatusCode::CONFLICT);

    let (status, body) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/sw-releases/{id}/deploy"),
        Some(json!({ "os": "linux" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {body}");
}

/// A new version carrying an already registered file is refused, and the refusal
/// leaves no empty version row behind.
#[tokio::test]
async fn registered_file_under_a_new_version_leaves_no_release_row() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let (status, pkg) = create_package(&fx.app, "robot_controller").await;
    assert_eq!(status, StatusCode::CREATED, "body = {pkg}");
    let package_id = pkg["id"].as_str().unwrap().to_owned();

    let (file, signature) = unique_firmware();
    let (status, rel) = upload(&fx.app, &package_id, "1.0.0", "linux", &signature, &file).await;
    assert_eq!(status, StatusCode::CREATED, "body = {rel}");
    let first = rel["id"].as_str().unwrap().to_owned();

    let (status, _) = upload(&fx.app, &package_id, "2.0.0", "linux", &signature, &file).await;
    assert_eq!(status, StatusCode::CONFLICT);

    let versions: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM sw_releases WHERE package_id = $1 AND version = '2.0.0'",
    )
    .bind(Uuid::parse_str(&package_id).unwrap())
    .fetch_one(&fx.pool)
    .await
    .unwrap();
    assert_eq!(versions, 0, "a refused upload must not leave a release row");

    let (status, body) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/sw-releases/{first}/deploy"),
        Some(json!({ "os": "linux" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {body}");
}

/// While a key rotates, both keys are trusted: a build signed with the second key of
/// the list uploads and passes the deploy check.
#[tokio::test]
async fn second_trusted_key_verifies() {
    let rotated = SigningKey::from_bytes(&[9u8; 32]);
    let Some(fx) = common::fixture_with_ota(OtaConfig {
        storage_root: std::env::temp_dir().join("probe-ota-test"),
        verifying_keys: vec![signing_key().verifying_key(), rotated.verifying_key()],
    })
    .await
    else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };
    let (status, pkg) = create_package(&fx.app, "robot_controller").await;
    assert_eq!(status, StatusCode::CREATED, "body = {pkg}");
    let package_id = pkg["id"].as_str().unwrap().to_owned();

    let file = format!("firmware-{}", Uuid::new_v4()).into_bytes();
    let signature = hex::encode(rotated.sign(&file).to_bytes());
    let (status, rel) = upload(&fx.app, &package_id, "1.0.0", "linux", &signature, &file).await;
    assert_eq!(status, StatusCode::CREATED, "body = {rel}");
    let id = rel["id"].as_str().unwrap().to_owned();

    let (status, body) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/sw-releases/{id}/deploy"),
        Some(json!({ "os": "linux" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {body}");
}
