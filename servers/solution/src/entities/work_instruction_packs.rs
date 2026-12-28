//! `work_instruction_packs` + `instruction_steps` + `work_instruction_versions`
//! — work instruction master data (`domain_model.md` §`WorkInstructionPack`).
//! See ADR-065.
//!
//! A work instruction is a detailed guide a humanoid robot reads, interprets
//! and carries out — the robot's own interpretation layer, separate from fleet
//! tasks. **Head + snapshots + pins**: the pack row is the editable head
//! (`version` = head number), `work_instruction_versions` freezes each
//! version's content, and a solution pins `{pack_id, version}` in
//! `work_instruction_pins`.
//!
//! Rules: when no non-draft solution pins the head version, a `PUT` rewrites
//! it in place (refreshing its snapshot row); when one does, the save becomes
//! `version + 1`. A restore is a save that writes an old snapshot's content to
//! the head and records `restored_from`. There is no approval workflow — the
//! version a live solution pins is the version in use.
//!
//! Safety invariant **BR-ROB-06**: content whose `pack_hash` (SHA-256, computed
//! by the server from the content) does not match must not run. Each snapshot
//! row carries its own version's hash.

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::prelude::FromRow;
use std::collections::HashMap;
use utoipa::ToSchema;
use uuid::Uuid;

use super::protocols::ReferencedBy;
use crate::app::AppState;
use crate::auth::AuthUser;
use crate::error::{ApiError, ApiResult};
use crate::message_codes as codes;
use crate::page::{
    ExactKind, ListSpec, PageParams, Paged, expected_updated_at, fetch_page, json_with_etag,
    stale_or_missing,
};

/// Reads go through `work_instruction_rows`: no `pack_data` blob, plus
/// how many solutions pin the pack.
const SPEC: ListSpec = ListSpec {
    table: "work_instruction_rows",
    sortable: &["name", "version", "created_at", "updated_at"],
    filter_exact: &[("organization_id", ExactKind::Uuid)],
    filter_like: &["name"],
};

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct WorkInstructionPack {
    pub id: Uuid,
    pub name: String,
    pub pack_hash: String,
    /// Head version — what a new pin would take.
    pub version: i32,
    pub zone_binding: Option<serde_json::Value>,
    /// Organization label (ADR-030) — a filter aid, not an access boundary.
    pub organization_id: Option<Uuid>,
    /// Solutions that pin this pack at any version.
    pub referenced_by_count: i64,
    #[sqlx(flatten)]
    pub referenced_by: ReferencedBy,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct InstructionStep {
    pub id: Uuid,
    pub pack_id: Uuid,
    pub sequence: i32,
    pub step_type: String,
    pub parameters: serde_json::Value,
}

/// Detail response — the pack plus its steps in ascending `sequence`.
#[derive(Debug, Serialize, ToSchema)]
pub struct PackDetail {
    pub pack: WorkInstructionPack,
    pub steps: Vec<InstructionStep>,
}

/// Step input. The server assigns `sequence` from the array order (0-based).
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct StepInput {
    pub step_type: String,
    pub parameters: serde_json::Value,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertPack {
    pub name: String,
    #[serde(default)]
    pub steps: Vec<StepInput>,
    /// Applied on create only; ignored on `PUT`. The edit form does not carry
    /// it, so writing it on update would erase it on every save.
    #[serde(default)]
    pub zone_binding: Option<serde_json::Value>,
    /// Organization label; `null` clears it. Unlike `zone_binding` this *is*
    /// applied on edit — the form carries it, so a save cannot silently drop it.
    pub organization_id: Option<Uuid>,
}

/// One frozen version of a pack, with who saved it and whether it came from a
/// restore (ADR-065).
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct WorkInstructionVersion {
    pub pack_id: Uuid,
    pub version: i32,
    pub name: String,
    pub pack_hash: String,
    /// `[{ step_type, parameters }]` in sequence order.
    pub steps: serde_json::Value,
    pub zone_binding: Option<serde_json::Value>,
    /// The version this one re-published, when it came from a restore.
    pub restored_from: Option<i32>,
    pub created_by: Option<Uuid>,
    pub created_by_name: Option<String>,
    /// Non-draft solutions pinning exactly this version.
    pub referenced_by: i64,
    pub created_at: DateTime<Utc>,
}

/// One solution that pins the pack — `GET /work-instructions/{id}/pins`.
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct WorkInstructionReference {
    pub solution_id: Uuid,
    pub solution_name: String,
    /// `draft` | `live` | `retired`.
    pub lifecycle: String,
    pub organization_id: Option<Uuid>,
    pub version: Option<i32>,
}

/// `pack_hash` = SHA-256 of the content (name + ordered steps). Only the server
/// computes it, so a client cannot forge it (BR-ROB-06). Step order is the
/// sequence, so reordering steps changes the hash too.
fn content_hash(name: &str, steps: &[StepInput]) -> String {
    #[derive(Serialize)]
    struct Canon<'a> {
        name: &'a str,
        steps: &'a [StepInput],
    }
    let bytes = serde_json::to_vec(&Canon { name, steps }).unwrap_or_default();
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    format!("{:x}", hasher.finalize())
}

/// `/work-instructions` routes.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/work-instructions", get(list).post(create))
        .route(
            "/work-instructions/{id}",
            get(get_one).put(update).delete(delete),
        )
        .route("/work-instructions/{id}/pins", get(list_references))
        .route("/work-instructions/{id}/versions", get(list_versions))
        .route(
            "/work-instructions/{id}/versions/{version}",
            get(get_version),
        )
        .route(
            "/work-instructions/{id}/versions/{version}/restore",
            post(restore_version),
        )
}

async fn list(
    State(state): State<AppState>,
    Query(raw): Query<HashMap<String, String>>,
) -> ApiResult<Json<Paged<WorkInstructionPack>>> {
    let params = PageParams::from_query(&raw)?;
    Ok(Json(fetch_page(&state.pool, &SPEC, &params, None).await?))
}

async fn fetch_pack(pool: &sqlx::PgPool, id: Uuid) -> ApiResult<WorkInstructionPack> {
    sqlx::query_as::<_, WorkInstructionPack>("SELECT * FROM work_instruction_rows WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or(ApiError::NotFound)
}

async fn fetch_steps(pool: &sqlx::PgPool, pack_id: Uuid) -> ApiResult<Vec<InstructionStep>> {
    Ok(sqlx::query_as::<_, InstructionStep>(
        "SELECT id, pack_id, sequence, step_type, parameters
         FROM instruction_steps WHERE pack_id = $1 ORDER BY sequence",
    )
    .bind(pack_id)
    .fetch_all(pool)
    .await?)
}

async fn fetch_version(
    pool: &sqlx::PgPool,
    pack_id: Uuid,
    version: i32,
) -> ApiResult<WorkInstructionVersion> {
    sqlx::query_as::<_, WorkInstructionVersion>(
        "SELECT * FROM work_instruction_version_rows WHERE pack_id = $1 AND version = $2",
    )
    .bind(pack_id)
    .bind(version)
    .fetch_optional(pool)
    .await?
    .ok_or(ApiError::NotFound)
}

async fn detail(state: &AppState, id: Uuid) -> ApiResult<Response> {
    let pack = fetch_pack(&state.pool, id).await?;
    let steps = fetch_steps(&state.pool, id).await?;
    let updated_at = pack.updated_at;
    Ok(json_with_etag(updated_at, PackDetail { pack, steps }))
}

async fn get_one(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Response> {
    detail(&state, id).await
}

/// Whether a non-draft solution pins `id` at its head version — the case where
/// an edit must become a new version rather than rewrite the pinned one.
///
/// Locks the head row inside `tx` and decides under the lock. Promotion locks the
/// heads it pins for share before it publishes the pins, so an edit either waits
/// for the promotion and then finds its pin, or commits first and the promotion
/// pins the rewrite. Deciding before the lock would let a pin land between the
/// decision and the rewrite of the pinned version. See ADR-065.
async fn head_pinned_by_non_draft(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: Uuid,
) -> ApiResult<bool> {
    let version: i32 =
        sqlx::query_scalar("SELECT version FROM work_instruction_packs WHERE id = $1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut **tx)
            .await?
            .ok_or(ApiError::NotFound)?;
    let pin = json!([{ "pack_id": id, "version": version }]);
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (
            SELECT 1 FROM solutions
            WHERE lifecycle <> 'draft' AND work_instruction_pins @> $1::jsonb
         )",
    )
    .bind(pin)
    .fetch_one(&mut **tx)
    .await?)
}

/// Inserts the steps into the pack inside `tx`; array order = `sequence`
/// (0-based).
async fn insert_steps(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    pack_id: Uuid,
    steps: &[StepInput],
) -> ApiResult<()> {
    for (i, step) in steps.iter().enumerate() {
        let sequence =
            i32::try_from(i).map_err(|_| ApiError::Validation("too many steps".to_owned()))?;
        sqlx::query(
            "INSERT INTO instruction_steps (pack_id, sequence, step_type, parameters)
             VALUES ($1, $2, $3, $4)",
        )
        .bind(pack_id)
        .bind(sequence)
        .bind(&step.step_type)
        .bind(&step.parameters)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

/// Write (or refresh) the snapshot row of `version` from the head inside `tx` —
/// content, hash, who saved and (for a restore) which version it re-published.
async fn snapshot(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: Uuid,
    version: i32,
    user: Uuid,
    restored_from: Option<i32>,
) -> ApiResult<()> {
    sqlx::query(
        "INSERT INTO work_instruction_versions
            (pack_id, version, name, pack_hash, steps, zone_binding, created_by, restored_from)
         SELECT p.id, $2, p.name, p.pack_hash,
                COALESCE((SELECT jsonb_agg(jsonb_build_object('step_type', s.step_type,
                                                              'parameters', s.parameters)
                                           ORDER BY s.sequence)
                            FROM instruction_steps s WHERE s.pack_id = p.id), '[]'::jsonb),
                p.zone_binding, $3, $4
           FROM work_instruction_packs p WHERE p.id = $1
         ON CONFLICT (pack_id, version) DO UPDATE SET
            name = EXCLUDED.name, pack_hash = EXCLUDED.pack_hash, steps = EXCLUDED.steps,
            zone_binding = EXCLUDED.zone_binding, created_by = EXCLUDED.created_by,
            restored_from = EXCLUDED.restored_from, created_at = now()",
    )
    .bind(id)
    .bind(version)
    .bind(user)
    .bind(restored_from)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<UpsertPack>,
) -> ApiResult<(StatusCode, Json<PackDetail>)> {
    let hash = content_hash(&body.name, &body.steps);
    let mut tx = state.pool.begin().await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO work_instruction_packs (name, pack_hash, zone_binding, organization_id)
         VALUES ($1, $2, $3, $4)
         RETURNING id",
    )
    .bind(&body.name)
    .bind(&hash)
    .bind(&body.zone_binding)
    .bind(body.organization_id)
    .fetch_one(&mut *tx)
    .await?;
    insert_steps(&mut tx, id, &body.steps).await?;
    snapshot(&mut tx, id, 1, user.user_id, None).await?;
    tx.commit().await?;
    let pack = fetch_pack(&state.pool, id).await?;
    let steps = fetch_steps(&state.pool, id).await?;
    Ok((StatusCode::CREATED, Json(PackDetail { pack, steps })))
}

/// Replace the head's content. `zone_binding` is set on create only — the edit
/// form does not carry it, so touching it here would null it on every save.
/// The If-Match check is part of the `UPDATE` predicate.
async fn update(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    user: AuthUser,
    Json(body): Json<UpsertPack>,
) -> ApiResult<Response> {
    let expected = expected_updated_at(&headers)?;
    let hash = content_hash(&body.name, &body.steps);
    // A pinned head must stay what the non-draft solution pinned: the edit
    // becomes the next version. An unpinned head is rewritten in place.
    let mut tx = state.pool.begin().await?;
    let bump = i32::from(head_pinned_by_non_draft(&mut tx, id).await?);
    let version: Option<i32> = sqlx::query_scalar(
        "UPDATE work_instruction_packs SET
            name = $2, pack_hash = $3, organization_id = $5,
            version = version + $6, updated_at = now()
         WHERE id = $1 AND ($4::timestamptz IS NULL OR updated_at = $4)
         RETURNING version",
    )
    .bind(id)
    .bind(&body.name)
    .bind(&hash)
    .bind(expected)
    .bind(body.organization_id)
    .bind(bump)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(version) = version else {
        tx.rollback().await?;
        return Err(stale_or_missing(&state.pool, SPEC.table, id).await);
    };
    // Replace every step (sequences are reassigned).
    sqlx::query("DELETE FROM instruction_steps WHERE pack_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    insert_steps(&mut tx, id, &body.steps).await?;
    snapshot(&mut tx, id, version, user.user_id, None).await?;
    tx.commit().await?;
    detail(&state, id).await
}

/// Delete — refused (409) while any solution pins the pack.
async fn delete(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> ApiResult<StatusCode> {
    let expected = expected_updated_at(&headers)?;
    let current = fetch_pack(&state.pool, id).await?;
    if current.referenced_by_count > 0 {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::WORK_INSTRUCTION_PINNED,
            [("count", current.referenced_by_count.to_string())],
            format!(
                "work instruction is pinned by {} solution(s)",
                current.referenced_by_count
            ),
        ));
    }
    let mut tx = state.pool.begin().await?;
    // Steps go first: the `instruction_steps.pack_id` foreign key has no
    // cascade, so deleting the pack first violates it (snapshots do cascade).
    // A stale If-Match leaves the pack delete at zero rows, and the rollback
    // restores the steps too.
    sqlx::query("DELETE FROM instruction_steps WHERE pack_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    let result = sqlx::query(
        "DELETE FROM work_instruction_packs
         WHERE id = $1 AND ($2::timestamptz IS NULL OR updated_at = $2)",
    )
    .bind(id)
    .bind(expected)
    .execute(&mut *tx)
    .await?;
    if result.rows_affected() == 0 {
        tx.rollback().await?;
        return Err(stale_or_missing(&state.pool, SPEC.table, id).await);
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `GET /work-instructions/{id}/pins` — every solution that pins the pack,
/// live first, then retired, then drafts, each group by name.
async fn list_references(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<WorkInstructionReference>>> {
    fetch_pack(&state.pool, id).await?;
    let rows = sqlx::query_as::<_, WorkInstructionReference>(
        "SELECT s.id AS solution_id,
                s.name AS solution_name,
                s.lifecycle,
                s.organization_id,
                (SELECT (pin->>'version')::int FROM jsonb_array_elements(s.work_instruction_pins) pin
                  WHERE pin->>'pack_id' = $1::text LIMIT 1) AS version
           FROM solutions s
          WHERE s.work_instruction_pins @> jsonb_build_array(jsonb_build_object('pack_id', $1::text))
          ORDER BY (s.lifecycle = 'live') DESC, (s.lifecycle = 'retired') DESC, s.name",
    )
    .bind(id)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

async fn list_versions(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<WorkInstructionVersion>>> {
    fetch_pack(&state.pool, id).await?;
    let rows = sqlx::query_as::<_, WorkInstructionVersion>(
        "SELECT * FROM work_instruction_version_rows WHERE pack_id = $1 ORDER BY version",
    )
    .bind(id)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

/// `GET /work-instructions/{id}/versions/{version}` — what a pin resolves to.
async fn get_version(
    State(state): State<AppState>,
    Path((id, version)): Path<(Uuid, i32)>,
) -> ApiResult<Json<WorkInstructionVersion>> {
    Ok(Json(fetch_version(&state.pool, id, version).await?))
}

/// `POST /work-instructions/{id}/versions/{version}/restore` — the old
/// snapshot's content becomes the head again (ADR-065): a pinned head moves
/// to `head + 1`, an unpinned one is rewritten in place; either way the
/// resulting snapshot says `restored_from`. No body. Pins do not move, and
/// `zone_binding` stays the head's. 409 when `version` is already the head.
async fn restore_version(
    State(state): State<AppState>,
    Path((id, version)): Path<(Uuid, i32)>,
    user: AuthUser,
) -> ApiResult<Response> {
    let current = fetch_pack(&state.pool, id).await?;
    if version == current.version {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::WORK_INSTRUCTION_ALREADY_HEAD,
            [],
            "this is already the head version — nothing to restore",
        ));
    }
    let from = fetch_version(&state.pool, id, version).await?;
    let steps: Vec<StepInput> = serde_json::from_value(from.steps.clone()).map_err(|e| {
        ApiError::coded(
            StatusCode::CONFLICT,
            codes::WORK_INSTRUCTION_SNAPSHOT_UNREADABLE,
            [("version", version.to_string()), ("reason", e.to_string())],
            format!("snapshot v{version} is unreadable: {e}"),
        )
    })?;
    let mut tx = state.pool.begin().await?;
    let bump = i32::from(head_pinned_by_non_draft(&mut tx, id).await?);
    let new_version: i32 = sqlx::query_scalar(
        "UPDATE work_instruction_packs SET
            name = $2, pack_hash = $3, version = version + $4, updated_at = now()
         WHERE id = $1
         RETURNING version",
    )
    .bind(id)
    .bind(&from.name)
    .bind(&from.pack_hash)
    .bind(bump)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM instruction_steps WHERE pack_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    insert_steps(&mut tx, id, &steps).await?;
    snapshot(&mut tx, id, new_version, user.user_id, Some(version)).await?;
    tx.commit().await?;
    detail(&state, id).await
}
