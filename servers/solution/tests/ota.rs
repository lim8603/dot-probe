//! 릴리즈 등록 / 서명 / 배포 판정 통합 시험 (TASK-017 → TASK-160 슬라이스 0).
//!
//! 0031 이 소프트웨어를 세 층으로 갈랐다. 그래서 등록은 **두 걸음**이다 —
//! 계열(`POST /sw-packages`)을 세우고, 그 아래에 **OS 빌드**를 올린다
//! (`POST /sw-releases`). 배포 판정의 호환성 축도 `target_device_type` 에서
//! **OS** 로 옮겨왔다(§D3 — 앞의 것은 부르는 쪽의 자기신고였다).
//!
//! Gated on `TEST_DATABASE_URL` (skips when unset, like `crud.rs`).
//!
//! ```bash
//! export TEST_DATABASE_URL=postgresql://probe:probe@localhost:5432/probe_solution_test
//! cargo test -p probe-solution-server --test ota
//! ```
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing (RSK-014 (3) / TASK-140).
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

/// 계열을 하나 세운다. 이름은 **네임스페이스 안에서 유일**해야 한다 — 0031 이
/// `sw_packages.name` 에 UNIQUE 를 걸었고, 고정 이름을 쓰면 같은 파일의 두 번째
/// 테스트가 409 로 죽는다(그리고 회수도 안 된다).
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

/// 계열 아래에 **OS 빌드 하나**를 올린다.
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
    // Catalog registration is Developer-only (#141/#142).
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

/// 그 바이트가 원장에 서 있는가. 거절된 업로드는 **행을 남기지 않아야** 한다.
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

/// 고유한 내용 → 고유한 해시. 병렬 실행·재실행이 서로 부딪히지 않는다.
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
    // 배포 대상은 계열에서 상속된다 — 릴리즈가 따로 들지 않는다.
    assert_eq!(rel["target_device_type"], "robot_controller");

    // 그 OS 빌드가 있으면 판정이 선다.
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

    // 없는 OS 빌드로는 못 나간다 (S-SOL-05 재정렬) — 옛 검사가 보던
    // `target_device_type` 은 부르는 쪽의 자기신고라 이 자리를 못 지켰다.
    let (status, body) = send(
        &fx.app,
        "POST",
        &format!("/api/v1/sw-releases/{id}/deploy"),
        Some(json!({ "os": "windows" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");
}

/// **D1 의 양성 대조** — 같은 버전의 두 번째 OS 빌드는 *새 릴리즈가 아니라* 같은 판의
/// 다른 빌드다. 버전 행이 하나로 남지 않으면 *"이 버전"* 이 원장에서 문자열 비교로만
/// 존재하게 되고, 그것이 0031 이 계열에서 막 고친 결함이다.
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
        "같은 (계열, 버전) 은 릴리즈 한 행이어야 한다"
    );
    let artifacts = second["artifacts"].as_array().unwrap();
    assert_eq!(artifacts.len(), 2, "두 OS 빌드가 한 버전에 붙는다");
    assert_eq!(second["os_list"], "linux,windows");

    // 계열 행도 같은 합집합을 든다 (0071 · B67) — 배너의 「지원 OS」 가 여기서 읽는다.
    let (status, family) = send(
        &fx.app,
        "GET",
        &format!("/api/v1/sw-packages/{package_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "body = {family}");
    assert_eq!(family["os_list"], "linux,windows");

    // 그리고 두 OS 모두 배포 판정이 선다.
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

/// 닫힌 어휘 둘 — 배포 대상(계열)과 OS(빌드). 자유 텍스트를 받아들이면 **아무 설치도
/// 고를 수 없는 행**이 원장에 선다(TASK-154 ④ / #089 Sage 의 논지가 OS 로도 성립한다).
#[tokio::test]
async fn unknown_vocabulary_is_rejected() {
    let Some(fx) = fixture().await else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    // 계열: 배포 대상 오타 -> 422, 행 없음.
    let (status, body) = create_package(&fx.app, "robot-controler").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");

    let (status, pkg) = create_package(&fx.app, "robot_controller").await;
    assert_eq!(status, StatusCode::CREATED, "body = {pkg}");
    let package_id = pkg["id"].as_str().unwrap().to_owned();

    // 빌드: OS 오타 -> 422, 아티팩트 없음.
    let (file, signature) = unique_firmware();
    let (status, body) = upload(&fx.app, &package_id, "1.0.0", "linnux", &signature, &file).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "body = {body}");
    assert_eq!(
        artifact_rows(&fx.pool, &sha256_hex(&file)).await,
        0,
        "a rejected upload must not persist a row"
    );

    // 배포 판정: 모르는 OS -> 파일 I/O 전에 422.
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
    let (status, _) = upload(&fx.app, &package_id, "1.0.0", "linux", &signature, &file).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        artifact_rows(&fx.pool, &sha256_hex(&file)).await,
        0,
        "a rejected upload must not persist a row"
    );
}

/// 발행 후 불변 — 같은 자리를 두 번 채울 수 없다. 두 축이 각각 막는다:
/// 같은 바이트(해시 UNIQUE)와 같은 `(릴리즈, OS)`.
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

    // 같은 내용 -> 같은 해시 -> 유니크 충돌(409).
    let (status, _) = upload(&fx.app, &package_id, "1.0.0", "linux", &signature, &file).await;
    assert_eq!(status, StatusCode::CONFLICT);

    // 다른 내용이어도 같은 `(릴리즈, OS)` 자리는 이미 차 있다(409).
    let (other, other_sig) = unique_firmware();
    let (status, _) = upload(&fx.app, &package_id, "1.0.0", "linux", &other_sig, &other).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(
        artifact_rows(&fx.pool, &sha256_hex(&other)).await,
        0,
        "a conflicting upload must not persist a row"
    );
}
