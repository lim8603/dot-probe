//! `equipments` — equipment **instances**: one installed unit of an equipment
//! type (`data_model.md` §2.6, ADR-062).
//!
//! Three layers: kind (code catalogue) → type (`equipment_types`, vendor model
//! with maker and shared spec) → **instance** (this table — asset identity,
//! owner organization, per-unit properties, declared capabilities, and the
//! `sw_instances` that are installed on it) → placement (solution overlay,
//! TASK-173 S2). Instances are created here and in no other screen; the
//! layout editor only picks a registered instance and places it.
//!
//! The manufacturer lives on the type since 0039 (it used to sit here while
//! there was no model tier — #146, superseded by ADR-062). Capabilities stay
//! per instance (ADR-038 — judgement is per (robot × equipment) pair).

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

use super::empty_object;
use crate::app::AppState;
use crate::error::{ApiError, ApiResult};
use crate::page::{
    ExactKind, ListSpec, PageParams, Paged, expected_updated_at, fetch_page, json_with_etag,
    stale_or_missing,
};

/// Reads go through `equipment_rows`, which joins the type so a row carries
/// its kind (`equipment_type` — the old column name, kept so
/// `filter[equipment_type]=Charger` still means what it meant), type name and
/// manufacturer without a second query.
const SPEC: ListSpec = ListSpec {
    table: "equipment_rows",
    sortable: &[
        "name",
        "type_name",
        "equipment_type",
        "created_at",
        "updated_at",
    ],
    filter_exact: &[
        ("type_id", ExactKind::Uuid),
        ("equipment_type", ExactKind::Text),
        ("organization_id", ExactKind::Uuid),
        ("manufacturer_id", ExactKind::Uuid),
        // 「전체 | 미배치」 — `false` = 어느 도면도 가리키지 않는 개체 (0041).
        ("placed", ExactKind::Bool),
    ],
    filter_like: &["name", "type_name"],
};

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct Equipment {
    pub id: Uuid,
    pub name: String,
    /// Reference tier (`equipment_types`).
    pub type_id: Uuid,
    /// Read from the type — display only.
    pub type_name: String,
    /// The type's kind — read from the type, display/filter only.
    pub equipment_type: String,
    /// The type's manufacturer — read from the type, display/filter only.
    pub manufacturer_id: Option<Uuid>,
    /// Whether the type is a seeded generic row ("vendor not decided yet").
    pub type_is_system: bool,
    /// Per-unit properties (free JSON — the shared spec lives on the type).
    pub properties: Value,
    /// Declared capabilities, shared catalogue (ADR-038). Same shape as
    /// `robot_models.capabilities` — judgement is per (robot × equipment) pair.
    pub capabilities: Value,
    /// Owner organization (ADR-030 Amendment 1) — a filter aid, not an access
    /// boundary.
    pub organization_id: Option<Uuid>,
    /// Where this unit is placed — every overlay whose `equipments[]` points at
    /// it: `[{ solution_id, solution_name, map_id, lifecycle }]`, empty =
    /// 「미배치」 (0040). Read-only; the layout editor writes placements.
    pub placements: Value,
    /// `placements` non-empty — the exact-filter shadow of the array (0041).
    pub placed: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertEquipment {
    pub name: String,
    pub type_id: Uuid,
    #[serde(default = "empty_object")]
    pub properties: Value,
    /// Omitted = declares nothing (a complete answer, not a missing one).
    #[serde(default = "super::empty_array")]
    pub capabilities: Value,
    /// Owner organization; `null` clears it.
    pub organization_id: Option<Uuid>,
}

/// `/equipments` CRUD routes.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/equipments", get(list).post(create))
        .route("/equipments/batch", post(create_batch))
        .route("/equipments/{id}", get(get_one).put(update).delete(delete))
}

async fn fetch(state: &AppState, id: Uuid) -> ApiResult<Option<Equipment>> {
    Ok(
        sqlx::query_as::<_, Equipment>("SELECT * FROM equipment_rows WHERE id = $1")
            .bind(id)
            .fetch_optional(&state.pool)
            .await?,
    )
}

async fn list(
    State(state): State<AppState>,
    Query(raw): Query<HashMap<String, String>>,
) -> ApiResult<Json<Paged<Equipment>>> {
    let params = PageParams::from_query(&raw)?;
    Ok(Json(fetch_page(&state.pool, &SPEC, &params, None).await?))
}

async fn get_one(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Response> {
    let row = fetch(&state, id).await?.ok_or(ApiError::NotFound)?;
    Ok(json_with_etag(row.updated_at, row))
}

/// `POST /equipments/batch` — `count` units of one type, named
/// `prefix + number` (design 5.5, the robot batch idiom). Names are unique
/// per site by convention, so a taken name is a 409 like a taken serial.
#[derive(Debug, Deserialize, ToSchema)]
pub struct BatchEquipments {
    pub type_id: Uuid,
    pub organization_id: Option<Uuid>,
    #[serde(default = "empty_object")]
    pub properties: Value,
    #[serde(default = "super::empty_array")]
    pub capabilities: Value,
    #[serde(flatten)]
    pub names: super::batch::SerialSpec,
}

async fn create_batch(
    State(state): State<AppState>,
    Json(body): Json<BatchEquipments>,
) -> ApiResult<(StatusCode, Json<Vec<Equipment>>)> {
    super::capabilities::validate(&body.capabilities, Subject::Equipment)?;
    let default_prefix =
        super::settings::batch_prefix(&state.pool, super::settings::BATCH_PREFIX_EQUIPMENT).await?;
    let names = body.names.serials(&default_prefix)?;
    let mut tx = state.pool.begin().await?;
    let type_exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM equipment_types WHERE id = $1)")
            .bind(body.type_id)
            .fetch_one(&mut *tx)
            .await?;
    if !type_exists {
        return Err(ApiError::Validation("unknown type_id".to_owned()));
    }
    let taken: Vec<String> =
        sqlx::query_scalar("SELECT name FROM equipments WHERE name = ANY($1) ORDER BY 1")
            .bind(&names)
            .fetch_all(&mut *tx)
            .await?;
    if !taken.is_empty() {
        return Err(super::batch::taken(&taken));
    }
    let mut ids = Vec::with_capacity(names.len());
    for name in &names {
        ids.push(
            sqlx::query_scalar::<_, Uuid>(
                "INSERT INTO equipments (name, type_id, properties, capabilities, organization_id)
                 VALUES ($1, $2, $3, $4, $5)
                 RETURNING id",
            )
            .bind(name)
            .bind(body.type_id)
            .bind(&body.properties)
            .bind(&body.capabilities)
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
    Json(body): Json<UpsertEquipment>,
) -> ApiResult<(StatusCode, Json<Equipment>)> {
    super::capabilities::validate(&body.capabilities, Subject::Equipment)?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO equipments (name, type_id, properties, capabilities, organization_id)
         VALUES ($1, $2, $3, $4, $5)
         RETURNING id",
    )
    .bind(&body.name)
    .bind(body.type_id)
    .bind(&body.properties)
    .bind(&body.capabilities)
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
    Json(body): Json<UpsertEquipment>,
) -> ApiResult<Response> {
    let expected = expected_updated_at(&headers)?;
    super::capabilities::validate(&body.capabilities, Subject::Equipment)?;
    let updated: Option<Uuid> = sqlx::query_scalar(
        "UPDATE equipments SET
            name = $2, type_id = $3, properties = $4, capabilities = $5,
            organization_id = $6, updated_at = now()
         WHERE id = $1 AND ($7::timestamptz IS NULL OR updated_at = $7)
         RETURNING id",
    )
    .bind(id)
    .bind(&body.name)
    .bind(body.type_id)
    .bind(&body.properties)
    .bind(&body.capabilities)
    .bind(body.organization_id)
    .bind(expected)
    .fetch_optional(&state.pool)
    .await?;
    match updated {
        Some(id) => {
            let row = fetch(&state, id).await?.ok_or(ApiError::NotFound)?;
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
    // A placed unit stays — the overlay that points at it would otherwise
    // dangle (drafts included: the editor would lose what it placed).
    let current = fetch(&state, id).await?.ok_or(ApiError::NotFound)?;
    if let Some(n) = current
        .placements
        .as_array()
        .map(Vec::len)
        .filter(|n| *n > 0)
    {
        return Err(ApiError::Conflict(format!(
            "equipment is placed in {n} solution overlay(s) — remove it from the layout first"
        )));
    }
    let result = sqlx::query(
        "DELETE FROM equipments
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
