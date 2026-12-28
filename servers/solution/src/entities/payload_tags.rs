//! `payload_tags` — site-made payload tags (ADR-099 D4).
//!
//! A tag is a name with preset limits, vibration bands and a friction
//! coefficient. Its presets apply live: editing a tag changes every payload
//! carrying it, unless that payload pins its own number. None are seeded — the
//! numbers are site knowledge the product cannot supply.

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::prelude::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use super::drive_limits::checked_declared;
use super::empty_object;
use crate::app::AppState;
use crate::error::{ApiError, ApiResult};
use crate::message_codes as codes;
use crate::page::{
    ListSpec, PageParams, Paged, expected_updated_at, fetch_page, json_with_etag, stale_or_missing,
};

const SPEC: ListSpec = ListSpec {
    // `payload_tag_rows` = `payload_tags` + `payload_count`; writes go to the
    // table.
    table: "payload_tag_rows",
    sortable: &["name", "payload_count", "created_at", "updated_at"],
    filter_exact: &[],
    filter_like: &["name"],
};

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct PayloadTag {
    pub id: Uuid,
    pub name: String,
    /// Preset limits and vibration bands: a motion-kernel `Declared`,
    /// `{ limits, bands }`.
    #[schema(value_type = Object)]
    pub drive_limits: Value,
    /// Static friction between the load and the deck; `None` = not entered.
    pub friction: Option<f64>,
    /// Payloads carrying the tag — non-zero refuses the delete (409).
    pub payload_count: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertPayloadTag {
    pub name: String,
    /// Omitted = no presets.
    #[serde(default = "empty_object")]
    #[schema(value_type = Object)]
    pub drive_limits: Value,
    #[serde(default)]
    pub friction: Option<f64>,
}

/// `/payload-tags` CRUD routes.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/payload-tags", get(list).post(create))
        .route(
            "/payload-tags/{id}",
            get(get_one).put(update).delete(delete),
        )
}

/// The body as it is stored: a trimmed name and checked presets.
fn checked(body: &UpsertPayloadTag) -> ApiResult<(String, Value)> {
    let name = body.name.trim();
    if name.is_empty() {
        return Err(ApiError::Validation("name must not be blank".to_owned()));
    }
    if body.friction.is_some_and(|f| !(f.is_finite() && f > 0.0)) {
        return Err(ApiError::Validation(
            "friction must be a number above zero".to_owned(),
        ));
    }
    Ok((
        name.to_owned(),
        checked_declared(&body.drive_limits, "drive_limits")?,
    ))
}

async fn list(
    State(state): State<AppState>,
    Query(raw): Query<HashMap<String, String>>,
) -> ApiResult<Json<Paged<PayloadTag>>> {
    let params = PageParams::from_query(&raw)?;
    Ok(Json(fetch_page(&state.pool, &SPEC, &params, None).await?))
}

async fn fetch_row(state: &AppState, id: Uuid) -> ApiResult<Option<PayloadTag>> {
    Ok(
        sqlx::query_as::<_, PayloadTag>("SELECT * FROM payload_tag_rows WHERE id = $1")
            .bind(id)
            .fetch_optional(&state.pool)
            .await?,
    )
}

async fn get_one(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Response> {
    let row = fetch_row(&state, id).await?.ok_or(ApiError::NotFound)?;
    Ok(json_with_etag(row.updated_at, row))
}

async fn create(
    State(state): State<AppState>,
    Json(body): Json<UpsertPayloadTag>,
) -> ApiResult<(StatusCode, Json<PayloadTag>)> {
    let (name, drive_limits) = checked(&body)?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO payload_tags (name, drive_limits, friction)
         VALUES ($1, $2, $3)
         RETURNING id",
    )
    .bind(&name)
    .bind(&drive_limits)
    .bind(body.friction)
    .fetch_one(&state.pool)
    .await?;
    let row = fetch_row(&state, id).await?.ok_or(ApiError::NotFound)?;
    Ok((StatusCode::CREATED, Json(row)))
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(body): Json<UpsertPayloadTag>,
) -> ApiResult<Response> {
    let expected = expected_updated_at(&headers)?;
    let (name, drive_limits) = checked(&body)?;
    let updated: Option<Uuid> = sqlx::query_scalar(
        "UPDATE payload_tags SET
            name = $2, drive_limits = $3, friction = $4, updated_at = now()
         WHERE id = $1 AND ($5::timestamptz IS NULL OR updated_at = $5)
         RETURNING id",
    )
    .bind(id)
    .bind(&name)
    .bind(&drive_limits)
    .bind(body.friction)
    .bind(expected)
    .fetch_optional(&state.pool)
    .await?;
    if updated.is_none() {
        return Err(stale_or_missing(&state.pool, SPEC.table, id).await);
    }
    // Presets apply live: the payloads carrying the tag change with it. A tag
    // is created carrying nothing and deleted only once nothing carries it, so
    // only an edit reaches a fleet.
    crate::fleet_client::resync_running_solutions(
        &state.pool,
        crate::fleet_client::Scope::Payloads,
    )
    .await;
    let row = fetch_row(&state, id).await?.ok_or(ApiError::NotFound)?;
    Ok(json_with_etag(row.updated_at, row))
}

async fn delete(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> ApiResult<StatusCode> {
    let expected = expected_updated_at(&headers)?;
    let current = fetch_row(&state, id).await?.ok_or(ApiError::NotFound)?;
    // In use = 409 naming the count, not the foreign key's generic 422.
    if current.payload_count > 0 {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::PAYLOAD_TAG_IN_USE,
            [("count", current.payload_count.to_string())],
            format!(
                "payload tag is carried by {} payload(s)",
                current.payload_count
            ),
        ));
    }
    let result = sqlx::query(
        "DELETE FROM payload_tags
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
