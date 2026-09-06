//! `robot_instances` — per-unit robot instances (`data_model.md` §2.5).
//!
//! Reads go through the `robot_instance_rows` view (0050), which adds what the
//! instance table shows next to a unit (design A): the solutions whose
//! assignment rows name it (`placements`) and the software instances bound to
//! it (`software`). Writes hit the base table and re-read the view.

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use probe_fleet_interface::capability::Subject;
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
    table: "robot_instance_rows",
    sortable: &["serial_number", "created_at", "updated_at"],
    filter_exact: &[
        ("model_id", ExactKind::Uuid),
        ("organization_id", ExactKind::Uuid),
    ],
    filter_like: &["serial_number"],
};

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct RobotInstance {
    pub id: Uuid,
    pub model_id: Uuid,
    pub serial_number: String,
    pub capabilities_override: Option<Value>,
    pub capability_params_override: Option<Value>,
    /// Persisted initial pose `{x, y, theta}` in map meters/radians;
    /// `None` = 미지정 (an operator places the robot in the fleet view).
    pub seed_pose: Option<Value>,
    /// Organization label (ADR-030). Instances carry it, models do not — a
    /// model is a vendor catalog entry, an instance is a machine on a site.
    pub organization_id: Option<Uuid>,
    /// `[{solution_id, solution_name, lifecycle}]` — solutions whose live
    /// assignment rows name this unit (view 0050). Empty = 미배치.
    #[schema(value_type = Vec<Object>)]
    pub placements: Value,
    /// `[{package_name, version, state}]` — software instances bound to this
    /// unit. Read-only here; install · start · stop live in the software view.
    #[schema(value_type = Vec<Object>)]
    pub software: Value,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertRobotInstance {
    pub model_id: Uuid,
    pub serial_number: String,
    pub capabilities_override: Option<Value>,
    pub capability_params_override: Option<Value>,
    /// PUT is full-replace: absent = `null` (clears a stored pose). No PATCH
    /// tri-state (absent=keep / null=clear) — with a single form as the only
    /// consumer it is overdesign, and the client already re-sends unseen
    /// fields it fetched (058D preservation rule). Convention:
    /// `coding_convention.md` §API 계약 "PUT 의미론" (#102 D1, Master 승인).
    #[serde(default)]
    pub seed_pose: Option<Value>,
    /// Organization label; `null` clears it.
    pub organization_id: Option<Uuid>,
}

/// `seed_pose` must be `{x, y, theta}` with numeric members when present —
/// same shape the overlay ports/equipment use (`super::validate_pose_value`).
fn validate_seed_pose(pose: Option<&Value>) -> ApiResult<()> {
    match pose {
        None => Ok(()),
        Some(value) => super::validate_pose_value(value, "seed_pose"),
    }
}

/// `/robot-instances` CRUD routes.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/robot-instances", get(list).post(create))
        .route("/robot-instances/batch", post(create_batch))
        .route(
            "/robot-instances/{id}",
            get(get_one).put(update).delete(delete),
        )
}

async fn fetch(state: &AppState, id: Uuid) -> ApiResult<Option<RobotInstance>> {
    Ok(
        sqlx::query_as::<_, RobotInstance>("SELECT * FROM robot_instance_rows WHERE id = $1")
            .bind(id)
            .fetch_optional(&state.pool)
            .await?,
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
    let row = fetch(&state, id).await?.ok_or(ApiError::NotFound)?;
    Ok(json_with_etag(row.updated_at, row))
}

/// `POST /robot-instances/batch` — `count` units of one model in one go
/// (design ③). All rows or none: a taken serial answers 409 with the list and
/// leaves nothing behind. Without a `serial_prefix` the solution-wide default
/// applies (`settings::BATCH_PREFIX_ROBOT`).
#[derive(Debug, Deserialize, ToSchema)]
pub struct BatchRobotInstances {
    pub model_id: Uuid,
    /// Organization label for every unit; `null` = none.
    pub organization_id: Option<Uuid>,
    /// Applied to every unit; `null` = 미지정.
    #[serde(default)]
    pub seed_pose: Option<Value>,
    #[serde(flatten)]
    pub serials: super::batch::SerialSpec,
}

async fn create_batch(
    State(state): State<AppState>,
    Json(body): Json<BatchRobotInstances>,
) -> ApiResult<(StatusCode, Json<Vec<RobotInstance>>)> {
    validate_seed_pose(body.seed_pose.as_ref())?;
    let default_prefix =
        super::settings::batch_prefix(&state.pool, super::settings::BATCH_PREFIX_ROBOT).await?;
    let serials = body.serials.serials(&default_prefix)?;
    let mut tx = state.pool.begin().await?;
    let model_exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM robot_models WHERE id = $1)")
            .bind(body.model_id)
            .fetch_one(&mut *tx)
            .await?;
    if !model_exists {
        return Err(ApiError::Validation("unknown model_id".to_owned()));
    }
    let taken: Vec<String> = sqlx::query_scalar(
        "SELECT serial_number FROM robot_instances WHERE serial_number = ANY($1) ORDER BY 1",
    )
    .bind(&serials)
    .fetch_all(&mut *tx)
    .await?;
    if !taken.is_empty() {
        return Err(super::batch::taken(&taken));
    }
    let mut ids = Vec::with_capacity(serials.len());
    for serial in &serials {
        ids.push(
            sqlx::query_scalar::<_, Uuid>(
                "INSERT INTO robot_instances (model_id, serial_number, seed_pose, organization_id)
                 VALUES ($1, $2, $3, $4)
                 RETURNING id",
            )
            .bind(body.model_id)
            .bind(serial)
            .bind(&body.seed_pose)
            .bind(body.organization_id)
            .fetch_one(&mut *tx)
            .await?,
        );
    }
    tx.commit().await?;
    let mut rows = Vec::with_capacity(ids.len());
    for id in ids {
        rows.push(fetch(&state, id).await?.ok_or(ApiError::NotFound)?);
    }
    Ok((StatusCode::CREATED, Json(rows)))
}

async fn create(
    State(state): State<AppState>,
    Json(body): Json<UpsertRobotInstance>,
) -> ApiResult<(StatusCode, Json<RobotInstance>)> {
    validate_seed_pose(body.seed_pose.as_ref())?;
    super::capabilities::validate_optional(body.capabilities_override.as_ref(), Subject::Robot)?;
    let id = sqlx::query_scalar::<_, Uuid>(
        "INSERT INTO robot_instances
            (model_id, serial_number, capabilities_override, capability_params_override,
             seed_pose, organization_id)
         VALUES ($1, $2, $3, $4, $5, $6)
         RETURNING id",
    )
    .bind(body.model_id)
    .bind(&body.serial_number)
    .bind(&body.capabilities_override)
    .bind(&body.capability_params_override)
    .bind(&body.seed_pose)
    .bind(body.organization_id)
    .fetch_one(&state.pool)
    .await?;
    let row = fetch(&state, id).await?.ok_or(ApiError::NotFound)?;
    Ok((StatusCode::CREATED, Json(row)))
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(body): Json<UpsertRobotInstance>,
) -> ApiResult<Response> {
    let expected = expected_updated_at(&headers)?;
    validate_seed_pose(body.seed_pose.as_ref())?;
    super::capabilities::validate_optional(body.capabilities_override.as_ref(), Subject::Robot)?;
    let updated = sqlx::query_scalar::<_, Uuid>(
        "UPDATE robot_instances SET
            model_id = $2, serial_number = $3, capabilities_override = $4,
            capability_params_override = $5, seed_pose = $6,
            organization_id = $8, updated_at = now()
         WHERE id = $1 AND ($7::timestamptz IS NULL OR updated_at = $7)
         RETURNING id",
    )
    .bind(id)
    .bind(body.model_id)
    .bind(&body.serial_number)
    .bind(&body.capabilities_override)
    .bind(&body.capability_params_override)
    .bind(&body.seed_pose)
    .bind(expected)
    .bind(body.organization_id)
    .fetch_optional(&state.pool)
    .await?;
    match updated {
        Some(id) => {
            // A unit's declared capabilities just changed; a running fleet
            // learns it now, not at the next restart (ADR-039 ⑦).
            crate::fleet_client::resync_running_solutions(&state.pool).await;
            let row = fetch(&state, id).await?.ok_or(ApiError::NotFound)?;
            Ok(json_with_etag(row.updated_at, row))
        }
        None => Err(stale_or_missing(&state.pool, "robot_instances", id).await),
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
        return Err(stale_or_missing(&state.pool, "robot_instances", id).await);
    }
    // The unit is gone from master data, so its declaration goes with it —
    // this is the recall ADR-039 ④ added.
    crate::fleet_client::resync_running_solutions(&state.pool).await;
    Ok(StatusCode::NO_CONTENT)
}
