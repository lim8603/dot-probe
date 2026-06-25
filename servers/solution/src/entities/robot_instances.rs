//! `robot_instances` — per-unit robot instances (`data_model.md` §2.5).

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::prelude::FromRow;
use uuid::Uuid;

use crate::app::AppState;
use crate::error::{ApiError, ApiResult};

#[derive(Debug, Serialize, FromRow)]
pub struct RobotInstance {
    pub id: Uuid,
    pub model_id: Uuid,
    pub serial_number: String,
    pub capabilities_override: Option<Value>,
    pub capability_params_override: Option<Value>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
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

async fn list(State(state): State<AppState>) -> ApiResult<Json<Vec<RobotInstance>>> {
    let rows =
        sqlx::query_as::<_, RobotInstance>("SELECT * FROM robot_instances ORDER BY created_at")
            .fetch_all(&state.pool)
            .await?;
    Ok(Json(rows))
}

async fn get_one(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<RobotInstance>> {
    let row = sqlx::query_as::<_, RobotInstance>("SELECT * FROM robot_instances WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok(Json(row))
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
    Json(body): Json<UpsertRobotInstance>,
) -> ApiResult<Json<RobotInstance>> {
    let row = sqlx::query_as::<_, RobotInstance>(
        "UPDATE robot_instances SET
            model_id = $2, serial_number = $3, capabilities_override = $4,
            capability_params_override = $5, updated_at = now()
         WHERE id = $1
         RETURNING *",
    )
    .bind(id)
    .bind(body.model_id)
    .bind(&body.serial_number)
    .bind(&body.capabilities_override)
    .bind(&body.capability_params_override)
    .fetch_optional(&state.pool)
    .await?
    .ok_or(ApiError::NotFound)?;
    Ok(Json(row))
}

async fn delete(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<StatusCode> {
    let result = sqlx::query("DELETE FROM robot_instances WHERE id = $1")
        .bind(id)
        .execute(&state.pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(ApiError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}
