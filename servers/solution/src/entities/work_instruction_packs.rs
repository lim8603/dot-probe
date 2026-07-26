//! `work_instruction_packs` + `instruction_steps` — 작업지시서 기준정보
//! (`domain_model.md` §`WorkInstructionPack`, TASK-137 스코프 B).
//!
//! 작업지시서 = AGI 휴머노이드가 읽고 해석해 수행하는 상세 가이드(로봇 내부 해석
//! 층 — Fleet Task와 분리). 2-tier: 팩(메타 + 승인 상태) + 순차 스텝.
//!
//! 안전 불변식:
//! - **BR-SOL-08**: Approved 팩만 사용 가능 · 승인 시 같은 계보(`family_id`)의
//!   이전 Approved 버전을 자동 비활성(→ `Superseded`).
//! - **BR-ROB-06**: `pack_hash`(SHA-256, 서버가 콘텐츠에서 계산) 불일치 시 실행 금지.
//!
//! 승인 상태머신: `Draft → Review → Approved`(+ 밀려난 이전 버전 = `Superseded`).
//! 편집(PUT)은 Draft 에서만. `zone_binding`·`pack_data` 블롭은 이월(A 스코프).

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::prelude::FromRow;
use std::collections::HashMap;
use utoipa::ToSchema;
use uuid::Uuid;

use super::audit;
use crate::app::AppState;
use crate::auth::{AuthUser, ClientIp};
use crate::error::{ApiError, ApiResult};
use crate::page::{
    ExactKind, ListSpec, PageParams, Paged, expected_updated_at, fetch_page, json_with_etag,
    stale_or_missing,
};

/// 승인 상태값 (`domain_model.md` §`WorkInstructionPack` `ApprovalState` + BR-SOL-08).
const DRAFT: &str = "Draft";
const REVIEW: &str = "Review";
const APPROVED: &str = "Approved";
// 비활성 상태값 "Superseded" 는 승인 트랜잭션의 SQL 리터럴로만 쓰인다(BR-SOL-08).

/// `pack_data`(BYTEA)를 제외한 조회 칼럼 — 블롭은 스코프 B 밖이라 응답에 싣지 않는다.
const COLS: &str = "id, name, family_id, pack_hash, approval_state, zone_binding, approved_by, approved_at, organization_id, created_at, updated_at";

const SPEC: ListSpec = ListSpec {
    table: "work_instruction_packs",
    sortable: &["name", "approval_state", "created_at", "updated_at"],
    filter_exact: &[("organization_id", ExactKind::Uuid)],
    filter_like: &["name"],
};

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct WorkInstructionPack {
    pub id: Uuid,
    pub name: String,
    pub family_id: Uuid,
    pub pack_hash: String,
    pub approval_state: String,
    pub zone_binding: Option<serde_json::Value>,
    pub approved_by: Option<Uuid>,
    pub approved_at: Option<DateTime<Utc>>,
    /// Organization label (ADR-030) — a filter aid, not an access boundary.
    pub organization_id: Option<Uuid>,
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
    /// 생성 시: `None`=새 계보, `Some`=해당 계보의 새 버전. 편집(PUT) 시 무시.
    #[serde(default)]
    pub family_id: Option<Uuid>,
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
        .route("/work-instructions/{id}/submit", post(submit))
        .route("/work-instructions/{id}/approve", post(approve))
        .route("/work-instructions/{id}/reject", post(reject))
        .route("/work-instructions/{id}/clone", post(clone_pack))
}

async fn list(
    State(state): State<AppState>,
    Query(raw): Query<HashMap<String, String>>,
) -> ApiResult<Json<Paged<WorkInstructionPack>>> {
    let params = PageParams::from_query(&raw)?;
    Ok(Json(fetch_page(&state.pool, &SPEC, &params, None).await?))
}

/// 팩 한 건 조회 — `SELECT *` 는 `pack_data` BYTEA 를 끌어와 `FromRow` 가 깨지므로
/// 명시 칼럼만 읽는다.
async fn fetch_pack(pool: &sqlx::PgPool, id: Uuid) -> ApiResult<WorkInstructionPack> {
    sqlx::query_as::<_, WorkInstructionPack>(&format!(
        "SELECT {COLS} FROM work_instruction_packs WHERE id = $1"
    ))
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

async fn get_one(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Response> {
    let pack = fetch_pack(&state.pool, id).await?;
    let steps = fetch_steps(&state.pool, id).await?;
    let updated_at = pack.updated_at;
    Ok(json_with_etag(updated_at, PackDetail { pack, steps }))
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

async fn create(
    State(state): State<AppState>,
    Json(body): Json<UpsertPack>,
) -> ApiResult<(StatusCode, Json<PackDetail>)> {
    let hash = content_hash(&body.name, &body.steps);
    let mut tx = state.pool.begin().await?;
    // family_id 미지정이면 DB 가 새 계보를 만든다(COALESCE + gen_random_uuid).
    let pack = sqlx::query_as::<_, WorkInstructionPack>(&format!(
        "INSERT INTO work_instruction_packs
            (name, family_id, pack_hash, approval_state, zone_binding, organization_id)
         VALUES ($1, COALESCE($2, gen_random_uuid()), $3, 'Draft', $4, $5)
         RETURNING {COLS}"
    ))
    .bind(&body.name)
    .bind(body.family_id)
    .bind(&hash)
    .bind(&body.zone_binding)
    .bind(body.organization_id)
    .fetch_one(&mut *tx)
    .await?;
    insert_steps(&mut tx, pack.id, &body.steps).await?;
    tx.commit().await?;
    let steps = fetch_steps(&state.pool, pack.id).await?;
    Ok((StatusCode::CREATED, Json(PackDetail { pack, steps })))
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(body): Json<UpsertPack>,
) -> ApiResult<Response> {
    let expected = expected_updated_at(&headers)?;
    let current = fetch_pack(&state.pool, id).await?;
    // 편집은 Draft 에서만 — 승인·검토·비활성 버전은 불변(BR-SOL-08). 새 버전은 clone.
    if current.approval_state != DRAFT {
        return Err(ApiError::Conflict(
            "only Draft packs can be edited; clone to make a new version".to_owned(),
        ));
    }
    let hash = content_hash(&body.name, &body.steps);
    let mut tx = state.pool.begin().await?;
    // family_id·승인 축·zone_binding 은 PUT 에서 불변 — 명칭/해시/스텝만 갱신. zone_binding
    // 은 create 로만 설정되며, 편집 폼이 값을 싣지 않으므로 여기서 건드리면 매 저장마다
    // NULL 로 소실된다(#097 리뷰). If-Match 원자 술어.
    let pack = sqlx::query_as::<_, WorkInstructionPack>(&format!(
        "UPDATE work_instruction_packs SET
            name = $2, pack_hash = $3, organization_id = $5, updated_at = now()
         WHERE id = $1 AND ($4::timestamptz IS NULL OR updated_at = $4)
         RETURNING {COLS}"
    ))
    .bind(id)
    .bind(&body.name)
    .bind(&hash)
    .bind(expected)
    .bind(body.organization_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(pack) = pack else {
        tx.rollback().await?;
        return Err(stale_or_missing(&state.pool, SPEC.table, id).await);
    };
    // 스텝 전량 교체(순서 재배정).
    sqlx::query("DELETE FROM instruction_steps WHERE pack_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    insert_steps(&mut tx, id, &body.steps).await?;
    tx.commit().await?;
    let steps = fetch_steps(&state.pool, id).await?;
    let updated_at = pack.updated_at;
    Ok(json_with_etag(updated_at, PackDetail { pack, steps }))
}

async fn delete(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> ApiResult<StatusCode> {
    let expected = expected_updated_at(&headers)?;
    let current = fetch_pack(&state.pool, id).await?;
    // Approved 는 삭제 불가 — 참조 안전. 대체는 새 버전 승인(Superseded 전이).
    if current.approval_state == APPROVED {
        return Err(ApiError::Conflict(
            "approved packs cannot be deleted; supersede with a new version".to_owned(),
        ));
    }
    let mut tx = state.pool.begin().await?;
    // 스텝을 먼저 지운다 — `instruction_steps.pack_id` FK 가 팩을 참조하므로
    // 팩을 먼저 지우면 제약 위반이 난다. If-Match 가 stale 이면 팩 DELETE 가
    // 0행이 되고 트랜잭션을 롤백해 스텝 삭제까지 원복한다.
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

/// 전이 한 건의 정의 — 상태쌍과 audit 액션명 (인자 수 제한 대응 묶음).
struct Transition {
    from: &'static str,
    to: &'static str,
    action: &'static str,
    /// Approved 전이 전용 부가 작업: `approved_by`/`approved_at` 스탬프 +
    /// 같은 계보의 이전 Approved 를 Superseded 로 비활성(BR-SOL-08).
    finalize_approval: bool,
}

/// 원자 전이 UPDATE 가 0행일 때의 단일 분류 — fetch 시점엔 상태가 맞았으므로
/// 남는 원인은 동시성뿐: If-Match 가 있었으면 412, 없었으면 상태 경합 409.
/// `transition`/`approve` 가 공유해 412/409 계약이 두 곳에서 드리프트하지
/// 않게 한다(#101 Sage).
fn concurrency_refusal(expected: Option<DateTime<Utc>>) -> ApiError {
    if expected.is_some() {
        ApiError::PreconditionFailed
    } else {
        ApiError::Conflict("state changed concurrently".to_owned())
    }
}

/// 상태 전이 헬퍼 — `from` 상태에서만 `to` 로 전이(그 외 409). If-Match 가 오면
/// 같은 술어에 태워 원자 검사하고(#097 B4 — 같은 리소스의 CRUD 와 계약 정렬),
/// 전이와 audit 기록(#097 B1)은 한 트랜잭션으로 커밋한다. 승인 전이는
/// `finalize_approval` 로 같은 골격에 태운다(#101 Sage — 412/409 계약이 두
/// 곳에서 드리프트하지 않게 단일 구현).
async fn transition(
    state: &AppState,
    id: Uuid,
    step: Transition,
    headers: &HeaderMap,
    user: &AuthUser,
    ip: &ClientIp,
) -> ApiResult<WorkInstructionPack> {
    let expected = expected_updated_at(headers)?;
    let current = fetch_pack(&state.pool, id).await?;
    if current.approval_state != step.from {
        return Err(ApiError::Conflict(format!(
            "expected {} state, found {}",
            step.from, current.approval_state
        )));
    }
    let stamp = if step.finalize_approval {
        ", approved_by = $5, approved_at = now()"
    } else {
        ""
    };
    let mut tx = state.pool.begin().await?;
    let sql = format!(
        "UPDATE work_instruction_packs SET approval_state = $2, updated_at = now(){stamp}
         WHERE id = $1 AND approval_state = $3
           AND ($4::timestamptz IS NULL OR updated_at = $4)
         RETURNING {COLS}"
    );
    let mut query = sqlx::query_as::<_, WorkInstructionPack>(&sql)
        .bind(id)
        .bind(step.to)
        .bind(step.from)
        .bind(expected);
    if step.finalize_approval {
        query = query.bind(user.user_id);
    }
    let pack = query.fetch_optional(&mut *tx).await?;
    let Some(pack) = pack else {
        tx.rollback().await?;
        return Err(concurrency_refusal(expected));
    };
    let mut detail = serde_json::json!({ "from": step.from, "to": step.to });
    if step.finalize_approval {
        // BR-SOL-08: 같은 계보의 다른 Approved 버전을 비활성. 승인은 로봇이
        // 실행할 수 있는 콘텐츠를 확정하는 거버넌스 행위 — 계보 비활성까지
        // 같은 audit 행에 싣는다(#097 B1).
        let superseded = sqlx::query(
            "UPDATE work_instruction_packs SET approval_state = 'Superseded', updated_at = now()
             WHERE family_id = $1 AND id <> $2 AND approval_state = 'Approved'",
        )
        .bind(pack.family_id)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        detail["superseded_count"] = superseded.rows_affected().into();
    }
    audit::record(
        &mut *tx,
        user.user_id,
        step.action,
        "work_instruction_pack",
        id,
        detail,
        ip.0.as_deref(),
    )
    .await?;
    tx.commit().await?;
    Ok(pack)
}

/// Draft → Review (검토 요청).
async fn submit(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    user: AuthUser,
    ip: ClientIp,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let step = Transition {
        from: DRAFT,
        to: REVIEW,
        action: "work_instruction.submit",
        finalize_approval: false,
    };
    let pack = transition(&state, id, step, &headers, &user, &ip).await?;
    Ok(json_with_etag(pack.updated_at, pack))
}

/// Review → Draft (반려).
async fn reject(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    user: AuthUser,
    ip: ClientIp,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let step = Transition {
        from: REVIEW,
        to: DRAFT,
        action: "work_instruction.reject",
        finalize_approval: false,
    };
    let pack = transition(&state, id, step, &headers, &user, &ip).await?;
    Ok(json_with_etag(pack.updated_at, pack))
}

/// Review → Approved (승인). `approved_by`=현재 사용자, 같은 계보의 이전 Approved
/// 를 Superseded 로 비활성(BR-SOL-08) — `transition` 골격 위에서 한 트랜잭션.
async fn approve(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    user: AuthUser,
    ip: ClientIp,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let step = Transition {
        from: REVIEW,
        to: APPROVED,
        action: "work_instruction.approve",
        finalize_approval: true,
    };
    let pack = transition(&state, id, step, &headers, &user, &ip).await?;
    Ok(json_with_etag(pack.updated_at, pack))
}

/// 새 버전 만들기 — 같은 계보(`family_id`)의 Draft 사본. 콘텐츠(명칭·스텝)를 복제,
/// 승인 축은 초기화. 원본 상태 무관(주로 Approved 에서 새 버전을 딴다).
async fn clone_pack(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<(StatusCode, Json<PackDetail>)> {
    let source = fetch_pack(&state.pool, id).await?;
    let steps = fetch_steps(&state.pool, id).await?;
    let mut tx = state.pool.begin().await?;
    let pack = sqlx::query_as::<_, WorkInstructionPack>(&format!(
        "INSERT INTO work_instruction_packs (name, family_id, pack_hash, approval_state, zone_binding)
         VALUES ($1, $2, $3, 'Draft', $4)
         RETURNING {COLS}"
    ))
    .bind(&source.name)
    .bind(source.family_id)
    .bind(&source.pack_hash)
    .bind(&source.zone_binding)
    .fetch_one(&mut *tx)
    .await?;
    for step in &steps {
        sqlx::query(
            "INSERT INTO instruction_steps (pack_id, sequence, step_type, parameters)
             VALUES ($1, $2, $3, $4)",
        )
        .bind(pack.id)
        .bind(step.sequence)
        .bind(&step.step_type)
        .bind(&step.parameters)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    let steps = fetch_steps(&state.pool, pack.id).await?;
    Ok((StatusCode::CREATED, Json(PackDetail { pack, steps })))
}
