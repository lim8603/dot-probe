//! `layouts` — site layout / CAD source master data (`data_model.md` §2.2).
//!
//! `version` is an optimistic-lock counter managed server-side: it starts at 1
//! and is incremented on each update. World Pack generation (TASK-018) consumes
//! layouts but is out of scope here.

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
    ExactKind, ListSpec, PageParams, Paged, expected_version, fetch_page, json_with_version_etag,
    stale_or_missing,
};

const SPEC: ListSpec = ListSpec {
    table: "layouts",
    sortable: &["name", "version", "created_at", "updated_at"],
    filter_exact: &[("cad_source_type", ExactKind::Text)],
    filter_like: &["name"],
};

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct Layout {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub cad_source_type: Option<String>,
    pub cad_source_filename: Option<String>,
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub version: i32,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertLayout {
    pub name: String,
    pub description: Option<String>,
    pub cad_source_type: Option<String>,
    pub cad_source_filename: Option<String>,
    pub created_by: Option<Uuid>,
}

/// `/layouts` CRUD routes.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/layouts", get(list).post(create))
        .route("/layouts/{id}", get(get_one).put(update).delete(delete))
}

async fn list(
    State(state): State<AppState>,
    Query(raw): Query<HashMap<String, String>>,
) -> ApiResult<Json<Paged<Layout>>> {
    let params = PageParams::from_query(&raw)?;
    Ok(Json(fetch_page(&state.pool, &SPEC, &params, None).await?))
}

async fn get_one(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Response> {
    let row = sqlx::query_as::<_, Layout>("SELECT * FROM layouts WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or(ApiError::NotFound)?;
    // Layouts carry a `version` optimistic-lock counter — derive the ETag from
    // it (exact, monotonic) instead of the updated_at timestamp.
    Ok(json_with_version_etag(row.version, row))
}

async fn create(
    State(state): State<AppState>,
    Json(body): Json<UpsertLayout>,
) -> ApiResult<(StatusCode, Json<Layout>)> {
    let row = sqlx::query_as::<_, Layout>(
        "INSERT INTO layouts
            (name, description, cad_source_type, cad_source_filename, created_by)
         VALUES ($1, $2, $3, $4, $5)
         RETURNING *",
    )
    .bind(&body.name)
    .bind(&body.description)
    .bind(&body.cad_source_type)
    .bind(&body.cad_source_filename)
    .bind(body.created_by)
    .fetch_one(&state.pool)
    .await?;
    Ok((StatusCode::CREATED, Json(row)))
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(body): Json<UpsertLayout>,
) -> ApiResult<Response> {
    let expected = expected_version(&headers)?;
    let row = sqlx::query_as::<_, Layout>(
        "UPDATE layouts SET
            name = $2, description = $3, cad_source_type = $4,
            cad_source_filename = $5, created_by = $6,
            version = version + 1, updated_at = now()
         WHERE id = $1 AND ($7::integer IS NULL OR version = $7)
         RETURNING *",
    )
    .bind(id)
    .bind(&body.name)
    .bind(&body.description)
    .bind(&body.cad_source_type)
    .bind(&body.cad_source_filename)
    .bind(body.created_by)
    .bind(expected)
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
        "DELETE FROM layouts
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
