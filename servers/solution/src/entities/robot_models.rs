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

use super::{empty_array, empty_object};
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
        ("manufacturer_id", ExactKind::Uuid),
    ],
    filter_like: &["name"],
};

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
    let row = sqlx::query_as::<_, RobotModel>(
        "INSERT INTO robot_models
            (name, manufacturer_id, robot_type, capabilities, capability_params,
             kinematics_model, localization_strategy)
         VALUES ($1, $2, $3, $4, $5, $6, $7)
         RETURNING *",
    )
    .bind(&body.name)
    .bind(body.manufacturer_id)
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
    headers: HeaderMap,
    Json(body): Json<UpsertRobotModel>,
) -> ApiResult<Response> {
    let expected = expected_updated_at(&headers)?;
    super::capabilities::validate(&body.capabilities, Subject::Robot)?;
    let row = sqlx::query_as::<_, RobotModel>(
        "UPDATE robot_models SET
            name = $2, manufacturer_id = $3, robot_type = $4, capabilities = $5,
            capability_params = $6, kinematics_model = $7, localization_strategy = $8,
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
