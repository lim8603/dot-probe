//! `equipments` — field equipment master data (`data_model.md` §2.6).

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::prelude::FromRow;
use uuid::Uuid;

use super::empty_object;
use crate::app::AppState;
use crate::error::{ApiError, ApiResult};

#[derive(Debug, Serialize, FromRow)]
pub struct Equipment {
    pub id: Uuid,
    pub name: String,
    pub equipment_type: String,
    pub properties: Value,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct UpsertEquipment {
    pub name: String,
    pub equipment_type: String,
    #[serde(default = "empty_object")]
    pub properties: Value,
}

/// `/equipments` CRUD routes.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/equipments", get(list).post(create))
        .route("/equipments/{id}", get(get_one).put(update).delete(delete))
}

async fn list(State(state): State<AppState>) -> ApiResult<Json<Vec<Equipment>>> {
    let rows = sqlx::query_as::<_, Equipment>("SELECT * FROM equipments ORDER BY created_at")
        .fetch_all(&state.pool)
        .await?;
    Ok(Json(rows))
}

async fn get_one(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Equipment>> {
    let row = sqlx::query_as::<_, Equipment>("SELECT * FROM equipments WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok(Json(row))
}

async fn create(
    State(state): State<AppState>,
    Json(body): Json<UpsertEquipment>,
) -> ApiResult<(StatusCode, Json<Equipment>)> {
    let row = sqlx::query_as::<_, Equipment>(
        "INSERT INTO equipments (name, equipment_type, properties)
         VALUES ($1, $2, $3)
         RETURNING *",
    )
    .bind(&body.name)
    .bind(&body.equipment_type)
    .bind(&body.properties)
    .fetch_one(&state.pool)
    .await?;
    Ok((StatusCode::CREATED, Json(row)))
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<UpsertEquipment>,
) -> ApiResult<Json<Equipment>> {
    let row = sqlx::query_as::<_, Equipment>(
        "UPDATE equipments SET
            name = $2, equipment_type = $3, properties = $4, updated_at = now()
         WHERE id = $1
         RETURNING *",
    )
    .bind(id)
    .bind(&body.name)
    .bind(&body.equipment_type)
    .bind(&body.properties)
    .fetch_optional(&state.pool)
    .await?
    .ok_or(ApiError::NotFound)?;
    Ok(Json(row))
}

async fn delete(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<StatusCode> {
    let result = sqlx::query("DELETE FROM equipments WHERE id = $1")
        .bind(id)
        .execute(&state.pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(ApiError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}
