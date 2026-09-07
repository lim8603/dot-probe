//! `work_instruction_packs` + `instruction_steps` + `work_instruction_versions`
//! — 작업지시서 기준정보 (`domain_model.md` §`WorkInstructionPack`, TASK-137
//! 스코프 B → ADR-065 한 버전 모델, TASK-177 S0).
//!
//! 작업지시서 = AGI 휴머노이드가 읽고 해석해 수행하는 상세 가이드(로봇 내부 해석
//! 층 — Fleet Task와 분리). **머리 + 스냅샷 + 핀**: 팩 행이 편집 가능한 머리
//! (`version` = 머리 번호)이고, `work_instruction_versions` 가 버전마다 콘텐츠를
//! 얼려 둔다. 솔루션은 `work_instruction_pins` 로 `{pack_id, version}` 을 핀한다.
//!
//! 규칙(ADR-065 결정 2·3·5): 아무 비초안 솔루션도 머리 버전을 핀하지 않았으면
//! PUT 은 제자리(스냅샷 행 갱신) · 핀하고 있으면 `version + 1` 로 저장 · 복원은
//! 옛 스냅샷 본문을 머리에 쓰는 저장(`restored_from` 기록). 승인 워크플로
//! (Draft → Review → Approved · submit/approve/reject/clone)는 0053 에서 걷었다 —
//! 라이브 솔루션이 핀한 버전이 곧 쓰이는 버전이다.
//!
//! 안전 불변식 **BR-ROB-06**: `pack_hash`(SHA-256, 서버가 콘텐츠에서 계산)
//! 불일치 시 실행 금지 — 스냅샷 행도 그 버전의 해시를 든다.
//! `zone_binding`·`pack_data` 블롭은 이월(A 스코프).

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
use crate::page::{
    ExactKind, ListSpec, PageParams, Paged, expected_updated_at, fetch_page, json_with_etag,
    stale_or_missing,
};

/// Reads go through `work_instruction_rows` (0053): no `pack_data` blob, plus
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

/// 상세 응답 — 팩 + 순차 스텝(sequence 오름차순).
#[derive(Debug, Serialize, ToSchema)]
pub struct PackDetail {
    pub pack: WorkInstructionPack,
    pub steps: Vec<InstructionStep>,
}

/// 스텝 입력 — sequence 는 서버가 배열 순서로 배정한다(0-based).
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
    /// 생성 시에만 반영. 편집(PUT) 시 무시 — 편집 폼이 값을 싣지 않으므로 갱신하면
    /// 소실된다(#097). 편집 UI 도입 시 update 갱신 대상으로 되돌릴 것.
    #[serde(default)]
    pub zone_binding: Option<serde_json::Value>,
    /// Organization label; `null` clears it. Unlike `zone_binding` this *is*
    /// applied on edit — the form carries it, so a save cannot silently drop it.
    pub organization_id: Option<Uuid>,
}

/// One frozen version of a pack — the 「버전」 tab row (ADR-065 Amendment 1:
/// publisher and origin are facts, nobody writes a note).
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

/// `pack_hash` = 콘텐츠(명칭 + 순차 스텝)의 SHA-256. 서버만 계산한다(위조 불가,
/// BR-ROB-06). 스텝 순서가 곧 sequence 라 순서 변경도 해시를 바꾼다.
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

/// Whether a non-draft solution pins `id` at exactly `version` — the case
/// where an edit must become a new version rather than rewrite the pinned one.
async fn pinned_by_non_draft(state: &AppState, id: Uuid, version: i32) -> ApiResult<bool> {
    let pin = json!([{ "pack_id": id, "version": version }]);
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (
            SELECT 1 FROM solutions
            WHERE lifecycle <> 'draft' AND work_instruction_pins @> $1::jsonb
         )",
    )
    .bind(pin)
    .fetch_one(&state.pool)
    .await?)
}

/// 스텝을 팩에 삽입(트랜잭션 내부). 배열 순서 = sequence(0-based).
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

/// Replace the head's content. `family_id`·승인 축은 사라졌고(0053) `zone_binding`
/// 은 create 로만 설정된다 — 편집 폼이 값을 싣지 않으므로 여기서 건드리면 매
/// 저장마다 NULL 로 소실된다(#097 리뷰). If-Match 원자 술어.
async fn update(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    user: AuthUser,
    Json(body): Json<UpsertPack>,
) -> ApiResult<Response> {
    let expected = expected_updated_at(&headers)?;
    let current = fetch_pack(&state.pool, id).await?;
    let hash = content_hash(&body.name, &body.steps);
    // A pinned head must stay what the live solution pinned: the edit becomes
    // the next version. An unpinned head is rewritten in place (ADR-065 결정 2·3).
    let bump = i32::from(pinned_by_non_draft(&state, id, current.version).await?);
    let mut tx = state.pool.begin().await?;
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
    // 스텝 전량 교체(순서 재배정).
    sqlx::query("DELETE FROM instruction_steps WHERE pack_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    insert_steps(&mut tx, id, &body.steps).await?;
    snapshot(&mut tx, id, version, user.user_id, None).await?;
    tx.commit().await?;
    detail(&state, id).await
}

/// Delete — refused while any solution pins the pack (the approval-era
/// "approved packs are immutable" rule became "a pinned version is immutable").
async fn delete(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> ApiResult<StatusCode> {
    let expected = expected_updated_at(&headers)?;
    let current = fetch_pack(&state.pool, id).await?;
    if current.referenced_by_count > 0 {
        return Err(ApiError::Conflict(format!(
            "work instruction is pinned by {} solution(s)",
            current.referenced_by_count
        )));
    }
    let mut tx = state.pool.begin().await?;
    // 스텝을 먼저 지운다 — `instruction_steps.pack_id` FK 가 팩을 참조하므로
    // 팩을 먼저 지우면 제약 위반이 난다(스냅샷은 CASCADE). If-Match 가 stale 이면
    // 팩 DELETE 가 0행이 되고 트랜잭션을 롤백해 스텝 삭제까지 원복한다.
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
/// live first: the 「참조 솔루션」 table and the save-time notice.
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
/// snapshot's content becomes the head again (ADR-065 결정 5): a pinned head
/// moves to `version + 1`, an unpinned one is rewritten in place; either way
/// the resulting snapshot says `restored_from`. No body. Pins do not move.
async fn restore_version(
    State(state): State<AppState>,
    Path((id, version)): Path<(Uuid, i32)>,
    user: AuthUser,
) -> ApiResult<Response> {
    let current = fetch_pack(&state.pool, id).await?;
    if version == current.version {
        return Err(ApiError::Conflict(
            "this is already the head version — nothing to restore".to_owned(),
        ));
    }
    let from = fetch_version(&state.pool, id, version).await?;
    let steps: Vec<StepInput> = serde_json::from_value(from.steps.clone())
        .map_err(|e| ApiError::Conflict(format!("snapshot v{version} is unreadable: {e}")))?;
    let bump = i32::from(pinned_by_non_draft(&state, id, current.version).await?);
    let mut tx = state.pool.begin().await?;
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
