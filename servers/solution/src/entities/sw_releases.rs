//! `sw_releases` + `sw_release_artifacts` — 소프트웨어 3층의 **2층, 버전**과 그
//! **OS별 빌드** (ADR-046, TASK-160 슬라이스 0 · TASK-017 의 후신).
//!
//! # 왜 버전과 빌드가 갈리는가 (D1)
//!
//! 같은 `2.4.1` 의 Linux 빌드와 Windows 빌드는 **한 판에서 나온 것**이다. OS 마다
//! 릴리즈 행을 두면 *"이 버전"* 이 원장에 없고 **문자열 비교로만** 존재하게 되는데,
//! 그것이 정확히 계열이 겪던 결함이고 0031 이 방금 고친 것이다 — 한 층 아래에서
//! 같은 실수를 반복하지 않는다.
//!
//! 화면도 이 모양을 요구한다(시안, 2026-08-06): *목록은 버전 한 행에 OS 아이콘을 접어
//! 보이고, 릴리즈 노트는 버전 단위로 한 번만 붙는다.*
//!
//! # 발행 후 불변
//!
//! 릴리즈에는 `updated_at` 이 없다 — 고칠 수 있는 것이 아니기 때문이다. 내용을 바꾸려면
//! **새 버전을 등록한다.** 그래서 이 모듈에는 `update` 가 없고, 늘어나는 것은 아티팩트뿐이다
//! (같은 버전의 다른 OS 빌드를 나중에 올리는 것은 고치는 일이 아니다).
//!
//! # 검증은 두 번 한다 (BR-SOL-04)
//!
//! 업로드할 때 원시 바이트에 대해 Ed25519 서명을 검증하고, 배포 판정에서 **저장된 파일을
//! 다시 읽어** 해시와 서명을 재확인한다. 그리고 agent 는 설치 직전에 **자기가 믿는 키로**
//! 또 한 번 본다(ADR-047) — 보낸 쪽을 믿어서 설치하는 것이 아니다.

use std::collections::HashMap;
use std::path::Path as FsPath;

use axum::extract::multipart::MultipartError;
use axum::extract::{DefaultBodyLimit, Multipart, Path, Query, State};
use axum::handler::Handler;
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router, middleware};
use chrono::{DateTime, Utc};
use ed25519_dalek::{Signature, Verifier};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::prelude::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::app::AppState;
use crate::error::{ApiError, ApiResult};
use crate::page::{ExactKind, ListSpec, PageParams, Paged, fetch_page};

/// 목록은 뷰를 읽는다 — 한 행이 *계열 · 버전 · 어느 OS 로 나왔는가* 를 스스로 말해야
/// 하기 때문이다. OS 는 집약해 싣는다(행을 OS 로 쪼개면 D1 이 막으려던 모양이 목록에서
/// 되살아난다).
const SPEC: ListSpec = ListSpec {
    table: "sw_releases_list",
    sortable: &["package_name", "version", "created_at"],
    filter_exact: &[
        ("package_id", ExactKind::Uuid),
        ("target_device_type", ExactKind::Text),
    ],
    filter_like: &["package_name", "version", "os_list"],
};

/// 업로드 본문의 상한(256 MiB). Axum 기본값(2 MiB)은 펌웨어 이미지에 턱없이 작다.
const MAX_UPLOAD_BYTES: usize = 256 * 1024 * 1024;

/// 목록 행 — 뷰 `sw_releases_list` 의 컬럼과 1:1.
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SwRelease {
    pub id: Uuid,
    pub package_id: Uuid,
    pub version: String,
    pub created_at: DateTime<Utc>,
    pub package_name: String,
    /// 계열에서 상속. 릴리즈가 따로 들지 않는다.
    pub target_device_type: String,
    pub artifact_count: i64,
    /// `"linux,windows"` — OS 이름을 쉼표로 잇는다. 화면이 아이콘으로 편다.
    pub os_list: String,
    pub total_size_bytes: i64,
}

/// 기반 테이블 행 — 쓰기 응답의 뼈대.
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SwReleaseRow {
    pub id: Uuid,
    pub package_id: Uuid,
    pub version: String,
    pub created_at: DateTime<Utc>,
}

/// OS 하나의 빌드. **설치본이 실제로 가리키는 것이 이것**이다(D2).
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SwReleaseArtifact {
    pub id: Uuid,
    pub release_id: Uuid,
    pub os: String,
    pub package_hash: String,
    pub signature: String,
    pub file_size_bytes: Option<i64>,
    pub storage_path: String,
    pub created_at: DateTime<Utc>,
}

/// 상세 — 목록 행 + 그 버전이 들고 있는 빌드 전부.
#[derive(Debug, Serialize, ToSchema)]
pub struct SwReleaseDetail {
    #[serde(flatten)]
    pub release: SwRelease,
    pub artifacts: Vec<SwReleaseArtifact>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct DeployRequest {
    /// 어느 OS 빌드를 내보내려는가. **호환성 축이 여기로 옮겨왔다** — 옛 검사는
    /// `target_device_type` 을 봤는데 그것은 부르는 쪽의 자기신고였고, 실제로 설치를
    /// 가르는 것은 *"그 호스트 OS 의 빌드가 있는가"* 다 (S-SOL-05 재정렬, Master #145).
    pub os: ReleaseOs,
}

/// 빌드가 나온 OS. 자유 텍스트면 오타가 **아무 설치도 고를 수 없는 빌드**를 만든다.
//
// 산문 주석인 것은 의도적이다 — doc comment 는 OpenAPI description 으로 샌다(#097).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReleaseOs {
    Linux,
    Windows,
    Macos,
}

impl ReleaseOs {
    /// 이 OS 의 wire/DB 문자열.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Linux => "linux",
            Self::Windows => "windows",
            Self::Macos => "macos",
        }
    }

    /// 원시 문자열을 파싱하고, 실패하면 고를 값을 돌려준다.
    fn parse(raw: &str) -> Result<Self, ApiError> {
        serde_json::from_value(Value::String(raw.to_owned())).map_err(|_| {
            ApiError::Validation(format!(
                "unknown os '{raw}' (allowed: linux, windows, macos)"
            ))
        })
    }
}

/// `/sw-releases` routes. 업로드 경로만 본문 상한을 올린다.
///
/// 등록·회수는 계열과 같은 rung(Developer)이고, 게이트는 **추출기보다 먼저** 돌도록
/// 레이어로 건다 — 그래야 거절될 호출자가 256 MiB 를 다 올린 뒤에 판정되지 않는다(#142).
pub fn routes() -> Router<AppState> {
    let register_only = || middleware::from_fn(crate::auth::require_package_register_layer);
    Router::new()
        .route(
            "/sw-releases",
            get(list).post(create.layer(register_only())),
        )
        .route(
            "/sw-releases/{id}",
            get(get_one).delete(delete.layer(register_only())),
        )
        .route("/sw-releases/{id}/deploy", post(deploy))
        .layer(DefaultBodyLimit::max(MAX_UPLOAD_BYTES))
}

async fn list(
    State(state): State<AppState>,
    Query(raw): Query<HashMap<String, String>>,
) -> ApiResult<Json<Paged<SwRelease>>> {
    let params = PageParams::from_query(&raw)?;
    Ok(Json(fetch_page(&state.pool, &SPEC, &params, None).await?))
}

async fn get_one(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<SwReleaseDetail>> {
    let release = fetch(&state, id).await?;
    let artifacts = fetch_artifacts(&state, id).await?;
    Ok(Json(SwReleaseDetail { release, artifacts }))
}

/// 릴리즈에 **OS 빌드 하나**를 올린다: 서명 검증(BR-SOL-04) → 해시 → 파일 저장 →
/// `(계열, 버전)` 행 확보 → 아티팩트 삽입.
///
/// **버전 행은 있으면 쓰고 없으면 만든다** — 같은 버전의 두 번째 OS 빌드를 올리는 것은
/// 새 릴리즈가 아니라 **같은 판의 다른 빌드**이기 때문이다. 같은 `(릴리즈, OS)` 를 두 번
/// 올리면 유니크 제약이 409 로 막는다(발행 후 불변).
async fn create(
    State(state): State<AppState>,
    mut multipart: Multipart,
) -> ApiResult<(StatusCode, Json<SwReleaseDetail>)> {
    let mut package_id = None;
    let mut version = None;
    let mut os = None;
    let mut signature_hex = None;
    let mut file: Option<Vec<u8>> = None;

    while let Some(field) = multipart.next_field().await.map_err(bad_multipart)? {
        let field_name = field.name().map(str::to_owned);
        match field_name.as_deref() {
            Some("package_id") => package_id = Some(field.text().await.map_err(bad_multipart)?),
            Some("version") => version = Some(field.text().await.map_err(bad_multipart)?),
            Some("os") => os = Some(field.text().await.map_err(bad_multipart)?),
            Some("signature") => signature_hex = Some(field.text().await.map_err(bad_multipart)?),
            Some("file") => file = Some(field.bytes().await.map_err(bad_multipart)?.to_vec()),
            _ => {}
        }
    }

    let package_id = Uuid::parse_str(required(package_id, "package_id")?.trim())
        .map_err(|_| ApiError::Validation("package_id must be a UUID".to_owned()))?;
    let version = required(version, "version")?;
    let os = ReleaseOs::parse(required(os, "os")?.trim())?;
    let signature_hex = required(signature_hex, "signature")?;
    let file = file.ok_or_else(|| ApiError::BadRequest("missing file field".to_owned()))?;

    // 계열이 없으면 404 로 돌려준다 — FK 위반의 제약 이름보다 이쪽이 읽힌다.
    let exists = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM sw_packages WHERE id = $1")
        .bind(package_id)
        .fetch_one(&state.pool)
        .await?;
    if exists == 0 {
        return Err(ApiError::NotFound);
    }

    // BR-SOL-04: 원시 바이트에 대해 검증하고, 실패하면 예외 없이 거절한다.
    verify_signature(&state, &file, &signature_hex)?;

    let package_hash = sha256_hex(&file);
    let storage_path = state.ota.storage_root.join(format!("{package_hash}.bin"));
    write_package(&storage_path, &file).await?;

    let release = sqlx::query_as::<_, SwReleaseRow>(
        "INSERT INTO sw_releases (package_id, version)
         VALUES ($1, $2)
         ON CONFLICT (package_id, version) DO UPDATE SET version = EXCLUDED.version
         RETURNING *",
    )
    .bind(package_id)
    .bind(version.trim())
    .fetch_one(&state.pool)
    .await?;

    let inserted = sqlx::query_as::<_, SwReleaseArtifact>(
        "INSERT INTO sw_release_artifacts
            (release_id, os, package_hash, signature, file_size_bytes, storage_path)
         VALUES ($1, $2, $3, $4, $5, $6)
         RETURNING *",
    )
    .bind(release.id)
    .bind(os.as_str())
    .bind(&package_hash)
    .bind(&signature_hex)
    .bind(i64::try_from(file.len()).ok())
    .bind(storage_path.to_string_lossy().as_ref())
    .fetch_one(&state.pool)
    .await;

    if inserted.is_err() {
        // 행이 안 들어갔으면 방금 쓴 파일은 주인이 없다. 남겨 두면 그것이 다음 업로드의
        // 해시 충돌처럼 보인다.
        let _ = tokio::fs::remove_file(&storage_path).await;
    }
    inserted?;

    let detail = SwReleaseDetail {
        release: fetch(&state, release.id).await?,
        artifacts: fetch_artifacts(&state, release.id).await?,
    };
    Ok((StatusCode::CREATED, Json(detail)))
}

/// 릴리즈를 지우고 그 빌드 파일을 최선으로 회수한다.
///
/// 설치본이 그 빌드를 잡고 있으면 FK `RESTRICT` 가 막는다(409) — **도는 것을 원장에서
/// 지우면 무엇이 도는지가 증발한다.**
async fn delete(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<StatusCode> {
    // 같은 이유로 **핀도 막는다** (B47, 0074): 라이브 솔루션이 이 판으로 돌았다는
    // 기록이 릴리즈 행에 매달려 있고, 지우면 「무엇으로 돌았나」가 증발한다.
    // 초안의 선언은 막지 않는다 — 그것은 아직 아무것도 고정하지 않았다.
    let pinned: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM solutions
          WHERE sw_release_pins @> jsonb_build_array(
                jsonb_build_object('release_id', $1::text))",
    )
    .bind(id)
    .fetch_one(&state.pool)
    .await?;
    if pinned > 0 {
        return Err(ApiError::Conflict(format!(
            "{pinned} solution(s) pin this release"
        )));
    }
    let artifacts = fetch_artifacts(&state, id).await?;
    let result = sqlx::query("DELETE FROM sw_releases WHERE id = $1")
        .bind(id)
        .execute(&state.pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(ApiError::NotFound);
    }
    // 파일이 없어도 삭제를 실패시키지 않는다(행은 이미 사라졌다).
    for artifact in &artifacts {
        let _ = tokio::fs::remove_file(&artifact.storage_path).await;
    }
    Ok(StatusCode::NO_CONTENT)
}

/// 한 OS 빌드를 배포 대상으로 판정한다. 저장된 파일을 **다시 읽어** 무결성(SHA-256)과
/// Ed25519 서명(BR-SOL-04)을 재확인하고, 그 OS 빌드가 실제로 있는지 본다.
/// 실제 롤아웃은 agent 축(`Stage`→`Install`, #144)이 든다.
async fn deploy(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<DeployRequest>,
) -> ApiResult<Json<Value>> {
    let release = fetch(&state, id).await?;
    let artifacts = fetch_artifacts(&state, id).await?;

    // S-SOL-05(재정렬): 설치를 가르는 것은 **그 OS 빌드의 존재**다.
    let artifact = artifacts
        .iter()
        .find(|a| a.os == body.os.as_str())
        .ok_or_else(|| {
            let available = if release.os_list.is_empty() {
                "none".to_owned()
            } else {
                release.os_list.clone()
            };
            ApiError::Validation(format!(
                "release has no build for '{}' (available: {available})",
                body.os.as_str()
            ))
        })?;

    let bytes = tokio::fs::read(&artifact.storage_path)
        .await
        .map_err(|e| ApiError::Internal(format!("cannot read package file: {e}")))?;

    // 무결성: 저장된 파일이 여전히 기록된 값으로 해시되어야 한다.
    if sha256_hex(&bytes) != artifact.package_hash {
        return Err(ApiError::Validation(
            "package hash mismatch; file integrity check failed".to_owned(),
        ));
    }

    // BR-SOL-04: 어떤 배포보다 먼저 서명을 재검증한다.
    verify_signature(&state, &bytes, &artifact.signature)?;

    Ok(Json(json!({
        "status": "validated",
        "release_id": release.id,
        "artifact_id": artifact.id,
        "package_name": release.package_name,
        "version": release.version,
        "os": artifact.os,
        "target_device_type": release.target_device_type,
        "package_hash": artifact.package_hash,
        "storage_path": artifact.storage_path,
        "note": "signature + integrity + os-build verified; rollout runs through the agent axis",
    })))
}

/// 릴리즈를 읽거나 404 로 접는다.
async fn fetch(state: &AppState, id: Uuid) -> ApiResult<SwRelease> {
    sqlx::query_as::<_, SwRelease>("SELECT * FROM sw_releases_list WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or(ApiError::NotFound)
}

/// 그 릴리즈의 빌드 전부. OS 이름 순으로 안정 정렬한다 — 화면이 매번 같은 차례로 읽는다.
async fn fetch_artifacts(state: &AppState, release_id: Uuid) -> ApiResult<Vec<SwReleaseArtifact>> {
    Ok(sqlx::query_as::<_, SwReleaseArtifact>(
        "SELECT * FROM sw_release_artifacts WHERE release_id = $1 ORDER BY os",
    )
    .bind(release_id)
    .fetch_all(&state.pool)
    .await?)
}

/// 비어 있지 않은 multipart 텍스트 필드를 요구한다.
fn required(value: Option<String>, field: &str) -> ApiResult<String> {
    value
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| ApiError::BadRequest(format!("missing or empty field: {field}")))
}

// RATIONALE: `map_err` 인자로 쓰이므로(`FnOnce(MultipartError) -> ApiError`) 값으로
// 받아야 한다 — 참조는 그 bound 를 만족하지 못한다.
#[allow(clippy::needless_pass_by_value)]
fn bad_multipart(err: MultipartError) -> ApiError {
    ApiError::BadRequest(format!("invalid multipart upload: {err}"))
}

/// hex 로 인코딩된 Ed25519 서명을 신뢰 키로 검증한다. 형식 오류든 검증 실패든
/// 422 로 접는다(BR-SOL-04).
fn verify_signature(state: &AppState, bytes: &[u8], signature_hex: &str) -> ApiResult<()> {
    let sig_bytes = hex::decode(signature_hex.trim())
        .map_err(|_| ApiError::Validation("signature is not valid hex".to_owned()))?;
    let sig_arr: [u8; 64] = sig_bytes
        .as_slice()
        .try_into()
        .map_err(|_| ApiError::Validation("signature must be 64 bytes".to_owned()))?;
    let signature = Signature::from_bytes(&sig_arr);
    state
        .ota
        .verifying_key
        .verify(bytes, &signature)
        .map_err(|_| ApiError::Validation("signature verification failed (BR-SOL-04)".to_owned()))
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

async fn write_package(path: &FsPath, bytes: &[u8]) -> ApiResult<()> {
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|e| ApiError::Internal(format!("cannot create storage dir: {e}")))?;
    }
    tokio::fs::write(path, bytes)
        .await
        .map_err(|e| ApiError::Internal(format!("cannot write package file: {e}")))
}
