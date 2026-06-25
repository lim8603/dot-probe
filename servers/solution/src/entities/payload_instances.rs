//! `payload_instances` — tracked payload units (`data_model.md` §2.8).
//!
//! Instances are meaningful only for payload types with `instance_tracking = true`;
//! the `usage_count` / `last_*` fields are normally advanced by task-completion
//! events, but are settable here for administrative correction.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::prelude::FromRow;
use uuid::Uuid;

use crate::app::AppState;
use crate::error::{ApiError, ApiResult};

#[derive(Debug, Serialize, FromRow)]
pub struct PayloadInstance {
    pub id: Uuid,
    pub payload_id: Uuid,
    pub serial_number: String,
    pub state: String,
    pub usage_count: i32,
    pub max_usage: Option<i32>,
    pub last_known_zone_id: Option<String>,
    pub last_robot_id: Option<Uuid>,
    pub last_tracked_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct UpsertPayloadInstance {
    pub payload_id: Uuid,
    pub serial_number: String,
    #[serde(default = "default_active")]
    pub state: String,
    #[serde(default)]
    pub usage_count: i32,
    pub max_usage: Option<i32>,
    pub last_known_zone_id: Option<String>,
    pub last_robot_id: Option<Uuid>,
    pub last_tracked_at: Option<DateTime<Utc>>,
}

fn default_active() -> String {
    "Active".to_owned()
}

/// `/payload-instances` CRUD routes.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/payload-instances", get(list).post(create))
        .route(
            "/payload-instances/{id}",
            get(get_one).put(update).delete(delete),
        )
}

async fn list(State(state): State<AppState>) -> ApiResult<Json<Vec<PayloadInstance>>> {
    let rows =
        sqlx::query_as::<_, PayloadInstance>("SELECT * FROM payload_instances ORDER BY created_at")
            .fetch_all(&state.pool)
            .await?;
    Ok(Json(rows))
}

async fn get_one(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<PayloadInstance>> {
    let row = sqlx::query_as::<_, PayloadInstance>("SELECT * FROM payload_instances WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok(Json(row))
}

async fn create(
    State(state): State<AppState>,
    Json(body): Json<UpsertPayloadInstance>,
) -> ApiResult<(StatusCode, Json<PayloadInstance>)> {
    let row = sqlx::query_as::<_, PayloadInstance>(
        "INSERT INTO payload_instances
            (payload_id, serial_number, state, usage_count, max_usage,
             last_known_zone_id, last_robot_id, last_tracked_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
         RETURNING *",
    )
    .bind(body.payload_id)
    .bind(&body.serial_number)
    .bind(&body.state)
    .bind(body.usage_count)
    .bind(body.max_usage)
    .bind(&body.last_known_zone_id)
    .bind(body.last_robot_id)
    .bind(body.last_tracked_at)
    .fetch_one(&state.pool)
    .await?;
    Ok((StatusCode::CREATED, Json(row)))
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<UpsertPayloadInstance>,
) -> ApiResult<Json<PayloadInstance>> {
    let row = sqlx::query_as::<_, PayloadInstance>(
        "UPDATE payload_instances SET
            payload_id = $2, serial_number = $3, state = $4, usage_count = $5,
            max_usage = $6, last_known_zone_id = $7, last_robot_id = $8,
            last_tracked_at = $9, updated_at = now()
         WHERE id = $1
         RETURNING *",
    )
    .bind(id)
    .bind(body.payload_id)
    .bind(&body.serial_number)
    .bind(&body.state)
    .bind(body.usage_count)
    .bind(body.max_usage)
    .bind(&body.last_known_zone_id)
    .bind(body.last_robot_id)
    .bind(body.last_tracked_at)
    .fetch_optional(&state.pool)
    .await?
    .ok_or(ApiError::NotFound)?;
    Ok(Json(row))
}

async fn delete(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<StatusCode> {
    let result = sqlx::query("DELETE FROM payload_instances WHERE id = $1")
        .bind(id)
        .execute(&state.pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(ApiError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}
