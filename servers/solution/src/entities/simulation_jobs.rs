//! `simulation_jobs` + `simulation_reservations` — 시뮬레이션 작업 도메인
//! (ADR-043, TASK-158 ①).
//!
//! order-sim 의 예약(발행 규칙)·실행 설정을 Solution DB 의 1급 도메인으로 올린다
//! — 참조키 = 솔루션, 잡은 솔루션당 N개(시나리오) + **활성 1**. push
//! (`SyncSimulation`, TASK-158 ②)는 활성 잡만 나가므로 비활성 시나리오 편집은
//! 시뮬레이터에 닿지 않는다.
//!
//! 예약 행은 order-sim `Schedule` 의 전수 사상이다(#135 ⓪ 실사). `position` 은
//! 표시 순서이자 **발행 결정론의 일부** — order-sim 의 시드 RNG 가 예약 순서대로
//! 소모되므로(BR-004) 순서가 바뀌면 같은 시드도 다른 발행이 된다.
//!
//! 전 메서드(읽기 포함)가 Developer/Administrator 게이트 뒤에 있다 — IA-Q9
//! (#131): 시뮬레이션 표면은 읽기·제어 동일 등급. 기준정보의 "읽기 개방" 관례와
//! 다른 이유가 이것이라 `require_master_write` 그룹 밖에 마운트된다.
//!
//! 모든 변이는 커밋 뒤 `resync_simulation_solutions` 를 부른다(ADR-039 ⑦ 관용구)
//! — 해시 no-op 이 영향 분석을 대신하므로 비활성 시나리오 편집은 싼 왕복 한 번이고,
//! 라이브 솔루션은 그 함수의 `Running(Simulation)` SQL 필터가 구조로 제외한다(B33).

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::prelude::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use super::{audit, empty_array};
use crate::app::AppState;
use crate::auth::{AuthUser, ClientIp};
use crate::error::{ApiError, ApiResult};
use crate::page::{
    ExactKind, ListSpec, PageParams, Paged, expected_version, fetch_page, json_with_version_etag,
    stale_or_missing,
};

const SPEC: ListSpec = ListSpec {
    table: "simulation_jobs",
    sortable: &["name", "created_at", "updated_at"],
    filter_exact: &[("solution_id", ExactKind::Uuid)],
    filter_like: &["name"],
};

/// Step kinds a reservation may dictate (ADR-037). Mirrors the order-sim →
/// proto mapping, which folds *unknown* kinds into `move` silently — this
/// closed list at the editing surface is what keeps a typo from becoming a
/// surprise `move`.
const STEP_KINDS: [&str; 4] = ["move", "pick", "drop", "work_instruction"];

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SimulationJob {
    pub id: Uuid,
    pub solution_id: Uuid,
    pub name: String,
    /// Exactly one job per solution may be active — the push target (TASK-158 ②).
    pub active: bool,
    /// Speed multiplier (구 `ORDER_SIM_RATE`).
    pub rate: f64,
    /// RNG seed (구 `ORDER_SIM_SEED`) — 재현 = seed + snapshot (BR-004).
    pub seed: i64,
    /// Share of publications withdrawn on purpose (구 `ORDER_SIM_CANCEL_RATE`).
    pub cancel_rate: f64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub version: i32,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateSimulationJob {
    pub solution_id: Uuid,
    pub name: String,
    #[serde(default = "default_rate")]
    pub rate: f64,
    #[serde(default = "default_seed")]
    pub seed: i64,
    #[serde(default)]
    pub cancel_rate: f64,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateSimulationJob {
    pub name: String,
    pub rate: f64,
    pub seed: i64,
    pub cancel_rate: f64,
}

fn default_rate() -> f64 {
    1.0
}

fn default_seed() -> i64 {
    1
}

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SimulationReservation {
    pub id: Uuid,
    pub job_id: Uuid,
    /// Operator-facing name (usually the source station).
    pub name: String,
    pub origin: String,
    pub destination: String,
    pub payload_type: String,
    /// The source station's work cycle, in seconds.
    pub period_secs: i64,
    pub jitter_secs: i64,
    pub priority: i32,
    /// Stop after this many publications; `null` runs forever.
    #[serde(rename = "limit")]
    pub limit_count: Option<i64>,
    pub paused: bool,
    /// Extra data the station sends with every order (ADR-036) — object or null.
    pub extra_json: Option<Value>,
    /// Dictated step sequence (ADR-037); `[]` = 발행 모드 A.
    pub steps: Value,
    /// Display order **and** publication determinism (see module doc).
    pub position: i32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub version: i32,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertSimulationReservation {
    pub name: String,
    pub origin: String,
    pub destination: String,
    pub payload_type: String,
    pub period_secs: i64,
    #[serde(default)]
    pub jitter_secs: i64,
    #[serde(default)]
    pub priority: i32,
    #[serde(default, rename = "limit")]
    pub limit_count: Option<i64>,
    #[serde(default)]
    pub paused: bool,
    #[serde(default)]
    pub extra_json: Option<Value>,
    #[serde(default = "empty_array")]
    pub steps: Value,
    /// `null` = append on create, keep current on update.
    #[serde(default)]
    pub position: Option<i32>,
}

/// 실행 설정 검증 — order-sim 의 env 파서와 같은 규칙(양수 `rate` · 0..=1
/// `cancel_rate`)이 저장 시점에 걸린다. DB CHECK 는 최후의 벨트, 여기는 422 메시지.
fn validate_job(name: &str, rate: f64, seed: i64, cancel_rate: f64) -> ApiResult<()> {
    if name.trim().is_empty() {
        return Err(ApiError::Validation("name must not be empty".to_owned()));
    }
    if !(rate.is_finite() && rate > 0.0) {
        return Err(ApiError::Validation(
            "rate must be a positive number".to_owned(),
        ));
    }
    if seed < 0 {
        return Err(ApiError::Validation("seed must not be negative".to_owned()));
    }
    if !(cancel_rate.is_finite() && (0.0..=1.0).contains(&cancel_rate)) {
        return Err(ApiError::Validation(
            "cancel_rate must be between 0.0 and 1.0".to_owned(),
        ));
    }
    Ok(())
}

/// 예약 검증 — order-sim `ScheduleError` 의 사상(Incomplete·ZeroPeriod) + 스텝
/// kind 닫힌 어휘 + `extra_json` 은 객체(ADR-036: Fleet 이 비객체를 거부하는
/// 규칙의 편집 표면판).
fn validate_reservation(body: &UpsertSimulationReservation) -> ApiResult<()> {
    for (field, value) in [
        ("name", &body.name),
        ("origin", &body.origin),
        ("destination", &body.destination),
        ("payload_type", &body.payload_type),
    ] {
        if value.trim().is_empty() {
            return Err(ApiError::Validation(format!("{field} must not be empty")));
        }
    }
    if body.period_secs <= 0 {
        return Err(ApiError::Validation(
            "period_secs must be positive — a rule that never waits is a busy loop".to_owned(),
        ));
    }
    if body.jitter_secs < 0 {
        return Err(ApiError::Validation(
            "jitter_secs must not be negative".to_owned(),
        ));
    }
    if body.priority < 0 {
        return Err(ApiError::Validation(
            "priority must not be negative".to_owned(),
        ));
    }
    if body.limit_count.is_some_and(|n| n < 0) {
        return Err(ApiError::Validation(
            "limit must not be negative".to_owned(),
        ));
    }
    if body.extra_json.as_ref().is_some_and(|e| !e.is_object()) {
        return Err(ApiError::Validation(
            "extra_json must be a JSON object (ADR-036)".to_owned(),
        ));
    }
    let steps = body
        .steps
        .as_array()
        .ok_or_else(|| ApiError::Validation("steps must be an array".to_owned()))?;
    for (i, step) in steps.iter().enumerate() {
        let obj = step
            .as_object()
            .ok_or_else(|| ApiError::Validation(format!("steps[{i}] must be an object")))?;
        let kind = obj.get("kind").and_then(Value::as_str).unwrap_or("");
        if !STEP_KINDS.contains(&kind) {
            return Err(ApiError::Validation(format!(
                "steps[{i}].kind must be one of move | pick | drop | work_instruction"
            )));
        }
        let target = obj.get("target").and_then(Value::as_str).unwrap_or("");
        if target.trim().is_empty() {
            return Err(ApiError::Validation(format!(
                "steps[{i}].target must not be empty"
            )));
        }
    }
    Ok(())
}

/// `/simulation-jobs` + `/simulation-reservations` routes.
///
/// Mounted **outside** the `require_master_write` group: that middleware lets
/// GET through, and this domain gates reads too (IA-Q9 — module doc).
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/simulation-jobs", get(list).post(create))
        .route(
            "/simulation-jobs/{id}",
            get(get_one).put(update).delete(delete),
        )
        .route("/simulation-jobs/{id}/activate", post(activate))
        .route("/simulation-jobs/{id}/deactivate", post(deactivate))
        .route(
            "/simulation-jobs/{id}/reservations",
            get(list_reservations).post(create_reservation),
        )
        .route(
            "/simulation-reservations/{id}",
            axum::routing::put(update_reservation).delete(delete_reservation),
        )
}

async fn list(
    State(state): State<AppState>,
    Query(raw): Query<HashMap<String, String>>,
) -> ApiResult<Json<Paged<SimulationJob>>> {
    let params = PageParams::from_query(&raw)?;
    Ok(Json(fetch_page(&state.pool, &SPEC, &params, None).await?))
}

async fn get_one(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Response> {
    let row = fetch_job(&state, id).await?;
    Ok(json_with_version_etag(row.version, row))
}

async fn fetch_job(state: &AppState, id: Uuid) -> ApiResult<SimulationJob> {
    sqlx::query_as::<_, SimulationJob>("SELECT * FROM simulation_jobs WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or(ApiError::NotFound)
}

async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    ip: ClientIp,
    Json(body): Json<CreateSimulationJob>,
) -> ApiResult<(StatusCode, Json<SimulationJob>)> {
    validate_job(&body.name, body.rate, body.seed, body.cancel_rate)?;
    let mut tx = state.pool.begin().await?;
    let row = sqlx::query_as::<_, SimulationJob>(
        "INSERT INTO simulation_jobs (solution_id, name, rate, seed, cancel_rate)
         VALUES ($1, $2, $3, $4, $5)
         RETURNING *",
    )
    .bind(body.solution_id)
    .bind(&body.name)
    .bind(body.rate)
    .bind(body.seed)
    .bind(body.cancel_rate)
    .fetch_one(&mut *tx)
    .await?;
    audit::record(
        &mut *tx,
        user.user_id,
        "simulation_job.create",
        "simulation_job",
        row.id,
        serde_json::json!({ "solution_id": row.solution_id, "name": row.name }),
        ip.0.as_deref(),
    )
    .await?;
    tx.commit().await?;
    crate::ordersim_client::resync_simulation_solutions(&state.pool).await;
    Ok((StatusCode::CREATED, Json(row)))
}

async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    ip: ClientIp,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(body): Json<UpdateSimulationJob>,
) -> ApiResult<Response> {
    validate_job(&body.name, body.rate, body.seed, body.cancel_rate)?;
    let expected = expected_version(&headers)?;
    let mut tx = state.pool.begin().await?;
    let row = sqlx::query_as::<_, SimulationJob>(
        "UPDATE simulation_jobs SET
            name = $2, rate = $3, seed = $4, cancel_rate = $5,
            version = version + 1, updated_at = now()
         WHERE id = $1 AND ($6::integer IS NULL OR version = $6)
         RETURNING *",
    )
    .bind(id)
    .bind(&body.name)
    .bind(body.rate)
    .bind(body.seed)
    .bind(body.cancel_rate)
    .bind(expected)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else {
        tx.rollback().await?;
        return Err(stale_or_missing(&state.pool, SPEC.table, id).await);
    };
    audit::record(
        &mut *tx,
        user.user_id,
        "simulation_job.update",
        "simulation_job",
        id,
        serde_json::json!({ "name": row.name }),
        ip.0.as_deref(),
    )
    .await?;
    tx.commit().await?;
    crate::ordersim_client::resync_simulation_solutions(&state.pool).await;
    Ok(json_with_version_etag(row.version, row))
}

async fn delete(
    State(state): State<AppState>,
    user: AuthUser,
    ip: ClientIp,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> ApiResult<StatusCode> {
    let expected = expected_version(&headers)?;
    let mut tx = state.pool.begin().await?;
    let row = sqlx::query_as::<_, SimulationJob>(
        "DELETE FROM simulation_jobs
         WHERE id = $1 AND ($2::integer IS NULL OR version = $2)
         RETURNING *",
    )
    .bind(id)
    .bind(expected)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else {
        tx.rollback().await?;
        return Err(stale_or_missing(&state.pool, SPEC.table, id).await);
    };
    audit::record(
        &mut *tx,
        user.user_id,
        "simulation_job.delete",
        "simulation_job",
        id,
        serde_json::json!({ "solution_id": row.solution_id, "name": row.name }),
        ip.0.as_deref(),
    )
    .await?;
    tx.commit().await?;
    crate::ordersim_client::resync_simulation_solutions(&state.pool).await;
    Ok(StatusCode::NO_CONTENT)
}

/// Make this job the solution's active scenario, demoting any sibling in the
/// same transaction — the one-active invariant never has a two-writer window
/// (the partial unique index is the last line, and only a racer hits it).
///
/// Activating an already-active job is a no-op that returns the row unchanged.
async fn activate(
    State(state): State<AppState>,
    user: AuthUser,
    ip: ClientIp,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let expected = expected_version(&headers)?;
    let current = fetch_job(&state, id).await?;
    if current.active {
        return Ok(json_with_version_etag(current.version, current));
    }
    let mut tx = state.pool.begin().await?;
    let demoted: Vec<Uuid> = sqlx::query_scalar(
        "UPDATE simulation_jobs SET active = false, version = version + 1, updated_at = now()
         WHERE solution_id = $1 AND active
         RETURNING id",
    )
    .bind(current.solution_id)
    .fetch_all(&mut *tx)
    .await?;
    let row = sqlx::query_as::<_, SimulationJob>(
        "UPDATE simulation_jobs SET active = true, version = version + 1, updated_at = now()
         WHERE id = $1 AND ($2::integer IS NULL OR version = $2)
         RETURNING *",
    )
    .bind(id)
    .bind(expected)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else {
        tx.rollback().await?;
        return Err(stale_or_missing(&state.pool, SPEC.table, id).await);
    };
    audit::record(
        &mut *tx,
        user.user_id,
        "simulation_job.activate",
        "simulation_job",
        id,
        serde_json::json!({ "solution_id": row.solution_id, "demoted": demoted }),
        ip.0.as_deref(),
    )
    .await?;
    tx.commit().await?;
    crate::ordersim_client::resync_simulation_solutions(&state.pool).await;
    Ok(json_with_version_etag(row.version, row))
}

/// Leave the solution with no active scenario (no push target). Deactivating an
/// inactive job is a no-op.
async fn deactivate(
    State(state): State<AppState>,
    user: AuthUser,
    ip: ClientIp,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let expected = expected_version(&headers)?;
    let current = fetch_job(&state, id).await?;
    if !current.active {
        return Ok(json_with_version_etag(current.version, current));
    }
    let mut tx = state.pool.begin().await?;
    let row = sqlx::query_as::<_, SimulationJob>(
        "UPDATE simulation_jobs SET active = false, version = version + 1, updated_at = now()
         WHERE id = $1 AND ($2::integer IS NULL OR version = $2)
         RETURNING *",
    )
    .bind(id)
    .bind(expected)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else {
        tx.rollback().await?;
        return Err(stale_or_missing(&state.pool, SPEC.table, id).await);
    };
    audit::record(
        &mut *tx,
        user.user_id,
        "simulation_job.deactivate",
        "simulation_job",
        id,
        serde_json::json!({ "solution_id": row.solution_id }),
        ip.0.as_deref(),
    )
    .await?;
    tx.commit().await?;
    crate::ordersim_client::resync_simulation_solutions(&state.pool).await;
    Ok(json_with_version_etag(row.version, row))
}

/// The whole ordered set, not a page — the edit surface reads and the snapshot
/// push (TASK-158 ②) sends a job's reservations as one unit, and the set is
/// bounded by site size (발행 스테이션 수), not robot count.
async fn list_reservations(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<SimulationReservation>>> {
    fetch_job(&state, id).await?;
    let rows = sqlx::query_as::<_, SimulationReservation>(
        "SELECT * FROM simulation_reservations WHERE job_id = $1
         ORDER BY position, created_at, id",
    )
    .bind(id)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

async fn create_reservation(
    State(state): State<AppState>,
    user: AuthUser,
    ip: ClientIp,
    Path(job_id): Path<Uuid>,
    Json(body): Json<UpsertSimulationReservation>,
) -> ApiResult<(StatusCode, Json<SimulationReservation>)> {
    validate_reservation(&body)?;
    fetch_job(&state, job_id).await?;
    let mut tx = state.pool.begin().await?;
    let row = sqlx::query_as::<_, SimulationReservation>(
        "INSERT INTO simulation_reservations
            (job_id, name, origin, destination, payload_type, period_secs, jitter_secs,
             priority, limit_count, paused, extra_json, steps, position)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12,
            COALESCE($13, (SELECT COALESCE(MAX(position) + 1, 0)
                           FROM simulation_reservations WHERE job_id = $1)))
         RETURNING *",
    )
    .bind(job_id)
    .bind(&body.name)
    .bind(&body.origin)
    .bind(&body.destination)
    .bind(&body.payload_type)
    .bind(body.period_secs)
    .bind(body.jitter_secs)
    .bind(body.priority)
    .bind(body.limit_count)
    .bind(body.paused)
    .bind(&body.extra_json)
    .bind(&body.steps)
    .bind(body.position)
    .fetch_one(&mut *tx)
    .await?;
    audit::record(
        &mut *tx,
        user.user_id,
        "simulation_reservation.create",
        "simulation_reservation",
        row.id,
        serde_json::json!({ "job_id": job_id, "name": row.name }),
        ip.0.as_deref(),
    )
    .await?;
    tx.commit().await?;
    crate::ordersim_client::resync_simulation_solutions(&state.pool).await;
    Ok((StatusCode::CREATED, Json(row)))
}

async fn update_reservation(
    State(state): State<AppState>,
    user: AuthUser,
    ip: ClientIp,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(body): Json<UpsertSimulationReservation>,
) -> ApiResult<Response> {
    validate_reservation(&body)?;
    let expected = expected_version(&headers)?;
    let mut tx = state.pool.begin().await?;
    let row = sqlx::query_as::<_, SimulationReservation>(
        "UPDATE simulation_reservations SET
            name = $2, origin = $3, destination = $4, payload_type = $5,
            period_secs = $6, jitter_secs = $7, priority = $8, limit_count = $9,
            paused = $10, extra_json = $11, steps = $12,
            position = COALESCE($13, position),
            version = version + 1, updated_at = now()
         WHERE id = $1 AND ($14::integer IS NULL OR version = $14)
         RETURNING *",
    )
    .bind(id)
    .bind(&body.name)
    .bind(&body.origin)
    .bind(&body.destination)
    .bind(&body.payload_type)
    .bind(body.period_secs)
    .bind(body.jitter_secs)
    .bind(body.priority)
    .bind(body.limit_count)
    .bind(body.paused)
    .bind(&body.extra_json)
    .bind(&body.steps)
    .bind(body.position)
    .bind(expected)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else {
        tx.rollback().await?;
        return Err(stale_or_missing(&state.pool, "simulation_reservations", id).await);
    };
    audit::record(
        &mut *tx,
        user.user_id,
        "simulation_reservation.update",
        "simulation_reservation",
        id,
        serde_json::json!({ "job_id": row.job_id, "name": row.name }),
        ip.0.as_deref(),
    )
    .await?;
    tx.commit().await?;
    crate::ordersim_client::resync_simulation_solutions(&state.pool).await;
    Ok(json_with_version_etag(row.version, row))
}

async fn delete_reservation(
    State(state): State<AppState>,
    user: AuthUser,
    ip: ClientIp,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> ApiResult<StatusCode> {
    let expected = expected_version(&headers)?;
    let mut tx = state.pool.begin().await?;
    let row = sqlx::query_as::<_, SimulationReservation>(
        "DELETE FROM simulation_reservations
         WHERE id = $1 AND ($2::integer IS NULL OR version = $2)
         RETURNING *",
    )
    .bind(id)
    .bind(expected)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else {
        tx.rollback().await?;
        return Err(stale_or_missing(&state.pool, "simulation_reservations", id).await);
    };
    audit::record(
        &mut *tx,
        user.user_id,
        "simulation_reservation.delete",
        "simulation_reservation",
        id,
        serde_json::json!({ "job_id": row.job_id, "name": row.name }),
        ip.0.as_deref(),
    )
    .await?;
    tx.commit().await?;
    crate::ordersim_client::resync_simulation_solutions(&state.pool).await;
    Ok(StatusCode::NO_CONTENT)
}
