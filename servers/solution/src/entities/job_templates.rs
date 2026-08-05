//! `job_templates` — job template (mission skeleton) master data
//! (`domain_model.md` §`JobTemplate`, ADR-021).
//!
//! 저장된 재사용 임무 골격(L3, 기준정보). 인스턴스 tier 가 없다 — 관제에서
//! 파라미터를 채워 임무를 생성하는 핸드오프 개념(인스턴스화 없음). `version` 은
//! maps 와 동일한 서버 관리 낙관적 잠금 카운터다.
//!
//! `mission_skeleton` = 순차 스텝(JSONB 배열). 각 스텝의 `kind` 는
//! `Primitive`(VDA5050 표준 action) 또는 `PackRef`(작업지시서 참조)다. 여기서는
//! 구조(배열 + 유효한 kind)만 검증한다 — `PackRef` 가 Approved Pack 을 가리키는지의
//! 교차 검증과 시각적 DAG(분기·동기·보상)는 TASK-146 이월(tracer 스코프).

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::prelude::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use super::empty_array;
use crate::app::AppState;
use crate::error::{ApiError, ApiResult};
use crate::page::{
    ExactKind, ListSpec, PageParams, Paged, expected_version, fetch_page, json_with_version_etag,
    stale_or_missing,
};

const SPEC: ListSpec = ListSpec {
    table: "job_templates",
    sortable: &["name", "version", "created_at", "updated_at"],
    filter_exact: &[("organization_id", ExactKind::Uuid)],
    filter_like: &["name"],
};

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct JobTemplate {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    /// 순차 스텝 골격 (JSONB 배열) — 각 원소는 `{ kind, ... }`.
    pub mission_skeleton: Value,
    /// Organization label (ADR-030) — a filter aid, not an access boundary.
    pub organization_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub version: i32,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertJobTemplate {
    pub name: String,
    pub description: Option<String>,
    #[serde(default = "empty_array")]
    pub mission_skeleton: Value,
    /// Organization label; `null` clears it.
    pub organization_id: Option<Uuid>,
}

/// `mission_skeleton` 구조 검증 — JSONB 배열이며 각 스텝이 유효한 `kind` 를
/// 갖는지만 본다(tracer). `Primitive` 는 비어 있지 않은 `action`, `PackRef` 는
/// `pack_id`(UUID) 를 요구한다. 위반 시 422.
fn validate_skeleton(skeleton: &Value) -> ApiResult<()> {
    let steps = skeleton
        .as_array()
        .ok_or_else(|| ApiError::Validation("mission_skeleton must be an array".to_owned()))?;
    for (i, step) in steps.iter().enumerate() {
        let obj = step
            .as_object()
            .ok_or_else(|| ApiError::Validation(format!("step {i} must be an object")))?;
        match obj.get("kind").and_then(Value::as_str) {
            Some("Primitive") => {
                let action = obj.get("action").and_then(Value::as_str).unwrap_or("");
                if action.trim().is_empty() {
                    return Err(ApiError::Validation(format!(
                        "step {i} (Primitive) requires a non-empty action"
                    )));
                }
            }
            Some("PackRef") => {
                let pack_id = obj.get("pack_id").and_then(Value::as_str).unwrap_or("");
                if Uuid::parse_str(pack_id).is_err() {
                    return Err(ApiError::Validation(format!(
                        "step {i} (PackRef) requires a valid pack_id"
                    )));
                }
            }
            _ => {
                return Err(ApiError::Validation(format!(
                    "step {i} has an unknown kind (expected Primitive | PackRef)"
                )));
            }
        }
    }
    Ok(())
}

/// `/job-templates` CRUD routes.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/job-templates", get(list).post(create))
        .route(
            "/job-templates/{id}",
            get(get_one).put(update).delete(delete),
        )
}

async fn list(
    State(state): State<AppState>,
    Query(raw): Query<HashMap<String, String>>,
) -> ApiResult<Json<Paged<JobTemplate>>> {
    let params = PageParams::from_query(&raw)?;
    Ok(Json(fetch_page(&state.pool, &SPEC, &params, None).await?))
}

async fn get_one(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Response> {
    let row = sqlx::query_as::<_, JobTemplate>("SELECT * FROM job_templates WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok(json_with_version_etag(row.version, row))
}

async fn create(
    State(state): State<AppState>,
    Json(body): Json<UpsertJobTemplate>,
) -> ApiResult<(StatusCode, Json<JobTemplate>)> {
    validate_skeleton(&body.mission_skeleton)?;
    let row = sqlx::query_as::<_, JobTemplate>(
        "INSERT INTO job_templates (name, description, mission_skeleton, organization_id)
         VALUES ($1, $2, $3, $4)
         RETURNING *",
    )
    .bind(&body.name)
    .bind(&body.description)
    .bind(&body.mission_skeleton)
    .bind(body.organization_id)
    .fetch_one(&state.pool)
    .await?;
    Ok((StatusCode::CREATED, Json(row)))
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(body): Json<UpsertJobTemplate>,
) -> ApiResult<Response> {
    validate_skeleton(&body.mission_skeleton)?;
    let expected = expected_version(&headers)?;
    let row = sqlx::query_as::<_, JobTemplate>(
        "UPDATE job_templates SET
            name = $2, description = $3, mission_skeleton = $4,
            organization_id = $6,
            version = version + 1, updated_at = now()
         WHERE id = $1 AND ($5::integer IS NULL OR version = $5)
         RETURNING *",
    )
    .bind(id)
    .bind(&body.name)
    .bind(&body.description)
    .bind(&body.mission_skeleton)
    .bind(expected)
    .bind(body.organization_id)
    .fetch_optional(&state.pool)
    .await?;
    match row {
        Some(row) => Ok(json_with_version_etag(row.version, row)),
        None => Err(stale_or_missing(&state.pool, SPEC.table, id).await),
    }
}

async fn delete(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> ApiResult<StatusCode> {
    let expected = expected_version(&headers)?;
    let result = sqlx::query(
        "DELETE FROM job_templates
         WHERE id = $1 AND ($2::integer IS NULL OR version = $2)",
    )
    .bind(id)
    .bind(expected)
    .execute(&state.pool)
    .await?;
    if result.rows_affected() == 0 {
        return Err(stale_or_missing(&state.pool, SPEC.table, id).await);
    }
    Ok(StatusCode::NO_CONTENT)
}
