//! `robot_instances` — per-unit robot instances (`data_model.md` §2.5).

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

use crate::app::AppState;
use crate::error::{ApiError, ApiResult};
use crate::page::{
    ExactKind, ListSpec, PageParams, Paged, expected_updated_at, fetch_page, json_with_etag,
    stale_or_missing,
};

const SPEC: ListSpec = ListSpec {
    table: "robot_instances",
    sortable: &["serial_number", "created_at", "updated_at"],
    filter_exact: &[("model_id", ExactKind::Uuid)],
    filter_like: &["serial_number"],
};

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct RobotInstance {
    pub id: Uuid,
    pub model_id: Uuid,
    pub serial_number: String,
    pub capabilities_override: Option<Value>,
    pub capability_params_override: Option<Value>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertRobotInstance {
    pub model_id: Uuid,
    pub serial_number: String,
    pub capabilities_override: Option<Value>,
    pub capability_params_override: Option<Value>,
}

/// `/robot-instances` CRUD routes.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/robot-instances", get(list).post(create))
        .route(
            "/robot-instances/{id}",
            get(get_one).put(update).delete(delete),
        )
}

async fn list(
    State(state): State<AppState>,
    Query(raw): Query<HashMap<String, String>>,
) -> ApiResult<Json<Paged<RobotInstance>>> {
    let params = PageParams::from_query(&raw)?;
    Ok(Json(fetch_page(&state.pool, &SPEC, &params, None).await?))
}

async fn get_one(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Response> {
    let row = sqlx::query_as::<_, RobotInstance>("SELECT * FROM robot_instances WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok(json_with_etag(row.updated_at, row))
}

async fn create(
    State(state): State<AppState>,
    Json(body): Json<UpsertRobotInstance>,
) -> ApiResult<(StatusCode, Json<RobotInstance>)> {
    let row = sqlx::query_as::<_, RobotInstance>(
        "INSERT INTO robot_instances
            (model_id, serial_number, capabilities_override, capability_params_override)
         VALUES ($1, $2, $3, $4)
         RETURNING *",
    )
    .bind(body.model_id)
    .bind(&body.serial_number)
    .bind(&body.capabilities_override)
    .bind(&body.capability_params_override)
    .fetch_one(&state.pool)
    .await?;
    Ok((StatusCode::CREATED, Json(row)))
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(body): Json<UpsertRobotInstance>,
) -> ApiResult<Response> {
    let expected = expected_updated_at(&headers)?;
    let row = sqlx::query_as::<_, RobotInstance>(
        "UPDATE robot_instances SET
            model_id = $2, serial_number = $3, capabilities_override = $4,
            capability_params_override = $5, updated_at = now()
         WHERE id = $1 AND ($6::timestamptz IS NULL OR updated_at = $6)
         RETURNING *",
    )
    .bind(id)
    .bind(body.model_id)
    .bind(&body.serial_number)
    .bind(&body.capabilities_override)
    .bind(&body.capability_params_override)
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
        "DELETE FROM robot_instances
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
