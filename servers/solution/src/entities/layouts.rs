//! `layouts` — site layout / CAD source master data (`data_model.md` §2.2).
//!
//! `version` is an optimistic-lock counter managed server-side: it starts at 1
//! and is incremented on each update. World Pack generation (TASK-018) consumes
//! layouts but is out of scope here.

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

#[derive(Debug, Deserialize)]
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

async fn list(State(state): State<AppState>) -> ApiResult<Json<Vec<Layout>>> {
    let rows = sqlx::query_as::<_, Layout>("SELECT * FROM layouts ORDER BY created_at")
        .fetch_all(&state.pool)
        .await?;
    Ok(Json(rows))
}

async fn get_one(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Json<Layout>> {
    let row = sqlx::query_as::<_, Layout>("SELECT * FROM layouts WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok(Json(row))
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
    Json(body): Json<UpsertLayout>,
) -> ApiResult<Json<Layout>> {
    let row = sqlx::query_as::<_, Layout>(
        "UPDATE layouts SET
            name = $2, description = $3, cad_source_type = $4,
            cad_source_filename = $5, created_by = $6,
            version = version + 1, updated_at = now()
         WHERE id = $1
         RETURNING *",
    )
    .bind(id)
    .bind(&body.name)
    .bind(&body.description)
    .bind(&body.cad_source_type)
    .bind(&body.cad_source_filename)
    .bind(body.created_by)
    .fetch_optional(&state.pool)
    .await?
    .ok_or(ApiError::NotFound)?;
    Ok(Json(row))
}

async fn delete(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<StatusCode> {
    let result = sqlx::query("DELETE FROM layouts WHERE id = $1")
        .bind(id)
        .execute(&state.pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(ApiError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}
