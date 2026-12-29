//! `payloads` — payload type master data (`data_model.md` §2.7).

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use probe_fleet_interface::policy::{LadenCancel, OnMismatch};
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
    ExactKind, ListSpec, PageParams, Paged, expected_updated_at, fetch_page, json_with_etag,
    stale_or_missing,
};

/// Fields whose existing values are offered as suggestions
/// (`GET /payloads/field-values/{field}`) — site vocabulary the operator types
/// once and picks afterwards. `handling` and `label_rule` are not here: they
/// are closed vocabularies (ADR-074).
const SUGGESTED_FIELDS: &[&str] = &["material"];

/// How a payload type is carried (ADR-074). Closed, like
/// `TargetDeviceType`: the wire value is the code, the client renders the label.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum HandlingKind {
    StandardSingle,
    StandardStacked,
    ForkStacked,
}

impl HandlingKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::StandardSingle => "standard_single",
            Self::StandardStacked => "standard_stacked",
            Self::ForkStacked => "fork_stacked",
        }
    }
}

/// How a payload type is identified on site (ADR-074).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LabelRuleKind {
    Qr,
    Barcode,
    Rfid,
    Nfc,
    None,
}

impl LabelRuleKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Qr => "qr",
            Self::Barcode => "barcode",
            Self::Rfid => "rfid",
            Self::Nfc => "nfc",
            Self::None => "none",
        }
    }
}

const SPEC: ListSpec = ListSpec {
    // `payload_rows` = `payloads` + `instance_count` + `solution_count`; writes
    // go to the table.
    table: "payload_rows",
    sortable: &[
        "name",
        "material",
        "instance_count",
        "created_at",
        "updated_at",
    ],
    filter_exact: &[
        ("instance_tracking", ExactKind::Bool),
        ("material", ExactKind::Text),
        ("is_system", ExactKind::Bool),
    ],
    filter_like: &["name"],
};

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct Payload {
    pub id: Uuid,
    pub name: String,
    pub weight_kg: Option<f64>,
    pub volume_m3: Option<f64>,
    pub material: Option<String>,
    pub handling_notes: Option<String>,
    /// Outer size, mm. Stored apart from `volume_m3`, which stays as the coarse
    /// figure older rows carry.
    pub length_mm: Option<i32>,
    pub width_mm: Option<i32>,
    pub height_mm: Option<i32>,
    /// Centre of gravity above the payload's base, mm; `None` = half its height.
    pub cog_height_mm: Option<i32>,
    /// Limits and vibration bands a person pinned on this payload: a
    /// motion-kernel `Declared`, `{ limits, bands }`. They stand above its tags.
    /// See ADR-099.
    #[schema(value_type = Object)]
    pub drive_limits: Value,
    /// The site-made tags it carries (`payload_tags`).
    pub tag_ids: Vec<Uuid>,
    /// Handling code (`HandlingKind` · ADR-074), or none recorded.
    pub handling: Option<String>,
    /// Identification code (`LabelRuleKind` · ADR-074), or none recorded.
    pub label_rule: Option<String>,
    pub instance_tracking: bool,
    /// Maximum time (seconds) this payload type may stay exposed before its
    /// order is judged overdue. `None` = no limit. The fleet reads it from the
    /// payload catalog of the solutions that declare the type.
    pub max_exposure_secs: Option<i32>,
    /// What the fleet does when the upstream withdraws an order while a payload of
    /// this type is, or may be, aboard a robot. `null` = as the solution policy's
    /// `payload_hold.on_cancel` says. See ADR-035.
    #[schema(value_type = Option<LadenCancel>)]
    pub on_cancel: Option<String>,
    /// What the fleet does with a payload of this type read to be another than the one
    /// its order names. `null` = as the solution policy's `payload_hold.on_mismatch` says.
    /// Read only of a type that is tracked by instance with a way to read it. See ADR-115.
    #[schema(value_type = Option<OnMismatch>)]
    pub on_mismatch: Option<String>,
    /// Whether a payload of this type whose identifier nobody could read is carried to
    /// where its order says all the same, and told to be unread. `false` = the robot waits
    /// with it until a person says which it is. See ADR-115.
    pub carry_unread: bool,
    /// Seeded generic payload type (ADR-069): undeletable, never the target of a
    /// swap from a real type. Two are seeded — one instance-tracked, one not.
    pub is_system: bool,
    /// Payload instances of this type — non-zero refuses the delete (409).
    pub instance_count: i64,
    /// Solutions declaring this type (`solutions.payload_ids`) — JSON, no
    /// FK, so this count is what keeps a declaration from dangling (409).
    pub solution_count: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertPayload {
    pub name: String,
    pub weight_kg: Option<f64>,
    pub volume_m3: Option<f64>,
    pub material: Option<String>,
    pub handling_notes: Option<String>,
    #[serde(default)]
    pub length_mm: Option<i32>,
    #[serde(default)]
    pub width_mm: Option<i32>,
    #[serde(default)]
    pub height_mm: Option<i32>,
    /// mm, positive and no higher than `height_mm`.
    #[serde(default)]
    pub cog_height_mm: Option<i32>,
    /// Omitted = nothing pinned.
    #[serde(default = "empty_object")]
    #[schema(value_type = Object)]
    pub drive_limits: Value,
    /// Omitted = no tags.
    #[serde(default)]
    pub tag_ids: Vec<Uuid>,
    #[serde(default)]
    pub handling: Option<HandlingKind>,
    #[serde(default)]
    pub label_rule: Option<LabelRuleKind>,
    #[serde(default)]
    pub instance_tracking: bool,
    /// Maximum exposure time (seconds), or `None`/omitted for no limit.
    #[serde(default)]
    pub max_exposure_secs: Option<i32>,
    /// What the fleet does when the upstream withdraws an order while a payload of
    /// this type is, or may be, aboard a robot: stands above the solution policy's
    /// `payload_hold.on_cancel`. `null` or omitted = by that policy.
    #[serde(default)]
    pub on_cancel: Option<LadenCancel>,
    /// What the fleet does with a payload of this type read to be another than the one
    /// its order names: stands above the solution policy's `payload_hold.on_mismatch`.
    /// `null` or omitted = by that policy.
    #[serde(default)]
    pub on_mismatch: Option<OnMismatch>,
    /// Whether a payload of this type whose identifier nobody could read is carried on all
    /// the same. Omitted = it is not.
    #[serde(default)]
    pub carry_unread: bool,
}

/// `/payloads` CRUD routes.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/payloads", get(list).post(create))
        // Before `/payloads/{id}` so the literal segment is not read as an id.
        .route("/payloads/field-values/{field}", get(field_values))
        .route("/payloads/{id}", get(get_one).put(update).delete(delete))
}

/// Positive-or-absent dimensions; the CHECK constraints say the same, but a
/// 422 with the field name beats a 500 from the database. Returns the pinned
/// limits as they are stored.
fn validate(body: &UpsertPayload) -> ApiResult<Value> {
    for (name, value) in [
        ("length_mm", body.length_mm),
        ("width_mm", body.width_mm),
        ("height_mm", body.height_mm),
        ("cog_height_mm", body.cog_height_mm),
    ] {
        if value.is_some_and(|v| v <= 0) {
            return Err(ApiError::Validation(format!("{name} must be positive")));
        }
    }
    if let (Some(cog), Some(height)) = (body.cog_height_mm, body.height_mm)
        && cog > height
    {
        return Err(ApiError::coded(
            StatusCode::UNPROCESSABLE_ENTITY,
            codes::PAYLOAD_COG_ABOVE_HEIGHT,
            [("cog", cog.to_string()), ("height", height.to_string())],
            format!("cog_height_mm {cog} is above the payload's height {height}"),
        ));
    }
    checked_declared(&body.drive_limits, "drive_limits")
}

/// Points the payload at exactly `tag_ids`, refusing ids that name no tag.
async fn set_tags(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    payload_id: Uuid,
    tag_ids: &[Uuid],
) -> ApiResult<()> {
    let mut wanted = tag_ids.to_vec();
    wanted.sort_unstable();
    wanted.dedup();
    let found: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM payload_tags WHERE id = ANY($1)")
        .bind(&wanted)
        .fetch_all(&mut **tx)
        .await?;
    let missing: Vec<String> = wanted
        .iter()
        .filter(|id| !found.contains(id))
        .map(Uuid::to_string)
        .collect();
    if !missing.is_empty() {
        return Err(ApiError::coded(
            StatusCode::UNPROCESSABLE_ENTITY,
            codes::PAYLOAD_TAGS_MISSING,
            [],
            format!(
                "tag_ids name tags that do not exist: {}",
                missing.join(", ")
            ),
        ));
    }
    sqlx::query("DELETE FROM payload_tag_links WHERE payload_id = $1")
        .bind(payload_id)
        .execute(&mut **tx)
        .await?;
    sqlx::query(
        "INSERT INTO payload_tag_links (payload_id, tag_id)
         SELECT $1, unnest($2::uuid[])",
    )
    .bind(payload_id)
    .bind(&wanted)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// `GET /payloads/field-values/{field}` — distinct existing values of a
/// suggested field, sorted; 404 for a field that is not suggested.
async fn field_values(
    State(state): State<AppState>,
    Path(field): Path<String>,
) -> ApiResult<Json<Vec<String>>> {
    if !SUGGESTED_FIELDS.contains(&field.as_str()) {
        return Err(ApiError::NotFound);
    }
    // `field` is whitelisted above, so interpolating the identifier is safe.
    let values: Vec<String> = sqlx::query_scalar(&format!(
        "SELECT DISTINCT {field} FROM payloads WHERE {field} IS NOT NULL ORDER BY {field}"
    ))
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(values))
}

async fn list(
    State(state): State<AppState>,
    Query(raw): Query<HashMap<String, String>>,
) -> ApiResult<Json<Paged<Payload>>> {
    let params = PageParams::from_query(&raw)?;
    Ok(Json(fetch_page(&state.pool, &SPEC, &params, None).await?))
}

async fn fetch_row(state: &AppState, id: Uuid) -> ApiResult<Option<Payload>> {
    Ok(
        sqlx::query_as::<_, Payload>("SELECT * FROM payload_rows WHERE id = $1")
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
    Json(body): Json<UpsertPayload>,
) -> ApiResult<(StatusCode, Json<Payload>)> {
    let drive_limits = validate(&body)?;
    let mut tx = state.pool.begin().await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO payloads
            (name, weight_kg, volume_m3, material, handling_notes, instance_tracking,
             max_exposure_secs, length_mm, width_mm, height_mm, handling, label_rule,
             cog_height_mm, drive_limits, on_cancel, on_mismatch, carry_unread)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17)
         RETURNING id",
    )
    .bind(&body.name)
    .bind(body.weight_kg)
    .bind(body.volume_m3)
    .bind(&body.material)
    .bind(&body.handling_notes)
    .bind(body.instance_tracking)
    .bind(body.max_exposure_secs)
    .bind(body.length_mm)
    .bind(body.width_mm)
    .bind(body.height_mm)
    .bind(body.handling.map(HandlingKind::as_str))
    .bind(body.label_rule.map(LabelRuleKind::as_str))
    .bind(body.cog_height_mm)
    .bind(&drive_limits)
    .bind(body.on_cancel.map(LadenCancel::as_str))
    .bind(body.on_mismatch.map(OnMismatch::as_str))
    .bind(body.carry_unread)
    .fetch_one(&mut *tx)
    .await?;
    set_tags(&mut tx, id, &body.tag_ids).await?;
    tx.commit().await?;
    crate::fleet_client::resync_running_solutions(
        &state.pool,
        crate::fleet_client::Scope::Payloads,
    )
    .await;
    let row = fetch_row(&state, id).await?.ok_or(ApiError::NotFound)?;
    Ok((StatusCode::CREATED, Json(row)))
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(body): Json<UpsertPayload>,
) -> ApiResult<Response> {
    let expected = expected_updated_at(&headers)?;
    let drive_limits = validate(&body)?;
    let mut tx = state.pool.begin().await?;
    // Orders and the fleet name a payload type by its name, so a type a live
    // solution declares keeps it: a new version of the solution declares a new
    // type instead. See ADR-086.
    let live: Option<String> = sqlx::query_scalar(
        "SELECT s.name FROM payloads p
           JOIN solutions s ON s.lifecycle = 'live' AND s.payload_ids ? p.id::text
          WHERE p.id = $1 AND p.name <> $2
          ORDER BY s.name LIMIT 1",
    )
    .bind(id)
    .bind(&body.name)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(solution) = live {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::PAYLOAD_NAME_HELD_BY_LIVE,
            [("solution", solution.clone())],
            format!(
                "payload type is declared by the live solution {solution}: orders name it, so it \
                 keeps its name — declare a new payload type in a new version of the solution"
            ),
        ));
    }
    let updated: Option<Uuid> = sqlx::query_scalar(
        "UPDATE payloads SET
            name = $2, weight_kg = $3, volume_m3 = $4, material = $5,
            handling_notes = $6, instance_tracking = $7, max_exposure_secs = $8,
            length_mm = $10, width_mm = $11, height_mm = $12, handling = $13, label_rule = $14,
            cog_height_mm = $15, drive_limits = $16, on_cancel = $17,
            on_mismatch = $18, carry_unread = $19,
            updated_at = now()
         WHERE id = $1 AND ($9::timestamptz IS NULL OR updated_at = $9)
         RETURNING id",
    )
    .bind(id)
    .bind(&body.name)
    .bind(body.weight_kg)
    .bind(body.volume_m3)
    .bind(&body.material)
    .bind(&body.handling_notes)
    .bind(body.instance_tracking)
    .bind(body.max_exposure_secs)
    .bind(expected)
    .bind(body.length_mm)
    .bind(body.width_mm)
    .bind(body.height_mm)
    .bind(body.handling.map(HandlingKind::as_str))
    .bind(body.label_rule.map(LabelRuleKind::as_str))
    .bind(body.cog_height_mm)
    .bind(&drive_limits)
    .bind(body.on_cancel.map(LadenCancel::as_str))
    .bind(body.on_mismatch.map(OnMismatch::as_str))
    .bind(body.carry_unread)
    .fetch_optional(&mut *tx)
    .await?;
    if updated.is_none() {
        return Err(stale_or_missing(&state.pool, SPEC.table, id).await);
    }
    set_tags(&mut tx, id, &body.tag_ids).await?;
    tx.commit().await?;
    crate::fleet_client::resync_running_solutions(
        &state.pool,
        crate::fleet_client::Scope::Payloads,
    )
    .await;
    // Robot models' slots, pair overrides and job templates name the payload; a
    // rename moves them.
    crate::fleet_client::resync_running_solutions(&state.pool, crate::fleet_client::Scope::Robots)
        .await;
    crate::fleet_client::resync_running_solutions(
        &state.pool,
        crate::fleet_client::Scope::JobTemplates,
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
    // A generic system type is the seed itself (ADR-069) — it stays.
    if current.is_system {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::PAYLOAD_SYSTEM_UNDELETABLE,
            [],
            "a generic system payload type cannot be deleted",
        ));
    }
    // In use = 409 naming the count, not the foreign key's generic 422.
    if current.instance_count > 0 {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::PAYLOAD_IN_USE_BY_UNITS,
            [("count", current.instance_count.to_string())],
            format!(
                "payload type is used by {} payload instance(s)",
                current.instance_count
            ),
        ));
    }
    if current.solution_count > 0 {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::PAYLOAD_DECLARED_BY_SOLUTIONS,
            [("count", current.solution_count.to_string())],
            format!(
                "payload type is declared by {} solution(s)",
                current.solution_count
            ),
        ));
    }
    let result = sqlx::query(
        "DELETE FROM payloads
         WHERE id = $1 AND ($2::timestamptz IS NULL OR updated_at = $2)",
    )
    .bind(id)
    .bind(expected)
    .execute(&state.pool)
    .await?;
    if result.rows_affected() == 0 {
        return Err(stale_or_missing(&state.pool, SPEC.table, id).await);
    }
    crate::fleet_client::resync_running_solutions(
        &state.pool,
        crate::fleet_client::Scope::Payloads,
    )
    .await;
    // Its pair overrides went with it, and slots no longer accept it.
    crate::fleet_client::resync_running_solutions(&state.pool, crate::fleet_client::Scope::Robots)
        .await;
    Ok(StatusCode::NO_CONTENT)
}
