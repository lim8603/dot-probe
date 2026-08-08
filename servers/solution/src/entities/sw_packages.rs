//! `sw_packages` — OTA package upload, signature verification, and deploy
//! validation (`data_model.md` §2.11, TASK-017).
//!
//! Uploads arrive as `multipart/form-data` with fields `name`, `version`,
//! `target_device_type`, `signature` (hex-encoded Ed25519 signature) and the
//! binary `file`. Both upload and deploy verify the Ed25519 signature over the
//! raw package bytes against the server's trusted key; a failed check rejects
//! the request with no exception (BR-SOL-04). The SHA-256 digest is computed and
//! stored separately for integrity.
//!
//! The actual agent rollout — pushing a download URL and monitoring install
//! (S-SOL-05 steps 4-6) — lands with the Agent server (MS-008). This module
//! owns the parts the Solution server is responsible for: verification, hashing,
//! storage, and deploy-time compatibility.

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

const SPEC: ListSpec = ListSpec {
    table: "sw_packages",
    sortable: &["name", "version", "target_device_type", "created_at"],
    filter_exact: &[("target_device_type", ExactKind::Text)],
    filter_like: &["name", "version"],
};

/// Upper bound on an uploaded package body (256 MiB). The global Axum default
/// (2 MiB) is far too small for firmware images.
const MAX_UPLOAD_BYTES: usize = 256 * 1024 * 1024;

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SwPackage {
    pub id: Uuid,
    pub name: String,
    pub version: String,
    pub target_device_type: String,
    pub package_hash: String,
    pub signature: String,
    pub file_size_bytes: Option<i64>,
    pub storage_path: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct DeployRequest {
    /// Device type the package is deployed to; must match the package's
    /// `target_device_type` (S-SOL-05 compatibility check).
    pub target_device_type: TargetDeviceType,
}

/// Deployable device-type target. The S-SOL-05 deploy compatibility check is a
/// plain string match, so a free-text typo at upload would mint a package no
/// deploy can ever match — upload and deploy both validate against this closed
/// enum (#089 Sage / TASK-154 ④). It is exposed in the `OpenAPI` schema so the
/// client derives its options from `generated.ts` instead of keeping a
/// hand-written mirror (#102 Sage).
//
// Retroactivity (#102 Sage 이월, recorded #104) — plain comment on purpose:
// doc comments leak into the OpenAPI description (#097 lesson). Tightening
// the allowlist stranded no stored package — at adoption time `sw_packages`
// held zero rows with an out-of-enum `target_device_type` (the pre-enum
// free-text era left no legacy rows), so no migration/backfill was needed.
// If a variant is ever *removed*, re-run that count first — removal with
// matching rows would orphan deployables.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum TargetDeviceType {
    Server,
    RobotController,
    ChargerFw,
}

impl TargetDeviceType {
    /// The wire/DB string for this target (serde `snake_case`).
    fn as_str(self) -> &'static str {
        match self {
            Self::Server => "server",
            Self::RobotController => "robot_controller",
            Self::ChargerFw => "charger_fw",
        }
    }

    /// Parse a raw multipart field, listing the allowed values on failure.
    fn parse(raw: &str) -> Result<Self, ApiError> {
        serde_json::from_value(Value::String(raw.to_owned())).map_err(|_| {
            ApiError::Validation(format!(
                "unknown target_device_type '{raw}' (allowed: server, robot_controller, charger_fw)"
            ))
        })
    }
}

/// `/sw-packages` routes. The upload route carries a raised body limit.
///
/// Catalog mutations (`create`/`delete`) are narrowed to Developer by a layer
/// rather than a line in the handler — see
/// [`crate::auth::require_package_register_layer`] for why the check has to
/// precede the extractors. `deploy` is not narrowed: it is the install axis, and
/// the router group's Administrator rung is the right one for it.
pub fn routes() -> Router<AppState> {
    let register_only = || middleware::from_fn(crate::auth::require_package_register_layer);
    Router::new()
        .route(
            "/sw-packages",
            get(list).post(create.layer(register_only())),
        )
        .route(
            "/sw-packages/{id}",
            get(get_one).delete(delete.layer(register_only())),
        )
        .route("/sw-packages/{id}/deploy", post(deploy))
        .layer(DefaultBodyLimit::max(MAX_UPLOAD_BYTES))
}

async fn list(
    State(state): State<AppState>,
    Query(raw): Query<HashMap<String, String>>,
) -> ApiResult<Json<Paged<SwPackage>>> {
    let params = PageParams::from_query(&raw)?;
    Ok(Json(fetch_page(&state.pool, &SPEC, &params, None).await?))
}

async fn get_one(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<SwPackage>> {
    Ok(Json(fetch(&state, id).await?))
}

/// Upload + register a package: verify the Ed25519 signature over the raw bytes
/// (BR-SOL-04 — reject on failure), compute the SHA-256 hash, write the file
/// under the OTA storage root, then insert the metadata row.
///
/// **Developer only** (Master #141, ADR-046 §3-1): putting an artifact on the
/// shelf runs nothing, and it is the one rung an Administrator does not reach.
/// The rung is enforced by a layer in [`routes`], before the upload is read.
async fn create(
    State(state): State<AppState>,
    mut multipart: Multipart,
) -> ApiResult<(StatusCode, Json<SwPackage>)> {
    let mut name = None;
    let mut version = None;
    let mut target_device_type = None;
    let mut signature_hex = None;
    let mut file: Option<Vec<u8>> = None;

    while let Some(field) = multipart.next_field().await.map_err(bad_multipart)? {
        let field_name = field.name().map(str::to_owned);
        match field_name.as_deref() {
            Some("name") => name = Some(field.text().await.map_err(bad_multipart)?),
            Some("version") => version = Some(field.text().await.map_err(bad_multipart)?),
            Some("target_device_type") => {
                target_device_type = Some(field.text().await.map_err(bad_multipart)?);
            }
            Some("signature") => signature_hex = Some(field.text().await.map_err(bad_multipart)?),
            Some("file") => file = Some(field.bytes().await.map_err(bad_multipart)?.to_vec()),
            _ => {}
        }
    }

    let name = required(name, "name")?;
    let version = required(version, "version")?;
    let target_device_type =
        TargetDeviceType::parse(&required(target_device_type, "target_device_type")?)?;
    let signature_hex = required(signature_hex, "signature")?;
    let file = file.ok_or_else(|| ApiError::BadRequest("missing file field".to_owned()))?;

    // BR-SOL-04: verify the signature over the raw bytes; reject on any failure.
    verify_signature(&state, &file, &signature_hex)?;

    let package_hash = sha256_hex(&file);
    let storage_path = state.ota.storage_root.join(format!("{package_hash}.bin"));
    write_package(&storage_path, &file).await?;

    let row = sqlx::query_as::<_, SwPackage>(
        "INSERT INTO sw_packages
            (name, version, target_device_type, package_hash, signature,
             file_size_bytes, storage_path)
         VALUES ($1, $2, $3, $4, $5, $6, $7)
         RETURNING *",
    )
    .bind(&name)
    .bind(&version)
    .bind(target_device_type.as_str())
    .bind(&package_hash)
    .bind(&signature_hex)
    .bind(i64::try_from(file.len()).ok())
    .bind(storage_path.to_string_lossy().as_ref())
    .fetch_one(&state.pool)
    .await?;

    Ok((StatusCode::CREATED, Json(row)))
}

/// Delete a package and best-effort remove its stored file.
///
/// **Developer only** — taking an artifact off the shelf is the inverse of
/// putting it there, so it sits at the same rung as [`create`] and is gated by
/// the same layer.
async fn delete(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<StatusCode> {
    let pkg = fetch(&state, id).await?;
    sqlx::query("DELETE FROM sw_packages WHERE id = $1")
        .bind(id)
        .execute(&state.pool)
        .await?;
    // A missing file must not fail the delete (the row is already gone).
    let _ = tokio::fs::remove_file(&pkg.storage_path).await;
    Ok(StatusCode::NO_CONTENT)
}

/// Validate a package for deployment to a device type. Re-reads the stored file
/// and re-checks integrity (SHA-256) and the Ed25519 signature (BR-SOL-04),
/// then the target-device-type compatibility (S-SOL-05). Returns a deployment
/// descriptor; the agent rollout itself is deferred to MS-008.
async fn deploy(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<DeployRequest>,
) -> ApiResult<Json<Value>> {
    let pkg = fetch(&state, id).await?;

    let bytes = tokio::fs::read(&pkg.storage_path)
        .await
        .map_err(|e| ApiError::Internal(format!("cannot read package file: {e}")))?;

    // Integrity: the stored file must still hash to the recorded value.
    if sha256_hex(&bytes) != pkg.package_hash {
        return Err(ApiError::Validation(
            "package hash mismatch; file integrity check failed".to_owned(),
        ));
    }

    // BR-SOL-04: re-verify the signature before any deployment.
    verify_signature(&state, &bytes, &pkg.signature)?;

    // S-SOL-05: the package's target device type must match the deploy target.
    if pkg.target_device_type != body.target_device_type.as_str() {
        return Err(ApiError::Validation(format!(
            "incompatible target device type: package is for '{}', requested '{}'",
            pkg.target_device_type,
            body.target_device_type.as_str()
        )));
    }

    Ok(Json(json!({
        "status": "validated",
        "package_id": pkg.id,
        "name": pkg.name,
        "version": pkg.version,
        "target_device_type": pkg.target_device_type,
        "package_hash": pkg.package_hash,
        "storage_path": pkg.storage_path,
        "note": "signature + integrity + compatibility verified; agent rollout deferred to MS-008",
    })))
}

/// Fetch a package or map a missing row to 404.
async fn fetch(state: &AppState, id: Uuid) -> ApiResult<SwPackage> {
    sqlx::query_as::<_, SwPackage>("SELECT * FROM sw_packages WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or(ApiError::NotFound)
}

/// Require a present, non-blank multipart text field.
fn required(value: Option<String>, field: &str) -> ApiResult<String> {
    value
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| ApiError::BadRequest(format!("missing or empty field: {field}")))
}

// RATIONALE: used as a `map_err` argument (`FnOnce(MultipartError) -> ApiError`),
// which must take the error by value; a reference would not satisfy the bound.
#[allow(clippy::needless_pass_by_value)]
fn bad_multipart(err: MultipartError) -> ApiError {
    ApiError::BadRequest(format!("invalid multipart upload: {err}"))
}

/// Verify a hex-encoded Ed25519 signature over `bytes` against the trusted key.
/// Any malformed signature or verification failure maps to a 422 (BR-SOL-04).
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
