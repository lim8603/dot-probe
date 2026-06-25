//! `payloads` — payload type master data (`data_model.md` §2.7).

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
pub struct Payload {
    pub id: Uuid,
    pub name: String,
    pub weight_kg: Option<f64>,
    pub volume_m3: Option<f64>,
    pub material: Option<String>,
    pub handling_notes: Option<String>,
    pub instance_tracking: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct UpsertPayload {
    pub name: String,
    pub weight_kg: Option<f64>,
    pub volume_m3: Option<f64>,
    pub material: Option<String>,
    pub handling_notes: Option<String>,
    #[serde(default)]
    pub instance_tracking: bool,
}

/// `/payloads` CRUD routes.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/payloads", get(list).post(create))
        .route("/payloads/{id}", get(get_one).put(update).delete(delete))
}

async fn list(State(state): State<AppState>) -> ApiResult<Json<Vec<Payload>>> {
    let rows = sqlx::query_as::<_, Payload>("SELECT * FROM payloads ORDER BY created_at")
        .fetch_all(&state.pool)
        .await?;
    Ok(Json(rows))
}

async fn get_one(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Json<Payload>> {
    let row = sqlx::query_as::<_, Payload>("SELECT * FROM payloads WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok(Json(row))
}

async fn create(
    State(state): State<AppState>,
    Json(body): Json<UpsertPayload>,
) -> ApiResult<(StatusCode, Json<Payload>)> {
    let row = sqlx::query_as::<_, Payload>(
        "INSERT INTO payloads
            (name, weight_kg, volume_m3, material, handling_notes, instance_tracking)
         VALUES ($1, $2, $3, $4, $5, $6)
         RETURNING *",
    )
    .bind(&body.name)
    .bind(body.weight_kg)
    .bind(body.volume_m3)
    .bind(&body.material)
    .bind(&body.handling_notes)
    .bind(body.instance_tracking)
    .fetch_one(&state.pool)
    .await?;
    Ok((StatusCode::CREATED, Json(row)))
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<UpsertPayload>,
) -> ApiResult<Json<Payload>> {
    let row = sqlx::query_as::<_, Payload>(
        "UPDATE payloads SET
            name = $2, weight_kg = $3, volume_m3 = $4, material = $5,
            handling_notes = $6, instance_tracking = $7, updated_at = now()
         WHERE id = $1
         RETURNING *",
    )
    .bind(id)
    .bind(&body.name)
    .bind(body.weight_kg)
    .bind(body.volume_m3)
    .bind(&body.material)
    .bind(&body.handling_notes)
    .bind(body.instance_tracking)
    .fetch_optional(&state.pool)
    .await?
    .ok_or(ApiError::NotFound)?;
    Ok(Json(row))
}

async fn delete(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<StatusCode> {
    let result = sqlx::query("DELETE FROM payloads WHERE id = $1")
        .bind(id)
        .execute(&state.pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(ApiError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}
