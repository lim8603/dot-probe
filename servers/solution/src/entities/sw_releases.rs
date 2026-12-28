//! `sw_releases` and `sw_release_artifacts`: the second software tier, the version, and its
//! per-OS builds. See ADR-046.
//!
//! # Why a version and its builds are separate rows
//!
//! The Linux and Windows builds of `2.4.1` come from one version. With one release row per OS,
//! "this version" would not exist on the ledger and would survive only as a string comparison,
//! which is the defect the family tier was introduced to remove. The list folds the OS set into
//! one row per version for the same reason.
//!
//! # Immutable once published
//!
//! A release has no `updated_at` because it is not editable: changing the content means
//! registering a new version. This module therefore has no `update`; only artifacts are added
//! (uploading another OS build of the same version later does not edit anything).
//!
//! # Signatures are verified twice (BR-SOL-04)
//!
//! The Ed25519 signature is verified over the raw bytes at upload, and the deploy check reads the
//! stored file back to confirm hash and signature again. The agent then checks once more, before
//! installing, against the keys it trusts itself (ADR-047): it does not install because the
//! sender is trusted.

use std::collections::HashMap;
use std::path::Path as FsPath;

use axum::extract::multipart::MultipartError;
use axum::extract::{DefaultBodyLimit, Multipart, Path, Query, State};
use axum::handler::Handler;
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router, middleware};
use chrono::{DateTime, Utc};
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::prelude::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::app::AppState;
use crate::error::{ApiError, ApiResult, still_held};
use crate::message_codes as codes;
use crate::page::{ExactKind, ListSpec, PageParams, Paged, fetch_page};

/// The list reads the view, so that one row states the family, the version and which OSes it
/// ships for. The OS set is folded into the row; one row per OS would bring back, in the list,
/// the shape the version/build split exists to prevent.
const SPEC: ListSpec = ListSpec {
    table: "sw_releases_list",
    sortable: &["package_name", "version", "created_at"],
    filter_exact: &[
        ("package_id", ExactKind::Uuid),
        ("target_device_type", ExactKind::Text),
    ],
    filter_like: &["package_name", "version", "os_list"],
};

/// Upload body limit (256 MiB). Axum's default of 2 MiB is far too small for firmware images.
const MAX_UPLOAD_BYTES: usize = 256 * 1024 * 1024;

/// List row; one-to-one with the columns of the `sw_releases_list` view.
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SwRelease {
    pub id: Uuid,
    pub package_id: Uuid,
    pub version: String,
    pub created_at: DateTime<Utc>,
    pub package_name: String,
    /// Inherited from the family; a release does not carry its own.
    pub target_device_type: String,
    pub artifact_count: i64,
    /// OS names joined by commas, sorted: `"linux,windows"`. `""` when the release has no
    /// artifact.
    pub os_list: String,
    pub total_size_bytes: i64,
}

/// Base table row; the core of write responses.
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SwReleaseRow {
    pub id: Uuid,
    pub package_id: Uuid,
    pub version: String,
    pub created_at: DateTime<Utc>,
}

/// One OS build. This is what an install actually points at.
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

/// Detail: the list row plus every build the version holds.
#[derive(Debug, Serialize, ToSchema)]
pub struct SwReleaseDetail {
    #[serde(flatten)]
    pub release: SwRelease,
    pub artifacts: Vec<SwReleaseArtifact>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct DeployRequest {
    /// Which OS build to deploy. Compatibility is decided by whether a build for that OS exists,
    /// not by `target_device_type`, which is only a label.
    pub os: ReleaseOs,
}

/// OS a build was made for.
// Closed rather than free text: a typo would make a build that no install can ever pick.
// This note is a plain comment so that it stays out of the OpenAPI description.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReleaseOs {
    Linux,
    Windows,
    Macos,
}

impl ReleaseOs {
    /// Wire and database string for this OS.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Linux => "linux",
            Self::Windows => "windows",
            Self::Macos => "macos",
        }
    }

    /// Parses a raw string; on failure the error lists the allowed values.
    fn parse(raw: &str) -> Result<Self, ApiError> {
        serde_json::from_value(Value::String(raw.to_owned())).map_err(|_| {
            ApiError::Validation(format!(
                "unknown os '{raw}' (allowed: linux, windows, macos)"
            ))
        })
    }
}

/// `/sw-releases` routes. Only the upload route raises the body limit.
///
/// Registering and removing a release is the same rung as the family (Developer). The gate is a
/// layer so that it runs before the extractors; otherwise a caller who will be refused would
/// first upload up to 256 MiB.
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

/// Uploads one OS build of a release: verify the signature (BR-SOL-04), hash, find or create the
/// `(family, version)` row and insert the artifact in one transaction, store the file, commit.
///
/// The version row is reused when it exists, because a second OS build of the same version is
/// not a new release but another build of the same one. Uploading the same `(release, OS)` twice
/// is refused with 409 by a unique index (immutable once published); so is a file whose SHA-256
/// is already registered, before the store is touched.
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

    // An unknown family answers 404, which reads better than a foreign key constraint name.
    let exists = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM sw_packages WHERE id = $1")
        .bind(package_id)
        .fetch_one(&state.pool)
        .await?;
    if exists == 0 {
        return Err(ApiError::NotFound);
    }

    // BR-SOL-04: verify over the raw bytes; any failure refuses the upload.
    let (file, package_hash, verified) = hashed_and_verified(&state, file, &signature_hex).await?;
    verified?;
    // The stored file is named by its hash, so a registered hash means the file already belongs
    // to another artifact: refuse before touching the store.
    let registered: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM sw_release_artifacts WHERE package_hash = $1)",
    )
    .bind(&package_hash)
    .fetch_one(&state.pool)
    .await?;
    if registered {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::RELEASE_BUILD_REGISTERED,
            [],
            "a build with this SHA-256 is already registered",
        ));
    }
    let storage_path = state.ota.storage_root.join(format!("{package_hash}.bin"));

    // The version row and the artifact go in together, so a refused artifact leaves no empty
    // version behind. The file is written only once the artifact row is held by this
    // transaction: a concurrent upload of the same bytes waits on the unique index and is
    // refused without reaching the store.
    let mut tx = state.pool.begin().await?;
    let release = sqlx::query_as::<_, SwReleaseRow>(
        "INSERT INTO sw_releases (package_id, version)
         VALUES ($1, $2)
         ON CONFLICT (package_id, version) DO UPDATE SET version = EXCLUDED.version
         RETURNING *",
    )
    .bind(package_id)
    .bind(version.trim())
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO sw_release_artifacts
            (release_id, os, package_hash, signature, file_size_bytes, storage_path)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(release.id)
    .bind(os.as_str())
    .bind(&package_hash)
    .bind(&signature_hex)
    .bind(i64::try_from(file.len()).ok())
    .bind(storage_path.to_string_lossy().as_ref())
    .execute(&mut *tx)
    .await?;

    let created = !tokio::fs::try_exists(&storage_path).await.unwrap_or(false);
    let stored = match write_package(&storage_path, &file).await {
        Ok(()) => tx.commit().await.map_err(ApiError::from),
        Err(e) => Err(e),
    };
    if let Err(e) = stored {
        // Only a file this call created is ownerless now; a file that was already there is
        // left alone.
        if created {
            let _ = tokio::fs::remove_file(&storage_path).await;
        }
        return Err(e);
    }

    let detail = SwReleaseDetail {
        release: fetch(&state, release.id).await?,
        artifacts: fetch_artifacts(&state, release.id).await?,
    };
    Ok((StatusCode::CREATED, Json(detail)))
}

/// Deletes a release and removes its build files on a best-effort basis.
///
/// While an install holds one of its builds, the `RESTRICT` foreign key refuses the delete
/// (answered as 422, the mapping of a foreign key violation): deleting what runs from the
/// ledger would lose the record of what is running.
async fn delete(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<StatusCode> {
    // Solution pins are refused for the same reason: the record that a live solution ran on this
    // version hangs off the release row, and deleting it loses what the solution ran on.
    let pinned: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM solutions
          WHERE sw_release_pins @> jsonb_build_array(
                jsonb_build_object('release_id', $1::text))",
    )
    .bind(id)
    .fetch_one(&state.pool)
    .await?;
    if pinned > 0 {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::RELEASE_PINNED,
            [("count", pinned.to_string())],
            format!("{pinned} solution(s) pin this release"),
        ));
    }
    let artifacts = fetch_artifacts(&state, id).await?;
    let result = sqlx::query("DELETE FROM sw_releases WHERE id = $1")
        .bind(id)
        .execute(&state.pool)
        .await
        .map_err(|err| {
            still_held(
                err,
                &[(
                    "sw_instances_artifact_id_fkey",
                    codes::RELEASE_INSTALLED,
                    "an install runs a build of this release — delete the install first",
                )],
            )
        })?;
    if result.rows_affected() == 0 {
        return Err(ApiError::NotFound);
    }
    // A missing file does not fail the delete; the row is already gone.
    for artifact in &artifacts {
        let _ = tokio::fs::remove_file(&artifact.storage_path).await;
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Validates one OS build for deployment. Reads the stored file back to re-check integrity
/// (SHA-256) and the Ed25519 signature (BR-SOL-04), and confirms a build exists for the OS.
/// The rollout itself runs through the agent (`Stage` then `Install`).
async fn deploy(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<DeployRequest>,
) -> ApiResult<Json<Value>> {
    let release = fetch(&state, id).await?;
    let artifacts = fetch_artifacts(&state, id).await?;

    // Installation is decided by whether a build for that OS exists.
    let artifact = artifacts
        .iter()
        .find(|a| a.os == body.os.as_str())
        .ok_or_else(|| {
            let os = body.os.as_str();
            let (code, available) = if release.os_list.is_empty() {
                (codes::RELEASE_NO_BUILDS, "none".to_owned())
            } else {
                (codes::RELEASE_NO_BUILD_FOR_OS, release.os_list.clone())
            };
            ApiError::coded(
                StatusCode::UNPROCESSABLE_ENTITY,
                code,
                [("os", os.to_owned()), ("available", available.clone())],
                format!("release has no build for '{os}' (available: {available})"),
            )
        })?;

    let bytes = tokio::fs::read(&artifact.storage_path)
        .await
        .map_err(|e| ApiError::Internal(format!("cannot read package file: {e}")))?;

    let (_, package_hash, verified) =
        hashed_and_verified(&state, bytes, &artifact.signature).await?;
    // Integrity: the stored file must still hash to the recorded value.
    if package_hash != artifact.package_hash {
        return Err(ApiError::coded(
            StatusCode::UNPROCESSABLE_ENTITY,
            codes::RELEASE_HASH_MISMATCH,
            [],
            "package hash mismatch; file integrity check failed",
        ));
    }

    // BR-SOL-04: the signature is verified again before any deployment.
    verified?;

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

/// Reads a release, or 404.
async fn fetch(state: &AppState, id: Uuid) -> ApiResult<SwRelease> {
    sqlx::query_as::<_, SwRelease>("SELECT * FROM sw_releases_list WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or(ApiError::NotFound)
}

/// Every build of a release, ordered by OS name so that the screen reads them in a stable order.
async fn fetch_artifacts(state: &AppState, release_id: Uuid) -> ApiResult<Vec<SwReleaseArtifact>> {
    Ok(sqlx::query_as::<_, SwReleaseArtifact>(
        "SELECT * FROM sw_release_artifacts WHERE release_id = $1 ORDER BY os",
    )
    .bind(release_id)
    .fetch_all(&state.pool)
    .await?)
}

/// Requires a non-empty multipart text field.
fn required(value: Option<String>, field: &str) -> ApiResult<String> {
    value
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| ApiError::BadRequest(format!("missing or empty field: {field}")))
}

// Used as a `map_err` argument (`FnOnce(MultipartError) -> ApiError`), so it must take the
// error by value; a reference does not satisfy that bound.
#[allow(clippy::needless_pass_by_value)]
fn bad_multipart(err: MultipartError) -> ApiError {
    ApiError::BadRequest(format!("invalid multipart upload: {err}"))
}

/// Verifies a hex-encoded Ed25519 signature against the trusted keys; any one verifying is a
/// pass. A malformed signature
/// and a failed verification both fold into 422 (BR-SOL-04).
fn verify_signature(keys: &[VerifyingKey], bytes: &[u8], signature_hex: &str) -> ApiResult<()> {
    let sig_bytes = hex::decode(signature_hex.trim())
        .map_err(|_| ApiError::Validation("signature is not valid hex".to_owned()))?;
    let sig_arr: [u8; 64] = sig_bytes
        .as_slice()
        .try_into()
        .map_err(|_| ApiError::Validation("signature must be 64 bytes".to_owned()))?;
    let signature = Signature::from_bytes(&sig_arr);
    if keys.iter().any(|key| key.verify(bytes, &signature).is_ok()) {
        Ok(())
    } else {
        Err(ApiError::coded(
            StatusCode::UNPROCESSABLE_ENTITY,
            codes::RELEASE_SIGNATURE_INVALID,
            [],
            "signature verification failed",
        ))
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// `bytes` handed back with their SHA-256 and the verdict on `signature_hex`
/// ([`verify_signature`]), worked out on the blocking pool: a package runs to
/// hundreds of megabytes, whose hashing and verifying would hold a runtime
/// worker for as long.
async fn hashed_and_verified(
    state: &AppState,
    bytes: Vec<u8>,
    signature_hex: &str,
) -> ApiResult<(Vec<u8>, String, ApiResult<()>)> {
    let keys = state.ota.verifying_keys.clone();
    let signature_hex = signature_hex.to_owned();
    tokio::task::spawn_blocking(move || {
        let verified = verify_signature(&keys, &bytes, &signature_hex);
        let hash = sha256_hex(&bytes);
        (bytes, hash, verified)
    })
    .await
    .map_err(|e| ApiError::Internal(format!("package check failed: {e}")))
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
