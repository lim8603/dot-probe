//! `organizations` — organization master data (`domain_model.md` §Organization).
//!
//! 용도 중립 그룹/식별 라벨. 격리·권한·과금 경계가 아니라 순수 CRUD 라벨이다
//! (TASK-155): 다른 엔티티의 org 참조 스레딩은 도입하지 않는다.

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::prelude::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::app::AppState;
use crate::error::{ApiError, ApiResult};
use crate::page::{
    ListSpec, PageParams, Paged, expected_updated_at, fetch_page, json_with_etag, stale_or_missing,
};

const SPEC: ListSpec = ListSpec {
    table: "organizations",
    sortable: &["name", "code", "created_at", "updated_at"],
    filter_exact: &[],
    filter_like: &["name", "code"],
};

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct Organization {
    pub id: Uuid,
    pub name: String,
    pub code: Option<String>,
    pub contact: Option<String>,
    pub notes: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertOrganization {
    pub name: String,
    pub code: Option<String>,
    pub contact: Option<String>,
    pub notes: Option<String>,
}

/// `/organizations` CRUD routes.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/organizations", get(list).post(create))
        .route(
            "/organizations/{id}",
            get(get_one).put(update).delete(delete),
        )
}

async fn list(
    State(state): State<AppState>,
    Query(raw): Query<HashMap<String, String>>,
) -> ApiResult<Json<Paged<Organization>>> {
    let params = PageParams::from_query(&raw)?;
    Ok(Json(fetch_page(&state.pool, &SPEC, &params, None).await?))
}

async fn get_one(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Response> {
    let row = sqlx::query_as::<_, Organization>("SELECT * FROM organizations WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok(json_with_etag(row.updated_at, row))
}

async fn create(
    State(state): State<AppState>,
    Json(body): Json<UpsertOrganization>,
) -> ApiResult<(StatusCode, Json<Organization>)> {
    let row = sqlx::query_as::<_, Organization>(
        "INSERT INTO organizations (name, code, contact, notes)
         VALUES ($1, $2, $3, $4)
         RETURNING *",
    )
    .bind(&body.name)
    .bind(&body.code)
    .bind(&body.contact)
    .bind(&body.notes)
    .fetch_one(&state.pool)
    .await?;
    Ok((StatusCode::CREATED, Json(row)))
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(body): Json<UpsertOrganization>,
) -> ApiResult<Response> {
    let expected = expected_updated_at(&headers)?;
    let row = sqlx::query_as::<_, Organization>(
        "UPDATE organizations SET
            name = $2, code = $3, contact = $4, notes = $5, updated_at = now()
         WHERE id = $1 AND ($6::timestamptz IS NULL OR updated_at = $6)
         RETURNING *",
    )
    .bind(id)
    .bind(&body.name)
    .bind(&body.code)
    .bind(&body.contact)
    .bind(&body.notes)
    .bind(expected)
    .fetch_optional(&state.pool)
    .await?;
    match row {
        Some(row) => Ok(json_with_etag(row.updated_at, row)),
        None => Err(stale_or_missing(&state.pool, SPEC.table, id).await),
    }
}

async fn delete(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> ApiResult<StatusCode> {
    let expected = expected_updated_at(&headers)?;
    let result = sqlx::query(
        "DELETE FROM organizations
         WHERE id = $1 AND ($2::timestamptz IS NULL OR updated_at = $2)",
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
