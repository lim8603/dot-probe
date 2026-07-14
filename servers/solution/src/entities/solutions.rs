//! `solutions` — solution lifecycle (`data_model.md` §2.12, TASK-016).
//!
//! Beyond plain CRUD this module owns the lifecycle state machine:
//!
//! - `state`: `Created` -> `Running(Simulation)` | `Running(Live)` -> `Stopped`,
//!   plus a fault `Error` state.
//! - `environment_profile`: `SIMULATION` / `SHADOW` / `CANARY` / `LIVE`.
//!
//! Guards: a running solution cannot be deleted (BR-SOL-01); the environment
//! profile can only change while not running (BR-SOL-02); starting in a `LIVE`
//! profile requires a passing promotion gate (see [`super::promotion_gates`]).

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::prelude::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use super::promotion_gates::latest_gate_passes;
use super::{default_profile, empty_array, valid_profile};
use crate::app::AppState;
use crate::error::{ApiError, ApiResult};
use crate::page::{
    ExactKind, ListSpec, PageParams, Paged, expected_version, fetch_page, json_with_version_etag,
    stale_or_missing,
};

const SPEC: ListSpec = ListSpec {
    table: "solutions",
    sortable: &[
        "name",
        "state",
        "environment_profile",
        "created_at",
        "updated_at",
    ],
    filter_exact: &[
        ("state", ExactKind::Text),
        ("environment_profile", ExactKind::Text),
        ("layout_id", ExactKind::Uuid),
    ],
    filter_like: &["name"],
};

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct Solution {
    pub id: Uuid,
    pub name: String,
    pub layout_id: Uuid,
    pub world_pack_hash: String,
    pub robot_assignments: Value,
    pub policy_json: Option<Value>,
    pub sw_package_ids: Option<Value>,
    pub state: String,
    pub environment_profile: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub version: i32,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateSolution {
    pub name: String,
    pub layout_id: Uuid,
    pub world_pack_hash: String,
    #[serde(default = "empty_array")]
    pub robot_assignments: Value,
    pub policy_json: Option<Value>,
    pub sw_package_ids: Option<Value>,
    #[serde(default = "default_profile")]
    pub environment_profile: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateSolution {
    pub name: String,
    #[serde(default = "empty_array")]
    pub robot_assignments: Value,
    pub policy_json: Option<Value>,
    pub sw_package_ids: Option<Value>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SetProfile {
    pub profile: String,
}

/// True while the solution is in either running state.
fn is_running(state: &str) -> bool {
    state.starts_with("Running")
}

/// `/solutions` CRUD + lifecycle routes.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/solutions", get(list).post(create))
        .route("/solutions/{id}", get(get_one).put(update).delete(delete))
        .route("/solutions/{id}/start", post(start))
        .route("/solutions/{id}/stop", post(stop))
        .route("/solutions/{id}/environment-profile", put(set_profile))
}

async fn list(
    State(state): State<AppState>,
    Query(raw): Query<HashMap<String, String>>,
) -> ApiResult<Json<Paged<Solution>>> {
    let params = PageParams::from_query(&raw)?;
    Ok(Json(fetch_page(&state.pool, &SPEC, &params, None).await?))
}

async fn get_one(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Response> {
    let row = fetch(&state, id).await?;
    // Solutions carry a `version` optimistic-lock counter — derive the ETag
    // from it (exact, monotonic) instead of the updated_at timestamp.
    Ok(json_with_version_etag(row.version, row))
}

async fn create(
    State(state): State<AppState>,
    Json(body): Json<CreateSolution>,
) -> ApiResult<(StatusCode, Json<Solution>)> {
    if !valid_profile(&body.environment_profile) {
        return Err(ApiError::Validation(format!(
            "invalid environment_profile: {}",
            body.environment_profile
        )));
    }
    let row = sqlx::query_as::<_, Solution>(
        "INSERT INTO solutions
            (name, layout_id, world_pack_hash, robot_assignments, policy_json,
             sw_package_ids, environment_profile)
         VALUES ($1, $2, $3, $4, $5, $6, $7)
         RETURNING *",
    )
    .bind(&body.name)
    .bind(body.layout_id)
    .bind(&body.world_pack_hash)
    .bind(&body.robot_assignments)
    .bind(&body.policy_json)
    .bind(&body.sw_package_ids)
    .bind(&body.environment_profile)
    .fetch_one(&state.pool)
    .await?;
    Ok((StatusCode::CREATED, Json(row)))
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(body): Json<UpdateSolution>,
) -> ApiResult<Response> {
    let expected = expected_version(&headers)?;
    let row = sqlx::query_as::<_, Solution>(
        "UPDATE solutions SET
            name = $2, robot_assignments = $3, policy_json = $4, sw_package_ids = $5,
            version = version + 1, updated_at = now()
         WHERE id = $1 AND ($6::integer IS NULL OR version = $6)
         RETURNING *",
    )
    .bind(id)
    .bind(&body.name)
    .bind(&body.robot_assignments)
    .bind(&body.policy_json)
    .bind(&body.sw_package_ids)
    .bind(expected)
    .fetch_optional(&state.pool)
    .await?;
    match row {
        Some(row) => Ok(json_with_version_etag(row.version, row)),
        None => Err(stale_or_missing(&state.pool, SPEC.table, id).await),
    }
}

/// Delete — refused while running (BR-SOL-01). Promotion gates belong to the
/// solution, so they are removed in the same transaction.
async fn delete(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> ApiResult<StatusCode> {
    let expected = expected_version(&headers)?;
    let current = fetch(&state, id).await?;
    if expected.is_some_and(|version| version != current.version) {
        return Err(ApiError::PreconditionFailed);
    }
    if is_running(&current.state) {
        return Err(ApiError::Conflict(
            "cannot delete a running solution".to_owned(),
        ));
    }
    let mut tx = state.pool.begin().await?;
    sqlx::query("DELETE FROM promotion_gates WHERE solution_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    // Pin the version we inspected so a concurrent update between the fetch
    // and this DELETE surfaces as 412 instead of silently removing newer state.
    let result = sqlx::query("DELETE FROM solutions WHERE id = $1 AND version = $2")
        .bind(id)
        .bind(current.version)
        .execute(&mut *tx)
        .await?;
    if result.rows_affected() == 0 {
        tx.rollback().await?;
        return Err(stale_or_missing(&state.pool, SPEC.table, id).await);
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Start — `Created`/`Stopped`/`Error` -> running. A `LIVE` profile additionally
/// requires the latest promotion gate to pass (else 422).
async fn start(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Json<Solution>> {
    let current = fetch(&state, id).await?;
    if is_running(&current.state) {
        return Err(ApiError::Conflict("solution is already running".to_owned()));
    }

    let target = if current.environment_profile == "LIVE" {
        if !latest_gate_passes(&state.pool, id).await? {
            return Err(ApiError::Validation(
                "promotion gate not passed; cannot start in LIVE profile".to_owned(),
            ));
        }
        "Running(Live)"
    } else {
        "Running(Simulation)"
    };

    Ok(Json(set_state(&state, id, target).await?))
}

/// Stop — any state -> `Stopped` (idempotent).
async fn stop(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Json<Solution>> {
    // Surface 404 for an unknown id rather than silently updating zero rows.
    fetch(&state, id).await?;
    Ok(Json(set_state(&state, id, "Stopped").await?))
}

/// Change the environment profile — only while not running (BR-SOL-02).
async fn set_profile(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<SetProfile>,
) -> ApiResult<Json<Solution>> {
    if !valid_profile(&body.profile) {
        return Err(ApiError::Validation(format!(
            "invalid environment_profile: {}",
            body.profile
        )));
    }
    let current = fetch(&state, id).await?;
    if is_running(&current.state) {
        return Err(ApiError::Conflict(
            "cannot change environment profile while running".to_owned(),
        ));
    }
    let row = sqlx::query_as::<_, Solution>(
        "UPDATE solutions SET environment_profile = $2, version = version + 1, updated_at = now()
         WHERE id = $1
         RETURNING *",
    )
    .bind(id)
    .bind(&body.profile)
    .fetch_one(&state.pool)
    .await?;
    Ok(Json(row))
}

/// Fetch a solution or map a missing row to 404.
async fn fetch(state: &AppState, id: Uuid) -> ApiResult<Solution> {
    sqlx::query_as::<_, Solution>("SELECT * FROM solutions WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or(ApiError::NotFound)
}

/// Apply a state transition and return the updated row.
async fn set_state(state: &AppState, id: Uuid, new_state: &str) -> ApiResult<Solution> {
    let row = sqlx::query_as::<_, Solution>(
        "UPDATE solutions SET state = $2, version = version + 1, updated_at = now()
         WHERE id = $1
         RETURNING *",
    )
    .bind(id)
    .bind(new_state)
    .fetch_one(&state.pool)
    .await?;
    Ok(row)
}
