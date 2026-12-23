//! `payload_instances` — tracked payload units (`data_model.md` §2.8).
//!
//! Instances are meaningful only for payload types with `instance_tracking = true`.
//! `usage_count` and the `last_*` fields are written through this API only;
//! no task-completion path advances them.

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

use crate::app::AppState;
use crate::auth::AuthUser;
use crate::error::{ApiError, ApiResult};
use crate::message_codes as codes;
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
    /// Organization label (ADR-030). Instances carry it, payload types do not.
    pub organization_id: Option<Uuid>,
    /// `{ id, name, at, by }` of the payload type this unit pointed at before
    /// its last type swap (ADR-069, `PUT /payload-instances/{id}/type`);
    /// `None` = never.
    #[schema(value_type = Option<Object>)]
    pub type_swapped_from: Option<Value>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// `PUT /payload-instances/{id}/type` body.
#[derive(Debug, Deserialize, ToSchema)]
pub struct SwapPayloadType {
    /// The payload type the unit points at from now on — instance-tracked,
    /// and not a generic type when the current one is real.
    pub payload_id: Uuid,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertPayloadInstance {
    /// An instance-tracked payload type. On update it must be the unit's current
    /// type; moving a unit to another type is `PUT /payload-instances/{id}/type`.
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
        .route("/payload-instances/{id}/type", put(swap_type))
}

/// What a swap reads off a payload type.
#[derive(Debug, FromRow)]
struct TypeFacts {
    name: String,
    instance_tracking: bool,
    is_system: bool,
}

async fn type_facts(conn: &mut sqlx::PgConnection, id: Uuid) -> ApiResult<Option<TypeFacts>> {
    Ok(sqlx::query_as::<_, TypeFacts>(
        "SELECT name, instance_tracking, is_system FROM payloads WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(conn)
    .await?)
}

/// Refuses a payload type that cannot have units: unknown, or run by type only
/// (`instance_tracking = false`). Both answer 422.
async fn require_tracked(conn: &mut sqlx::PgConnection, payload_id: Uuid) -> ApiResult<()> {
    match type_facts(conn, payload_id).await? {
        None => Err(ApiError::Validation("unknown payload_id".to_owned())),
        Some(facts) if !facts.instance_tracking => Err(ApiError::coded(
            StatusCode::UNPROCESSABLE_ENTITY,
            codes::PAYLOAD_INSTANCE_TYPE_NOT_TRACKED,
            [],
            "this payload type is not instance-tracked — enable instance_tracking on the \
             type before registering carriers",
        )),
        Some(_) => Ok(()),
    }
}

/// `PUT /payload-instances/{id}/type` — type swap (ADR-069): the unit keeps
/// its serial, state and usage history and points at another payload type.
/// Refused (409) when the target is not instance-tracked (a unit of it could
/// not exist), when a real unit would go back to a generic type, or when the
/// body names the type it already has; 422 for an unknown `payload_id`.
/// Dimensions and handling are not compared with the old type; the promotion
/// gate checks handling coverage.
async fn swap_type(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    user: AuthUser,
    Json(body): Json<SwapPayloadType>,
) -> ApiResult<Response> {
    let expected = expected_updated_at(&headers)?;
    let mut tx = state.pool.begin().await?;
    let current: Option<(Uuid, DateTime<Utc>)> = sqlx::query_as(
        "SELECT payload_id, updated_at FROM payload_instances WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((old_type, updated_at)) = current else {
        return Err(ApiError::NotFound);
    };
    // The row is locked above, so a token that does not match is stale, not missing.
    if expected.is_some_and(|at| at != updated_at) {
        return Err(ApiError::PreconditionFailed);
    }
    if body.payload_id == old_type {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::PAYLOAD_INSTANCE_ALREADY_THIS_TYPE,
            [],
            "the unit already points at this payload type",
        ));
    }
    let from = type_facts(&mut tx, old_type)
        .await?
        .ok_or(ApiError::NotFound)?;
    let to = type_facts(&mut tx, body.payload_id)
        .await?
        .ok_or_else(|| ApiError::Validation("unknown payload_id".to_owned()))?;
    if !to.instance_tracking {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::PAYLOAD_INSTANCE_TARGET_NOT_TRACKED,
            [("name", to.name.clone())],
            format!(
                "`{}` is not instance-tracked — a tracked unit cannot point at it; enable \
                 instance_tracking on the type first",
                to.name
            ),
        ));
    }
    super::refuse_real_to_generic(
        from.is_system,
        to.is_system,
        codes::PAYLOAD_INSTANCE_REAL_TO_GENERIC,
        "payload type",
    )?;
    let row = sqlx::query_as::<_, PayloadInstance>(
        "UPDATE payload_instances
         SET payload_id = $2, type_swapped_from = $3, updated_at = now()
         WHERE id = $1
         RETURNING *",
    )
    .bind(id)
    .bind(body.payload_id)
    .bind(super::type_swap_record(old_type, &from.name, user.user_id))
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(json_with_etag(row.updated_at, row))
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
/// type. Only a type with `instance_tracking` has instances at all: a type run
/// "by type only" answers 422 here, not an empty success.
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
    require_tracked(&mut tx, body.payload_id).await?;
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
    let mut conn = state.pool.acquire().await?;
    require_tracked(&mut conn, body.payload_id).await?;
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
    .fetch_one(&mut *conn)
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
    let mut tx = state.pool.begin().await?;
    let current: Option<Uuid> =
        sqlx::query_scalar("SELECT payload_id FROM payload_instances WHERE id = $1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
    // The type changes only through the swap, which checks tracking and the
    // real-to-generic rule and records where the unit came from.
    if current.is_some_and(|payload_id| payload_id != body.payload_id) {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::PAYLOAD_INSTANCE_TYPE_CHANGES_BY_SWAP,
            [],
            "the payload type of a unit changes through PUT /payload-instances/{id}/type",
        ));
    }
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
    .fetch_optional(&mut *tx)
    .await?;
    tx.commit().await?;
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
