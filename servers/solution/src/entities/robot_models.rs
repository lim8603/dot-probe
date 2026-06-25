//! `robot_models` — robot model master data (`data_model.md` §2.4).

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::prelude::FromRow;
use uuid::Uuid;

use super::{empty_array, empty_object};
use crate::app::AppState;
use crate::error::{ApiError, ApiResult};

#[derive(Debug, Serialize, FromRow)]
pub struct RobotModel {
    pub id: Uuid,
    pub name: String,
    pub manufacturer: String,
    pub robot_type: String,
    pub capabilities: Value,
    pub capability_params: Value,
    pub kinematics_model: Option<String>,
    pub localization_strategy: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct UpsertRobotModel {
    pub name: String,
    pub manufacturer: String,
    pub robot_type: String,
    #[serde(default = "empty_array")]
    pub capabilities: Value,
    #[serde(default = "empty_object")]
    pub capability_params: Value,
    pub kinematics_model: Option<String>,
    pub localization_strategy: Option<String>,
}

/// `/robot-models` CRUD routes.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/robot-models", get(list).post(create))
        .route(
            "/robot-models/{id}",
            get(get_one).put(update).delete(delete),
        )
}

async fn list(State(state): State<AppState>) -> ApiResult<Json<Vec<RobotModel>>> {
    let rows = sqlx::query_as::<_, RobotModel>("SELECT * FROM robot_models ORDER BY created_at")
        .fetch_all(&state.pool)
        .await?;
    Ok(Json(rows))
}

async fn get_one(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<RobotModel>> {
    let row = sqlx::query_as::<_, RobotModel>("SELECT * FROM robot_models WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok(Json(row))
}

async fn create(
    State(state): State<AppState>,
    Json(body): Json<UpsertRobotModel>,
) -> ApiResult<(StatusCode, Json<RobotModel>)> {
    let row = sqlx::query_as::<_, RobotModel>(
        "INSERT INTO robot_models
            (name, manufacturer, robot_type, capabilities, capability_params,
             kinematics_model, localization_strategy)
         VALUES ($1, $2, $3, $4, $5, $6, $7)
         RETURNING *",
    )
    .bind(&body.name)
    .bind(&body.manufacturer)
    .bind(&body.robot_type)
    .bind(&body.capabilities)
    .bind(&body.capability_params)
    .bind(&body.kinematics_model)
    .bind(&body.localization_strategy)
    .fetch_one(&state.pool)
    .await?;
    Ok((StatusCode::CREATED, Json(row)))
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<UpsertRobotModel>,
) -> ApiResult<Json<RobotModel>> {
    let row = sqlx::query_as::<_, RobotModel>(
        "UPDATE robot_models SET
            name = $2, manufacturer = $3, robot_type = $4, capabilities = $5,
            capability_params = $6, kinematics_model = $7, localization_strategy = $8,
            updated_at = now()
         WHERE id = $1
         RETURNING *",
    )
    .bind(id)
    .bind(&body.name)
    .bind(&body.manufacturer)
    .bind(&body.robot_type)
    .bind(&body.capabilities)
    .bind(&body.capability_params)
    .bind(&body.kinematics_model)
    .bind(&body.localization_strategy)
    .fetch_optional(&state.pool)
    .await?
    .ok_or(ApiError::NotFound)?;
    Ok(Json(row))
}

async fn delete(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<StatusCode> {
    let result = sqlx::query("DELETE FROM robot_models WHERE id = $1")
        .bind(id)
        .execute(&state.pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(ApiError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}
