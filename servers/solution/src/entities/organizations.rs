//! `organizations`: organization master data, the directory of companies.
//!
//! One row answers to two roles: `organization_id` says who owns a thing and
//! `manufacturer_id` says who built it. The same company can be both, which is why
//! there is one table, and why the owner picker does not filter manufacturers out.
//! See ADR-030.
//!
//! It is **not** an isolation, permission or billing boundary. No query hides rows by
//! organization, and access control is entirely the user's role; the references
//! exist for filtering only.
//!
//! The owner goes on the site-side instance layer (ten tables, users and solutions
//! included), never on a vendor catalogue entry, so robots and payloads carry it on
//! their instances only. The manufacturer goes the other way, on the three catalogue
//! tables (robot models, equipment types, software packages).
//! `REFERENCING_TABLES` lists both.

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::prelude::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::app::AppState;
use crate::error::{ApiError, ApiResult};
use crate::message_codes as codes;
use crate::page::{
    ExactKind, ListSpec, PageParams, Paged, expected_updated_at, fetch_page, json_with_etag,
    stale_or_missing,
};

const SPEC: ListSpec = ListSpec {
    table: "organizations",
    sortable: &["name", "code", "state", "created_at", "updated_at"],
    filter_exact: &[("state", ExactKind::Text)],
    filter_like: &["name", "code"],
};

/// Every reference to an organization, as `(table, console label, column)`,
/// across **both of its roles**: `organization_id` says who owns it,
/// `manufacturer_id` says who built it. This list is the single source for both the
/// reference summary and the delete guard. A reference added in one place and not
/// the other would make the guard silently incomplete, which is the failure mode
/// that deletes data behind a "nothing references this" screen.
const REFERENCING_TABLES: [(&str, &str, &str); 13] = [
    // Owner (`organization_id`).
    ("users", "users", "organization_id"),
    ("maps", "maps", "organization_id"),
    ("robot_instances", "robot_instances", "organization_id"),
    ("payload_instances", "payload_instances", "organization_id"),
    ("equipments", "equipments", "organization_id"),
    (
        "work_instruction_packs",
        "work_instruction_packs",
        "organization_id",
    ),
    ("job_templates", "job_templates", "organization_id"),
    ("solutions", "solutions", "organization_id"),
    // Of the three software layers only the installed instance has an owner. This
    // row puts *"what runs in this organization"* on the statistics card, and refuses
    // deleting an organization that still has something running. See ADR-046.
    ("sw_instances", "sw_instances", "organization_id"),
    // A protocol is owned by the customer organization; the standard templates have
    // no owner. See ADR-063.
    ("protocols", "protocols", "organization_id"),
    // Manufacturer (`manufacturer_id`): the catalogue layer.
    //
    // The labels carry a `_manufacturer` suffix so the refusal dialog tells *"owns 3
    // equipment"* apart from *"built 12 equipment types"*.
    (
        "robot_models",
        "robot_models_manufacturer",
        "manufacturer_id",
    ),
    // The manufacturer sits on the equipment type (the reference), not on the unit;
    // a unit only has an owner. See ADR-062.
    (
        "equipment_types",
        "equipment_types_manufacturer",
        "manufacturer_id",
    ),
    ("sw_packages", "sw_packages_manufacturer", "manufacturer_id"),
];

/// The two states a label can be in. `Inactive` means "takes no *new*
/// references" — existing ones stay, because retiring a label must not rewrite
/// the history of what wore it.
pub(crate) const ORG_STATES: [&str; 2] = ["Active", "Inactive"];

/// An organization as the list and detail reads return it.
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct Organization {
    pub id: Uuid,
    pub name: String,
    pub code: Option<String>,
    /// Free-text site or building. Who to call lives on users.
    pub location: Option<String>,
    /// One line for the reader of the card.
    pub description: Option<String>,
    /// `Active` | `Inactive` — see `ORG_STATES`.
    pub state: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Body of `POST /organizations` and of `PUT /organizations/{id}`, which replaces
/// the whole row.
#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertOrganization {
    pub name: String,
    pub code: Option<String>,
    pub location: Option<String>,
    pub description: Option<String>,
    /// Omitted means `Active`, on update too; a label nobody asked to retire is
    /// live.
    pub state: Option<String>,
}

/// How many rows of each threaded entity carry this label.
///
/// Answered only for one organization at a time, never as a column on the list:
/// per-row counts would run thirteen aggregates for every row on the page.
#[derive(Debug, Serialize, ToSchema)]
pub struct OrganizationReferences {
    /// `(entity, count)` for all thirteen references — both roles, zeros included.
    /// A missing entry would read as "failed to count" rather than "none yet".
    pub counts: Vec<ReferenceCount>,
    /// Total across every entity; `0` means the label is safe to delete.
    pub total: i64,
}

/// One entity's reference count.
#[derive(Debug, Serialize, ToSchema)]
pub struct ReferenceCount {
    /// Entity key the console maps to a localized label.
    pub entity: String,
    /// Rows carrying this organization.
    pub count: i64,
}

/// `/organizations` routes: CRUD and the reference summary.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/organizations", get(list).post(create))
        .route(
            "/organizations/{id}",
            get(get_one).put(update).delete(delete),
        )
        .route("/organizations/{id}/references", get(references))
}

/// Reject a state outside [`ORG_STATES`] before it reaches the CHECK
/// constraint, so the caller gets the vocabulary instead of a constraint name.
fn validate_state(state: Option<&str>) -> ApiResult<String> {
    let Some(state) = state else {
        return Ok("Active".to_owned());
    };
    if ORG_STATES.contains(&state) {
        Ok(state.to_owned())
    } else {
        Err(ApiError::Validation(format!(
            "state must be one of {}",
            ORG_STATES.join(" / ")
        )))
    }
}

/// Count rows carrying `id` in every threaded table.
///
/// Thirteen aggregates in one round trip rather than thirteen round trips — the
/// delete guard runs this on the hot path of a user waiting on a confirm dialog.
async fn reference_counts(
    pool: &sqlx::PgPool,
    id: Uuid,
) -> Result<OrganizationReferences, sqlx::Error> {
    // Table names are `&'static` literals from `REFERENCING_TABLES`, never caller
    // input: the same rule `ListSpec` follows for SQL text.
    let selects: Vec<String> = REFERENCING_TABLES
        .iter()
        .map(|(table, label, column)| {
            format!(
                "SELECT '{label}' AS entity, count(*) AS count FROM {table} WHERE {column} = $1"
            )
        })
        .collect();
    let sql = selects.join(" UNION ALL ");

    let rows: Vec<(String, i64)> = sqlx::query_as(&sql).bind(id).fetch_all(pool).await?;
    let total = rows.iter().map(|(_, count)| *count).sum();
    Ok(OrganizationReferences {
        counts: rows
            .into_iter()
            .map(|(entity, count)| ReferenceCount { entity, count })
            .collect(),
        total,
    })
}

/// `GET /organizations/{id}/references` — what carries this label, and how much.
async fn references(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<OrganizationReferences>> {
    // 404 before counting: zeros for a non-existent organization would read as
    // "exists and is unused".
    let exists: Option<Uuid> = sqlx::query_scalar("SELECT id FROM organizations WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?;
    exists.ok_or(ApiError::NotFound)?;
    Ok(Json(reference_counts(&state.pool, id).await?))
}

async fn list(
    State(state): State<AppState>,
    Query(raw): Query<HashMap<String, String>>,
) -> ApiResult<Json<Paged<Organization>>> {
    let params = PageParams::from_query(&raw)?;
    Ok(Json(fetch_page(&state.pool, &SPEC, &params, None).await?))
}

async fn get_one(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Response> {
    let row = sqlx::query_as::<_, Organization>("SELECT * FROM organizations WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok(json_with_etag(row.updated_at, row))
}

async fn create(
    State(state): State<AppState>,
    Json(body): Json<UpsertOrganization>,
) -> ApiResult<(StatusCode, Json<Organization>)> {
    let org_state = validate_state(body.state.as_deref())?;
    let row = sqlx::query_as::<_, Organization>(
        "INSERT INTO organizations (name, code, location, description, state)
         VALUES ($1, $2, $3, $4, $5)
         RETURNING *",
    )
    .bind(&body.name)
    .bind(&body.code)
    .bind(&body.location)
    .bind(&body.description)
    .bind(&org_state)
    .fetch_one(&state.pool)
    .await?;
    Ok((StatusCode::CREATED, Json(row)))
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(body): Json<UpsertOrganization>,
) -> ApiResult<Response> {
    let expected = expected_updated_at(&headers)?;
    let org_state = validate_state(body.state.as_deref())?;
    let row = sqlx::query_as::<_, Organization>(
        "UPDATE organizations SET
            name = $2, code = $3, location = $4, description = $5, state = $6, updated_at = now()
         WHERE id = $1 AND ($7::timestamptz IS NULL OR updated_at = $7)
         RETURNING *",
    )
    .bind(id)
    .bind(&body.name)
    .bind(&body.code)
    .bind(&body.location)
    .bind(&body.description)
    .bind(&org_state)
    .bind(expected)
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

    // Checked before the DELETE rather than left to the FK: the constraint violation
    // names one table and stops, so the operator would clear a reference, retry, and be
    // refused again by the next one. The counts also become the dialog's text;
    // "cannot delete" with no subject sends people hunting through every screen.
    let refs = reference_counts(&state.pool, id).await?;
    if refs.total > 0 {
        let detail = refs
            .counts
            .iter()
            .filter(|c| c.count > 0)
            .map(|c| format!("{}={}", c.entity, c.count))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::ORGANIZATION_REFERENCED,
            [("count", refs.total.to_string())],
            format!("organization is still referenced ({detail}); deactivate it instead"),
        ));
    }

    let result = sqlx::query(
        "DELETE FROM organizations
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
