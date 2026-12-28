//! Drive limits in the master data (ADR-099): the checks every stored limit
//! passes, and the (robot model × payload) overrides.
//!
//! Limits are stored as JSON in the motion kernel's own shapes and are checked
//! by the kernel before they are written, so a number the robot would refuse
//! never reaches it. A stored value is the kernel's re-serialisation, not the
//! body as sent.

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::{get, put};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use probe_motion::drive_limits::{Axes, Declared, check_limits};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::prelude::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::app::AppState;
use crate::error::{ApiError, ApiResult};
use crate::page::{expected_updated_at, json_with_etag};

/// `value` as a checked `Declared` (limits and vibration bands), ready to store.
pub(crate) fn checked_declared(value: &Value, field: &str) -> ApiResult<Value> {
    let declared: Declared = serde_json::from_value(value.clone())
        .map_err(|e| ApiError::Validation(format!("{field}: {e}")))?;
    declared
        .check(field)
        .map_err(|e| ApiError::Validation(e.to_string()))?;
    let mut stored = serde_json::to_value(declared)
        .map_err(|e| ApiError::Validation(format!("{field}: {e}")))?;
    if let Some(limits) = stored.get_mut("limits") {
        drop_unset_axes(limits);
    }
    Ok(stored)
}

/// `value` as a checked per-axis profile, ready to store.
pub(crate) fn checked_profile(value: &Value, field: &str) -> ApiResult<Value> {
    let axes: Axes<Option<f64>> = serde_json::from_value(value.clone())
        .map_err(|e| ApiError::Validation(format!("{field}: {e}")))?;
    check_limits(&axes, field).map_err(|e| ApiError::Validation(e.to_string()))?;
    let mut stored =
        serde_json::to_value(axes).map_err(|e| ApiError::Validation(format!("{field}: {e}")))?;
    drop_unset_axes(&mut stored);
    Ok(stored)
}

/// Stores only the axes that hold a limit, so a row reads as what was entered.
fn drop_unset_axes(axes: &mut Value) {
    if let Some(map) = axes.as_object_mut() {
        map.retain(|_, v| !v.is_null());
    }
}

/// A robot model's own limits and bands for one payload. They stand above the
/// payload's pinned numbers and tags, and replace gross-mass scaling on the
/// axes they set.
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct PayloadLimits {
    pub robot_model_id: Uuid,
    pub payload_id: Uuid,
    /// A motion-kernel `Declared`: `{ limits, bands }`.
    #[schema(value_type = Object)]
    pub drive_limits: Value,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Body of `PUT /robot-models/{id}/payload-limits/{payload_id}`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertPayloadLimits {
    #[schema(value_type = Object)]
    pub drive_limits: Value,
}

/// The pair-override routes, under the robot model they belong to.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/robot-models/{id}/payload-limits", get(list))
        .route(
            "/robot-models/{id}/payload-limits/{payload_id}",
            put(upsert).delete(delete),
        )
}

async fn model_exists(state: &AppState, id: Uuid) -> ApiResult<()> {
    let found: Option<Uuid> = sqlx::query_scalar("SELECT id FROM robot_models WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?;
    found.map(|_| ()).ok_or(ApiError::NotFound)
}

async fn list(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<PayloadLimits>>> {
    model_exists(&state, id).await?;
    let rows = sqlx::query_as::<_, PayloadLimits>(
        "SELECT * FROM robot_model_payload_limits WHERE robot_model_id = $1 ORDER BY payload_id",
    )
    .bind(id)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

/// Creates or replaces the override. With `If-Match`, a replace only goes
/// through over the version the caller saw.
async fn upsert(
    State(state): State<AppState>,
    Path((id, payload_id)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    Json(body): Json<UpsertPayloadLimits>,
) -> ApiResult<Response> {
    let expected = expected_updated_at(&headers)?;
    model_exists(&state, id).await?;
    let payload: Option<Uuid> = sqlx::query_scalar("SELECT id FROM payloads WHERE id = $1")
        .bind(payload_id)
        .fetch_optional(&state.pool)
        .await?;
    if payload.is_none() {
        return Err(ApiError::NotFound);
    }
    let drive_limits = checked_declared(&body.drive_limits, "drive_limits")?;
    let row = sqlx::query_as::<_, PayloadLimits>(
        "INSERT INTO robot_model_payload_limits (robot_model_id, payload_id, drive_limits)
         VALUES ($1, $2, $3)
         ON CONFLICT (robot_model_id, payload_id) DO UPDATE
            SET drive_limits = EXCLUDED.drive_limits, updated_at = now()
          WHERE $4::timestamptz IS NULL OR robot_model_payload_limits.updated_at = $4
         RETURNING *",
    )
    .bind(id)
    .bind(payload_id)
    .bind(&drive_limits)
    .bind(expected)
    .fetch_optional(&state.pool)
    .await?
    .ok_or(ApiError::PreconditionFailed)?;
    // The override travels with its model's robots in the roster.
    crate::fleet_client::resync_running_solutions(&state.pool, crate::fleet_client::Scope::Robots)
        .await;
    Ok(json_with_etag(row.updated_at, row))
}

async fn delete(
    State(state): State<AppState>,
    Path((id, payload_id)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
) -> ApiResult<StatusCode> {
    let expected = expected_updated_at(&headers)?;
    // The version is checked by the delete itself: a replace committed between a
    // separate check and the delete would be deleted with it.
    let result = sqlx::query(
        "DELETE FROM robot_model_payload_limits
         WHERE robot_model_id = $1 AND payload_id = $2
           AND ($3::timestamptz IS NULL OR updated_at = $3)",
    )
    .bind(id)
    .bind(payload_id)
    .bind(expected)
    .execute(&state.pool)
    .await?;
    if result.rows_affected() == 0 {
        let exists: Option<DateTime<Utc>> = sqlx::query_scalar(
            "SELECT updated_at FROM robot_model_payload_limits
             WHERE robot_model_id = $1 AND payload_id = $2",
        )
        .bind(id)
        .bind(payload_id)
        .fetch_optional(&state.pool)
        .await?;
        return Err(if exists.is_some() {
            ApiError::PreconditionFailed
        } else {
            ApiError::NotFound
        });
    }
    crate::fleet_client::resync_running_solutions(&state.pool, crate::fleet_client::Scope::Robots)
        .await;
    Ok(StatusCode::NO_CONTENT)
}
