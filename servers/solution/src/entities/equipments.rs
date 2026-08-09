//! `equipments` — field equipment master data (`data_model.md` §2.6).
//!
//! **설비는 개체 한 층이다 — 모델 층을 두지 않는다** (Master #146). 로봇이
//! `robot_models` ↔ `robot_instances` 로 갈린 것과 대비되는데, 이것은 **미완이 아니라
//! 결정**이다: 모델 층은 *같은 것이 여럿*일 때 공유 사실을 한 곳에 두는 장치인데,
//! 설비는 *"어떤 제조업이냐, 어떤 공장이냐에 따라 천차만별"* 이고 **인터페이스가
//! 표준화되지 않아** 상속시킬 공유 사실이 없다. 실측으로도 이 표의 내용은 이미 전부
//! 개체별이다 — `properties` 는 타입별 유연 스키마이고 `capabilities` 는 개체가
//! 선언한다(ADR-038).
//!
//! 그래서 **`manufacturer_id` 도 개체가 든다**(ADR-030 Amendment 1) — 붙일 모델 층이
//! 없고, `equipment_type` 은 **종류**이지 회사가 아니다(거기 달면 *"모든 충전기는 한
//! 회사가 만들었다"* 가 된다).
//!
//! 표준화되지 않는 인터페이스를 받는 자리는 **`facility` 축**이다(`ports/probe-charger`
//! 가 그 선례 — *"as facility infrastructure, not robot devices"*). 근거 전문과
//! 되살아나는 트리거는 `domain_model.md` §설비에 모델 층을 두지 않는 이유.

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

use super::empty_object;
use crate::app::AppState;
use crate::error::{ApiError, ApiResult};
use crate::page::{
    ExactKind, ListSpec, PageParams, Paged, expected_updated_at, fetch_page, json_with_etag,
    stale_or_missing,
};

const SPEC: ListSpec = ListSpec {
    table: "equipments",
    sortable: &["name", "equipment_type", "created_at", "updated_at"],
    filter_exact: &[
        ("equipment_type", ExactKind::Text),
        ("organization_id", ExactKind::Uuid),
        // 같은 명부의 두 번째 역할 (ADR-030 Amendment 1) — 소유자와 제조사가
        // 나란히 걸린다. 설비는 모델 층이 없어 개체가 직접 든다.
        ("manufacturer_id", ExactKind::Uuid),
    ],
    filter_like: &["name"],
};

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct Equipment {
    pub id: Uuid,
    pub name: String,
    pub equipment_type: String,
    pub properties: Value,
    /// Declared capabilities, shared catalogue (ADR-038). Same shape as
    /// `robot_models.capabilities` — judgement is per (robot × equipment) pair.
    pub capabilities: Value,
    /// Owner organization (ADR-030 Amendment 1) — a filter aid, not an access
    /// boundary.
    pub organization_id: Option<Uuid>,
    /// Manufacturer — the same registry in its other role: who built it.
    pub manufacturer_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertEquipment {
    pub name: String,
    pub equipment_type: String,
    #[serde(default = "empty_object")]
    pub properties: Value,
    /// Omitted = declares nothing (a complete answer, not a missing one).
    #[serde(default = "super::empty_array")]
    pub capabilities: Value,
    /// Owner organization; `null` clears it.
    pub organization_id: Option<Uuid>,
    /// Manufacturer organization; `null` clears it.
    pub manufacturer_id: Option<Uuid>,
}

/// `/equipments` CRUD routes.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/equipments", get(list).post(create))
        .route("/equipments/{id}", get(get_one).put(update).delete(delete))
}

async fn list(
    State(state): State<AppState>,
    Query(raw): Query<HashMap<String, String>>,
) -> ApiResult<Json<Paged<Equipment>>> {
    let params = PageParams::from_query(&raw)?;
    Ok(Json(fetch_page(&state.pool, &SPEC, &params, None).await?))
}

async fn get_one(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Response> {
    let row = sqlx::query_as::<_, Equipment>("SELECT * FROM equipments WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok(json_with_etag(row.updated_at, row))
}

async fn create(
    State(state): State<AppState>,
    Json(body): Json<UpsertEquipment>,
) -> ApiResult<(StatusCode, Json<Equipment>)> {
    super::capabilities::validate(&body.capabilities, Subject::Equipment)?;
    let row = sqlx::query_as::<_, Equipment>(
        "INSERT INTO equipments
            (name, equipment_type, properties, capabilities, organization_id, manufacturer_id)
         VALUES ($1, $2, $3, $4, $5, $6)
         RETURNING *",
    )
    .bind(&body.name)
    .bind(&body.equipment_type)
    .bind(&body.properties)
    .bind(&body.capabilities)
    .bind(body.organization_id)
    .bind(body.manufacturer_id)
    .fetch_one(&state.pool)
    .await?;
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
    let row = sqlx::query_as::<_, Equipment>(
        "UPDATE equipments SET
            name = $2, equipment_type = $3, properties = $4,
            organization_id = $6, capabilities = $7, manufacturer_id = $8,
            updated_at = now()
         WHERE id = $1 AND ($5::timestamptz IS NULL OR updated_at = $5)
         RETURNING *",
    )
    .bind(id)
    .bind(&body.name)
    .bind(&body.equipment_type)
    .bind(&body.properties)
    .bind(expected)
    .bind(body.organization_id)
    .bind(&body.capabilities)
    .bind(body.manufacturer_id)
    .fetch_optional(&state.pool)
    .await?;
    match row {
        Some(row) => Ok(json_with_etag(row.updated_at, row)),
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
