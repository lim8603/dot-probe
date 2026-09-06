//! `payload_instances` — tracked payload units (`data_model.md` §2.8).
//!
//! Instances are meaningful only for payload types with `instance_tracking = true`;
//! the `usage_count` / `last_*` fields are normally advanced by task-completion
//! events, but are settable here for administrative correction.

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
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
    table: "payload_instances",
    sortable: &[
        "serial_number",
        "state",
        "usage_count",
        "created_at",
        "updated_at",
    ],
    filter_exact: &[
        ("payload_id", ExactKind::Uuid),
        ("state", ExactKind::Text),
        ("organization_id", ExactKind::Uuid),
    ],
    filter_like: &["serial_number"],
};

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct PayloadInstance {
    pub id: Uuid,
    pub payload_id: Uuid,
    pub serial_number: String,
    pub state: String,
    pub usage_count: i32,
    pub max_usage: Option<i32>,
    pub last_known_zone_id: Option<String>,
    pub last_robot_id: Option<Uuid>,
    pub last_tracked_at: Option<DateTime<Utc>>,
    /// Organization label (ADR-030). Instances carry it, payload models do not.
    pub organization_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertPayloadInstance {
    pub payload_id: Uuid,
    pub serial_number: String,
    #[serde(default = "default_active")]
    pub state: String,
    #[serde(default)]
    pub usage_count: i32,
    pub max_usage: Option<i32>,
    pub last_known_zone_id: Option<String>,
    pub last_robot_id: Option<Uuid>,
    pub last_tracked_at: Option<DateTime<Utc>>,
    /// Organization label; `null` clears it.
    pub organization_id: Option<Uuid>,
}

fn default_active() -> String {
    "Active".to_owned()
}

/// `/payload-instances` CRUD routes.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/payload-instances", get(list).post(create))
        .route("/payload-instances/batch", post(create_batch))
        .route(
            "/payload-instances/{id}",
            get(get_one).put(update).delete(delete),
        )
}

async fn list(
    State(state): State<AppState>,
    Query(raw): Query<HashMap<String, String>>,
) -> ApiResult<Json<Paged<PayloadInstance>>> {
    let params = PageParams::from_query(&raw)?;
    Ok(Json(fetch_page(&state.pool, &SPEC, &params, None).await?))
}

async fn get_one(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Response> {
    let row = sqlx::query_as::<_, PayloadInstance>("SELECT * FROM payload_instances WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok(json_with_etag(row.updated_at, row))
}

/// `POST /payload-instances/batch` — `count` tracked carriers of one payload
/// type (design 7.3). Only a type with `instance_tracking` has instances at
/// all: a type run "by type only" answers 422 here, not an empty success.
#[derive(Debug, Deserialize, ToSchema)]
pub struct BatchPayloadInstances {
    pub payload_id: Uuid,
    pub organization_id: Option<Uuid>,
    #[serde(default)]
    pub max_usage: Option<i32>,
    #[serde(flatten)]
    pub serials: super::batch::SerialSpec,
}

async fn create_batch(
    State(state): State<AppState>,
    Json(body): Json<BatchPayloadInstances>,
) -> ApiResult<(StatusCode, Json<Vec<PayloadInstance>>)> {
    let default_prefix =
        super::settings::batch_prefix(&state.pool, super::settings::BATCH_PREFIX_PAYLOAD).await?;
    let serials = body.serials.serials(&default_prefix)?;
    let mut tx = state.pool.begin().await?;
    let tracking: Option<bool> =
        sqlx::query_scalar("SELECT instance_tracking FROM payloads WHERE id = $1")
            .bind(body.payload_id)
            .fetch_optional(&mut *tx)
            .await?;
    match tracking {
        None => return Err(ApiError::Validation("unknown payload_id".to_owned())),
        Some(false) => {
            return Err(ApiError::Validation(
                "this payload type is not instance-tracked — enable instance_tracking on the \
                 type before registering carriers"
                    .to_owned(),
            ));
        }
        Some(true) => {}
    }
    let taken: Vec<String> = sqlx::query_scalar(
        "SELECT serial_number FROM payload_instances WHERE serial_number = ANY($1) ORDER BY 1",
    )
    .bind(&serials)
    .fetch_all(&mut *tx)
    .await?;
    if !taken.is_empty() {
        return Err(super::batch::taken(&taken));
    }
    let mut rows = Vec::with_capacity(serials.len());
    for serial in &serials {
        rows.push(
            sqlx::query_as::<_, PayloadInstance>(
                "INSERT INTO payload_instances (payload_id, serial_number, max_usage, organization_id)
                 VALUES ($1, $2, $3, $4)
                 RETURNING *",
            )
            .bind(body.payload_id)
            .bind(serial)
            .bind(body.max_usage)
            .bind(body.organization_id)
            .fetch_one(&mut *tx)
            .await?,
        );
    }
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(rows)))
}

async fn create(
    State(state): State<AppState>,
    Json(body): Json<UpsertPayloadInstance>,
) -> ApiResult<(StatusCode, Json<PayloadInstance>)> {
    let row = sqlx::query_as::<_, PayloadInstance>(
        "INSERT INTO payload_instances
            (payload_id, serial_number, state, usage_count, max_usage,
             last_known_zone_id, last_robot_id, last_tracked_at, organization_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
         RETURNING *",
    )
    .bind(body.payload_id)
    .bind(&body.serial_number)
    .bind(&body.state)
    .bind(body.usage_count)
    .bind(body.max_usage)
    .bind(&body.last_known_zone_id)
    .bind(body.last_robot_id)
    .bind(body.last_tracked_at)
    .bind(body.organization_id)
    .fetch_one(&state.pool)
    .await?;
    Ok((StatusCode::CREATED, Json(row)))
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(body): Json<UpsertPayloadInstance>,
) -> ApiResult<Response> {
    let expected = expected_updated_at(&headers)?;
    let row = sqlx::query_as::<_, PayloadInstance>(
        "UPDATE payload_instances SET
            payload_id = $2, serial_number = $3, state = $4, usage_count = $5,
            max_usage = $6, last_known_zone_id = $7, last_robot_id = $8,
            last_tracked_at = $9, organization_id = $11, updated_at = now()
         WHERE id = $1 AND ($10::timestamptz IS NULL OR updated_at = $10)
         RETURNING *",
    )
    .bind(id)
    .bind(body.payload_id)
    .bind(&body.serial_number)
    .bind(&body.state)
    .bind(body.usage_count)
    .bind(body.max_usage)
    .bind(&body.last_known_zone_id)
    .bind(body.last_robot_id)
    .bind(body.last_tracked_at)
    .bind(expected)
    .bind(body.organization_id)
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
        "DELETE FROM payload_instances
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
