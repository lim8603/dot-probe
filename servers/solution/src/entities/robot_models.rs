//! `robot_models` — robot model master data (`data_model.md` §2.4).

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use probe_fleet_interface::capability::Subject;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::prelude::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use super::{empty_array, empty_cell_array, empty_object, validate_cell_array};
use crate::app::AppState;
use crate::error::{ApiError, ApiResult};
use crate::page::{
    ExactKind, ListSpec, PageParams, Paged, expected_updated_at, fetch_page, json_with_etag,
    stale_or_missing,
};

const SPEC: ListSpec = ListSpec {
    table: "robot_models",
    sortable: &["name", "robot_type", "created_at", "updated_at"],
    // 제조사는 **조직처럼** 거른다 (ADR-030 Amendment 1) — 자유 문자열이던 시절의
    // 텍스트 검색이 콤보 선택으로 바뀐다. 이름은 `organizations` 가 든다.
    filter_exact: &[
        ("robot_type", ExactKind::Text),
        ("robot_kind", ExactKind::Text),
        ("manufacturer_id", ExactKind::Uuid),
    ],
    filter_like: &["name"],
};

/// Coarse robot kinds (design 2nd revision 4.3). `robot_type` stays the
/// vendor/model label (AMR, AGV, …); this is what decides which instance
/// fields make sense (a fixed robot has no seed pose to drive to).
pub const ROBOT_KINDS: &[&str] = &["mobile", "fixed", "humanoid", "quadruped"];

/// Free-vocabulary columns whose existing values the form offers as
/// suggestions (`GET /robot-models/field-values/{field}`) — the capability
/// catalogue idiom (ADR-038) applied to plain text, so "Li-ion" and "li-ion"
/// stop accumulating as two batteries.
const SUGGESTED_FIELDS: &[&str] = &["battery", "comm", "robot_type"];

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct RobotModel {
    pub id: Uuid,
    pub name: String,
    /// 제조사 = 조직 (ADR-030 Amendment 1). 이름은 `organizations` 가 든다.
    pub manufacturer_id: Option<Uuid>,
    pub robot_type: String,
    pub capabilities: Value,
    pub capability_params: Value,
    pub kinematics_model: Option<String>,
    pub localization_strategy: Option<String>,
    /// Physical envelope, millimetres (design ②: number + unit stored apart).
    pub width_mm: Option<i32>,
    pub depth_mm: Option<i32>,
    pub height_mm: Option<i32>,
    /// Total payload across all slots.
    pub max_payload_kg: Option<f64>,
    pub battery: Option<String>,
    pub comm: Option<String>,
    /// Working reach, mm — fixed kinds only (arms). A model property: same model,
    /// same reach (design A reply #189). `None` for mobile kinds.
    pub reach_mm: Option<i32>,
    /// One of [`ROBOT_KINDS`].
    pub robot_kind: String,
    /// What the robot carries — a `CellArray` (ADR-066).
    #[schema(value_type = Object)]
    pub payload_slots: Value,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertRobotModel {
    pub name: String,
    pub manufacturer_id: Option<Uuid>,
    pub robot_type: String,
    #[serde(default = "empty_array")]
    pub capabilities: Value,
    #[serde(default = "empty_object")]
    pub capability_params: Value,
    pub kinematics_model: Option<String>,
    pub localization_strategy: Option<String>,
    #[serde(default)]
    pub width_mm: Option<i32>,
    #[serde(default)]
    pub depth_mm: Option<i32>,
    #[serde(default)]
    pub height_mm: Option<i32>,
    #[serde(default)]
    pub max_payload_kg: Option<f64>,
    #[serde(default)]
    pub battery: Option<String>,
    #[serde(default)]
    pub comm: Option<String>,
    #[serde(default)]
    pub reach_mm: Option<i32>,
    /// Defaults to `mobile` — every model before 0047 was one.
    #[serde(default = "default_kind")]
    pub robot_kind: String,
    /// `CellArray`; omitted = no slots.
    #[serde(default = "empty_cell_array")]
    #[schema(value_type = Object)]
    pub payload_slots: Value,
}

fn default_kind() -> String {
    "mobile".to_owned()
}

fn validate(body: &UpsertRobotModel) -> ApiResult<()> {
    if !ROBOT_KINDS.contains(&body.robot_kind.as_str()) {
        return Err(ApiError::Validation(format!(
            "robot_kind must be one of {}",
            ROBOT_KINDS.join(", ")
        )));
    }
    for (name, value) in [
        ("width_mm", body.width_mm),
        ("depth_mm", body.depth_mm),
        ("height_mm", body.height_mm),
        ("reach_mm", body.reach_mm),
    ] {
        if value.is_some_and(|v| v <= 0) {
            return Err(ApiError::Validation(format!("{name} must be positive")));
        }
    }
    if body
        .max_payload_kg
        .is_some_and(|kg| !kg.is_finite() || kg < 0.0)
    {
        return Err(ApiError::Validation(
            "max_payload_kg must be a non-negative number".to_owned(),
        ));
    }
    validate_cell_array(&body.payload_slots, "payload_slots")?;
    Ok(())
}

/// Trim free text; blank becomes `NULL` so the suggestion list stays clean.
fn tidy(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// `/robot-models` CRUD routes.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/robot-models", get(list).post(create))
        .route(
            "/robot-models/{id}",
            get(get_one).put(update).delete(delete),
        )
        .route("/robot-models/field-values/{field}", get(field_values))
}

/// Distinct existing values of a free-vocabulary column, for the form's
/// suggestion list. Not a catalogue table: the vocabulary *is* what the site
/// has already typed, and the form lets a new value through.
async fn field_values(
    State(state): State<AppState>,
    Path(field): Path<String>,
) -> ApiResult<Json<Vec<String>>> {
    if !SUGGESTED_FIELDS.contains(&field.as_str()) {
        return Err(ApiError::NotFound);
    }
    // `field` is whitelisted above, so interpolating the identifier is safe.
    let values: Vec<String> = sqlx::query_scalar(&format!(
        "SELECT DISTINCT {field} FROM robot_models WHERE {field} IS NOT NULL ORDER BY {field}"
    ))
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(values))
}

async fn list(
    State(state): State<AppState>,
    Query(raw): Query<HashMap<String, String>>,
) -> ApiResult<Json<Paged<RobotModel>>> {
    let params = PageParams::from_query(&raw)?;
    Ok(Json(fetch_page(&state.pool, &SPEC, &params, None).await?))
}

async fn get_one(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Response> {
    let row = sqlx::query_as::<_, RobotModel>("SELECT * FROM robot_models WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok(json_with_etag(row.updated_at, row))
}

async fn create(
    State(state): State<AppState>,
    Json(body): Json<UpsertRobotModel>,
) -> ApiResult<(StatusCode, Json<RobotModel>)> {
    super::capabilities::validate(&body.capabilities, Subject::Robot)?;
    validate(&body)?;
    let row = sqlx::query_as::<_, RobotModel>(
        "INSERT INTO robot_models
            (name, manufacturer_id, robot_type, capabilities, capability_params,
             kinematics_model, localization_strategy, width_mm, depth_mm, height_mm,
             max_payload_kg, battery, comm, robot_kind, payload_slots, reach_mm)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16)
         RETURNING *",
    )
    .bind(&body.name)
    .bind(body.manufacturer_id)
    .bind(&body.robot_type)
    .bind(&body.capabilities)
    .bind(&body.capability_params)
    .bind(&body.kinematics_model)
    .bind(&body.localization_strategy)
    .bind(body.width_mm)
    .bind(body.depth_mm)
    .bind(body.height_mm)
    .bind(body.max_payload_kg)
    .bind(tidy(body.battery.as_deref()))
    .bind(tidy(body.comm.as_deref()))
    .bind(&body.robot_kind)
    .bind(&body.payload_slots)
    .bind(body.reach_mm)
    .fetch_one(&state.pool)
    .await?;
    Ok((StatusCode::CREATED, Json(row)))
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(body): Json<UpsertRobotModel>,
) -> ApiResult<Response> {
    let expected = expected_updated_at(&headers)?;
    super::capabilities::validate(&body.capabilities, Subject::Robot)?;
    validate(&body)?;
    let row = sqlx::query_as::<_, RobotModel>(
        "UPDATE robot_models SET
            name = $2, manufacturer_id = $3, robot_type = $4, capabilities = $5,
            capability_params = $6, kinematics_model = $7, localization_strategy = $8,
            width_mm = $10, depth_mm = $11, height_mm = $12, max_payload_kg = $13,
            battery = $14, comm = $15, robot_kind = $16, payload_slots = $17,
            reach_mm = $18,
            updated_at = now()
         WHERE id = $1 AND ($9::timestamptz IS NULL OR updated_at = $9)
         RETURNING *",
    )
    .bind(id)
    .bind(&body.name)
    .bind(body.manufacturer_id)
    .bind(&body.robot_type)
    .bind(&body.capabilities)
    .bind(&body.capability_params)
    .bind(&body.kinematics_model)
    .bind(&body.localization_strategy)
    .bind(expected)
    .bind(body.width_mm)
    .bind(body.depth_mm)
    .bind(body.height_mm)
    .bind(body.max_payload_kg)
    .bind(tidy(body.battery.as_deref()))
    .bind(tidy(body.comm.as_deref()))
    .bind(&body.robot_kind)
    .bind(&body.payload_slots)
    .bind(body.reach_mm)
    .fetch_optional(&state.pool)
    .await?;
    match row {
        Some(row) => {
            // Every unit of this model that does not override inherits the
            // change, so a running fleet gets it now (ADR-039 ⑦).
            crate::fleet_client::resync_running_solutions(&state.pool).await;
            Ok(json_with_etag(row.updated_at, row))
        }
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
        "DELETE FROM robot_models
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
