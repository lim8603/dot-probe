//! `payload_instances` — tracked payload units (`data_model.md` §2.8).
//!
//! Instances are meaningful only for payload types with `instance_tracking = true`.
//!
//! How often a unit was used and where it is are kept up from what the fleets tell of it
//! ([`crate::payload_moves`]). An edit of the registration leaves both alone; a person who
//! moved a unit by hand or finds the count wrong corrects them through
//! `PUT /payload-instances/{id}/tracking`, which is audited. See ADR-115.

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::prelude::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::{AuthUser, ClientIp};
use crate::error::{ApiError, ApiResult};
use crate::message_codes as codes;
use crate::page::{
    ExactKind, ListSpec, PageParams, Paged, expected_updated_at, fetch_page, json_with_etag,
    stale_or_missing,
};
use crate::payload_moves::PLACE_KINDS;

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
    /// How often it was used: one for each time a robot carried it and put it down.
    pub usage_count: i32,
    pub max_usage: Option<i32>,
    /// `usage_count` has come to `max_usage`. It tells and stops nothing: orders still
    /// move the unit. Always `false` without a `max_usage`.
    pub max_usage_reached: bool,
    /// What `place_id` names: `port`, `node`, `robot` or `unknown`.
    pub place_kind: String,
    /// Where it is: the id of the port, node or robot instance. For `unknown`, the words a
    /// person gave for a place the site does not have, or `null`.
    pub place_id: Option<String>,
    /// The solution whose site the place belongs to.
    pub place_solution_id: Option<Uuid>,
    /// A zone recorded before places were kept as `place_kind` and `place_id`. Nothing
    /// writes it any more.
    pub last_known_zone_id: Option<String>,
    /// The robot that carried it last.
    pub last_robot_id: Option<Uuid>,
    /// When it came to be at its place, as far as is known.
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
    /// The unit's identifier as its label or tag reads. Blanks and control characters around
    /// it are not kept: robots read the label without them.
    pub serial_number: String,
    #[serde(default = "default_active")]
    pub state: String,
    /// The uses the unit had before it is registered; 0 to 1,000,000,000. An update takes the field
    /// and does not store it: `PUT /payload-instances/{id}/tracking` corrects the count.
    #[serde(default)]
    pub usage_count: i32,
    pub max_usage: Option<i32>,
    /// Taken for older clients and never stored, as the two fields after it: where a unit is
    /// follows from what the fleets tell and from `PUT /payload-instances/{id}/tracking`.
    pub last_known_zone_id: Option<String>,
    /// Taken and never stored.
    pub last_robot_id: Option<Uuid>,
    /// Taken and never stored.
    pub last_tracked_at: Option<DateTime<Utc>>,
    /// Organization label; `null` clears it.
    pub organization_id: Option<Uuid>,
}

/// `PUT /payload-instances/{id}/tracking` body: what a person corrects, each part by
/// itself. One of the two is required, each with what the person read of it before: the
/// fleets change both with no change of `updated_at`, so an `If-Match` does not tell of it.
#[derive(Debug, Deserialize, ToSchema)]
pub struct CorrectPayloadTracking {
    /// Where the unit is now. A fleet's line from before the correction that comes later does
    /// not change it; the next move does.
    pub place: Option<PayloadPlace>,
    /// The unit's `last_tracked_at` as it was read, unchanged to its last digit, `null` where it
    /// had none. Required with `place`.
    #[serde(default, deserialize_with = "present_time")]
    #[schema(value_type = Option<DateTime<Utc>>)]
    pub seen_last_tracked_at: Option<Option<DateTime<Utc>>>,
    /// How often the unit was used in all; 0 to 1,000,000,000. Uses the fleets tell from here on
    /// are added to it, one that happened before and is told later among them.
    pub usage_count: Option<i32>,
    /// The unit's `usage_count` as it was read. Required with `usage_count`.
    pub seen_usage_count: Option<i32>,
}

/// Tells an explicit `null` (`Some(None)`) from an absent key (`None`, via `default`).
// The three states (absent, null, value) are the contract; serde has no other shape
// for them.
#[allow(clippy::option_option)]
fn present_time<'de, D>(deserializer: D) -> Result<Option<Option<DateTime<Utc>>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Option::<DateTime<Utc>>::deserialize(deserializer).map(Some)
}

/// Where a unit is, by what a fleet knows places as.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, ToSchema)]
pub struct PayloadPlace {
    /// `port`, `node`, `robot` or `unknown`.
    pub kind: String,
    /// The id of the port, node or robot instance; required for those three. A robot has to be
    /// registered; a port or node is taken as it is given, as a layout may change. For
    /// `unknown`, words for the place if there are any.
    pub id: Option<String>,
    /// The solution whose site the port or node belongs to, one there is; required for those
    /// two.
    pub solution_id: Option<Uuid>,
}

impl PayloadPlace {
    /// The place with its blanks off, where it names one.
    fn checked(self) -> ApiResult<Self> {
        let invalid = |why: &str| Err(ApiError::Validation(why.to_owned()));
        let id = self.id.map(|id| id.trim().to_owned());
        let id = id.filter(|id| !id.is_empty());
        let kind = self.kind.as_str();
        if !PLACE_KINDS.contains(&kind) {
            return invalid("place.kind is port, node, robot or unknown");
        }
        if kind != "unknown" && id.is_none() {
            return invalid("place.id is required for a port, node or robot");
        }
        if matches!(kind, "port" | "node") && self.solution_id.is_none() {
            return invalid("place.solution_id is required for a port or node");
        }
        if kind == "robot" && id.as_deref().is_some_and(|id| Uuid::parse_str(id).is_err()) {
            return invalid("place.id of a robot is the id of a robot instance");
        }
        Ok(Self { id, ..self })
    }

    /// The robot it is on.
    fn robot(&self) -> Option<Uuid> {
        let id = self.id.as_deref().filter(|_| self.kind == "robot")?;
        Uuid::parse_str(id).ok()
    }

    /// Refuses a solution or a robot there is none of (422).
    async fn require_known(&self, conn: &mut sqlx::PgConnection) -> ApiResult<()> {
        let (solution, robot): (bool, bool) = sqlx::query_as(
            "SELECT $1::uuid IS NULL OR EXISTS (SELECT 1 FROM solutions WHERE id = $1),
                    $2::uuid IS NULL OR EXISTS (SELECT 1 FROM robot_instances WHERE id = $2)",
        )
        .bind(self.solution_id)
        .bind(self.robot())
        .fetch_one(conn)
        .await?;
        let unknown = |what: &str| Err(ApiError::Validation(format!("unknown {what}")));
        match (solution, robot) {
            (false, _) => unknown("place.solution_id"),
            (_, false) => unknown("place.id: no such robot instance"),
            _ => Ok(()),
        }
    }
}

/// The highest number of uses a person may enter: far past any unit's, and far enough below
/// what the column holds for the uses the fleets add.
const MAX_USES: i32 = 1_000_000_000;

/// Refuses a number of uses below zero or past [`MAX_USES`] (422).
fn check_uses(count: i32) -> ApiResult<()> {
    if (0..=MAX_USES).contains(&count) {
        return Ok(());
    }
    Err(ApiError::Validation(format!(
        "usage_count is 0 to {MAX_USES}"
    )))
}

/// `raw` as a robot's reading of the unit's label names it: what the fleets tell of a unit
/// is found by this.
///
/// # Errors
/// 422 for one no label can say.
fn checked_serial(raw: &str) -> ApiResult<&str> {
    let id = probe_fleet_interface::payload_identifier(raw);
    id.ok().flatten().ok_or_else(|| {
        ApiError::Validation(format!(
            "serial_number is 1 to {} characters with no control character",
            probe_fleet_interface::MAX_PAYLOAD_ID_CHARS
        ))
    })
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
        .route("/payload-instances/{id}/tracking", put(correct_tracking))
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

/// `PUT /payload-instances/{id}/tracking` — a person corrects where the unit is, how often
/// it was used, or both, and the audit trail keeps who did and what stood before. 422 for a
/// body that corrects nothing or does not say what the person read, a place that names none, a
/// solution or robot there is none of, and a count out of range. 409 where a fleet has told
/// more of what is corrected since the person read it: written over, that would be lost.
///
/// The place is as of now, so it stands against any line of a fleet from before.
async fn correct_tracking(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    user: AuthUser,
    ClientIp(ip): ClientIp,
    Json(body): Json<CorrectPayloadTracking>,
) -> ApiResult<Response> {
    let expected = expected_updated_at(&headers)?;
    let place = body.place.map(PayloadPlace::checked).transpose()?;
    if let Some(count) = body.usage_count {
        check_uses(count)?;
    }
    if place.is_none() && body.usage_count.is_none() {
        return Err(ApiError::Validation(
            "place or usage_count is required".to_owned(),
        ));
    }
    if place.is_some() && body.seen_last_tracked_at.is_none() {
        return Err(ApiError::Validation(
            "seen_last_tracked_at is required with place, null where the unit has none".to_owned(),
        ));
    }
    if body.usage_count.is_some() && body.seen_usage_count.is_none() {
        return Err(ApiError::Validation(
            "seen_usage_count is required with usage_count".to_owned(),
        ));
    }
    let mut tx = state.pool.begin().await?;
    if let Some(place) = &place {
        place.require_known(&mut tx).await?;
    }
    let before = sqlx::query_as::<_, PayloadInstance>(
        "SELECT * FROM payload_instances WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(ApiError::NotFound)?;
    if expected.is_some_and(|at| at != before.updated_at) {
        return Err(ApiError::PreconditionFailed);
    }
    let moved = place.is_some() && body.seen_last_tracked_at != Some(before.last_tracked_at);
    let counted = body.usage_count.is_some() && body.seen_usage_count != Some(before.usage_count);
    if moved || counted {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::PAYLOAD_INSTANCE_TRACKING_CHANGED,
            [],
            "a robot has moved the unit since it was read; read it again and correct that",
        ));
    }
    let mut changed = serde_json::Map::new();
    if let Some(count) = body.usage_count {
        let count = json!({ "from": before.usage_count, "to": count });
        changed.insert("usage_count".to_owned(), count);
    }
    if let Some(place) = &place {
        let stood = PayloadPlace {
            kind: before.place_kind,
            id: before.place_id,
            solution_id: before.place_solution_id,
        };
        changed.insert("place".to_owned(), json!({ "from": stood, "to": place }));
    }
    let row = sqlx::query_as::<_, PayloadInstance>(
        "UPDATE payload_instances
         SET usage_count = COALESCE($2, usage_count), updated_at = now()
         WHERE id = $1
         RETURNING *",
    )
    .bind(id)
    .bind(body.usage_count)
    .fetch_one(&mut *tx)
    .await?;
    let row = if let Some(place) = place {
        sqlx::query_as::<_, PayloadInstance>(
            "UPDATE payload_instances
             SET place_kind = $2, place_id = $3, place_solution_id = $4,
                 last_robot_id = COALESCE($5, last_robot_id), last_tracked_at = now()
             WHERE id = $1
             RETURNING *",
        )
        .bind(id)
        .bind(&place.kind)
        .bind(&place.id)
        .bind(place.solution_id)
        .bind(place.robot())
        .fetch_one(&mut *tx)
        .await?
    } else {
        row
    };
    super::audit::record(
        &mut *tx,
        user.user_id,
        "payload_instance.tracking",
        "payload_instance",
        id,
        Value::Object(changed),
        ip.as_deref(),
    )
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
    let serials = serials
        .iter()
        .map(|serial| checked_serial(serial).map(str::to_owned))
        .collect::<ApiResult<Vec<String>>>()?;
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
    check_uses(body.usage_count)?;
    let serial = checked_serial(&body.serial_number)?;
    let mut conn = state.pool.acquire().await?;
    require_tracked(&mut conn, body.payload_id).await?;
    let row = sqlx::query_as::<_, PayloadInstance>(
        "INSERT INTO payload_instances
            (payload_id, serial_number, state, usage_count, max_usage, organization_id)
         VALUES ($1, $2, $3, $4, $5, $6)
         RETURNING *",
    )
    .bind(body.payload_id)
    .bind(serial)
    .bind(&body.state)
    .bind(body.usage_count)
    .bind(body.max_usage)
    .bind(body.organization_id)
    .fetch_one(&mut *conn)
    .await?;
    Ok((StatusCode::CREATED, Json(row)))
}

/// Saves the registration of a unit. The count, the place, the robot and the time a client
/// sends back as it read them are not stored: the fleets may have told more since.
async fn update(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(body): Json<UpsertPayloadInstance>,
) -> ApiResult<Response> {
    let expected = expected_updated_at(&headers)?;
    let serial = checked_serial(&body.serial_number)?;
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
            payload_id = $2, serial_number = $3, state = $4, max_usage = $5,
            organization_id = $7, updated_at = now()
         WHERE id = $1 AND ($6::timestamptz IS NULL OR updated_at = $6)
         RETURNING *",
    )
    .bind(id)
    .bind(body.payload_id)
    .bind(serial)
    .bind(&body.state)
    .bind(body.max_usage)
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
