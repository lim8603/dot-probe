//! `sw_packages`: the first of the three software tiers, the package family (the model).
//! See ADR-046.
//!
//! One row is one family: `probe-agent`, `fleet-control`, `order-sim`, `robot-drive` and so on.
//! Versions live in [`crate::entities::sw_releases`] and installs in
//! [`crate::entities::sw_instances`].
//!
//! The name is the identity, so it is UNIQUE: free-typed names are how a typo splits one family
//! into two. Whatever the family carries is kept off the release, because the same fact held in
//! two places drifts.
//!
//! # The deployment target is a label, not a gate
//!
//! `target_device_type` tells a person where the software is meant to run. Installation is
//! gated by one thing only, whether a build exists for the host's OS, and that decision lives in
//! [`crate::entities::sw_releases`]. The label sits on the family because it does not change
//! from one version to the next.
//!
//! There is no organization here: of the three tiers only the install has an owner (ADR-030).

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::handler::Handler;
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::get;
use axum::{Json, Router, middleware};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::prelude::FromRow;
use sqlx::types::Json as SqlxJson;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::app::AppState;
use crate::error::{ApiError, ApiResult, still_held};
use crate::message_codes as codes;
use crate::page::{
    ExactKind, ListSpec, PageParams, Paged, expected_updated_at, fetch_page, json_with_etag,
    stale_or_missing,
};

/// The list reads the view, because one row of the package list shows the family, its target,
/// the release count, the latest version and the install count. Writes go to the base table.
const SPEC: ListSpec = ListSpec {
    table: "sw_packages_list",
    sortable: &[
        "name",
        "target_device_type",
        "release_count",
        "instance_count",
        "created_at",
        "updated_at",
    ],
    filter_exact: &[
        ("target_device_type", ExactKind::Text),
        // Narrows by supplier. The family is a catalog tier, so it carries a manufacturer, not an
        // owner (ADR-030).
        ("manufacturer_id", ExactKind::Uuid),
    ],
    // `os_list` like the release list — "windows" narrows to families that ship one.
    filter_like: &["name", "description", "os_list"],
};

/// List row; one-to-one with the columns of the `sw_packages_list` view.
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SwPackage {
    pub id: Uuid,
    /// Family name, the model. Unique.
    pub name: String,
    /// Deployment target label. Informational: it does not gate installation.
    pub target_device_type: String,
    pub description: Option<String>,
    /// Supplier organization. The view carries its name alongside.
    pub manufacturer_id: Option<Uuid>,
    pub manufacturer_name: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub release_count: i64,
    /// Latest version by registration time, not by semantic order: the database sorts version
    /// strings lexically, where `1.10.0 < 1.9.0`.
    pub latest_version: Option<String>,
    pub instance_count: i64,
    /// Supported OS set, folded from every release artifact of the family: `"linux,windows"`,
    /// sorted, `""` when the family has no release. The same fold as `SwRelease::os_list`, so one
    /// client parser reads both.
    pub os_list: String,
    /// The package-wide start options, as `PUT /sw-packages/{id}/autostart` sets them.
    #[schema(value_type = crate::entities::sw_autostart::AutostartValues)]
    pub autostart: SqlxJson<crate::entities::sw_autostart::AutostartValues>,
}

/// Base table row, returned by writes: `RETURNING *` on the view cannot give the derived
/// columns. The alternative, a second read after every write, costs a round trip, so writes
/// answer in this narrower shape.
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SwPackageRow {
    pub id: Uuid,
    pub name: String,
    pub target_device_type: String,
    pub description: Option<String>,
    pub manufacturer_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertSwPackage {
    pub name: String,
    pub target_device_type: TargetDeviceType,
    pub description: Option<String>,
    /// Supplier organization. `null` clears it.
    pub manufacturer_id: Option<Uuid>,
}

/// Deployment target label: where the software is meant to run. It does not gate installation.
// A closed enum rather than free text, so that a typo cannot split a family. The client reads
// the choices from the generated OpenAPI types instead of a hand-copied list. This note is a
// plain comment so that it stays out of the OpenAPI description.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum TargetDeviceType {
    Server,
    RobotController,
    ChargerFw,
}

impl TargetDeviceType {
    /// Wire and database string for this target (serde `snake_case`).
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Server => "server",
            Self::RobotController => "robot_controller",
            Self::ChargerFw => "charger_fw",
        }
    }
}

/// `/sw-packages` routes.
///
/// Creating, changing and deleting a family puts software on the shelf or takes it off, which is
/// the Developer rung (ADR-046): shelving runs nothing, and it is the one rung Administrator does
/// not reach. The gate is a layer rather than a check in the handler, so it runs before the
/// extractors and a caller that will be refused is judged before its body is read.
pub fn routes() -> Router<AppState> {
    let register_only = || middleware::from_fn(crate::auth::require_package_register_layer);
    Router::new()
        .route(
            "/sw-packages",
            get(list).post(create.layer(register_only())),
        )
        .route(
            "/sw-packages/{id}",
            get(get_one)
                .put(update.layer(register_only()))
                .delete(delete.layer(register_only())),
        )
}

async fn list(
    State(state): State<AppState>,
    Query(raw): Query<HashMap<String, String>>,
) -> ApiResult<Json<Paged<SwPackage>>> {
    let params = PageParams::from_query(&raw)?;
    Ok(Json(fetch_page(&state.pool, &SPEC, &params, None).await?))
}

async fn get_one(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Response> {
    let row = sqlx::query_as::<_, SwPackage>("SELECT * FROM sw_packages_list WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok(json_with_etag(row.updated_at, row))
}

async fn create(
    State(state): State<AppState>,
    Json(body): Json<UpsertSwPackage>,
) -> ApiResult<(StatusCode, Json<SwPackageRow>)> {
    validate(&body)?;
    let row = sqlx::query_as::<_, SwPackageRow>(
        "INSERT INTO sw_packages (name, target_device_type, description, manufacturer_id)
         VALUES ($1, $2, $3, $4)
         RETURNING *",
    )
    .bind(body.name.trim())
    .bind(body.target_device_type.as_str())
    .bind(body.description.as_deref().map(str::trim))
    .bind(body.manufacturer_id)
    .fetch_one(&state.pool)
    .await?;
    Ok((StatusCode::CREATED, Json(row)))
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(body): Json<UpsertSwPackage>,
) -> ApiResult<Response> {
    validate(&body)?;
    let expected = expected_updated_at(&headers)?;
    let row = sqlx::query_as::<_, SwPackageRow>(
        "UPDATE sw_packages SET
            name = $2, target_device_type = $3, description = $4,
            manufacturer_id = $6, updated_at = now()
         WHERE id = $1 AND ($5::timestamptz IS NULL OR updated_at = $5)
         RETURNING *",
    )
    .bind(id)
    .bind(body.name.trim())
    .bind(body.target_device_type.as_str())
    .bind(body.description.as_deref().map(str::trim))
    .bind(expected)
    .bind(body.manufacturer_id)
    .fetch_optional(&state.pool)
    .await?;
    match row {
        Some(row) => Ok(json_with_etag(row.updated_at, row)),
        None => Err(stale_or_missing(&state.pool, "sw_packages", id).await),
    }
}

/// Deletes a family. While releases remain, the `RESTRICT` foreign key refuses it (answered as
/// 422, the mapping of a foreign key violation): deleting a family would take every version under
/// it, so it never happens silently.
async fn delete(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> ApiResult<StatusCode> {
    let expected = expected_updated_at(&headers)?;
    let result = sqlx::query(
        "DELETE FROM sw_packages
         WHERE id = $1 AND ($2::timestamptz IS NULL OR updated_at = $2)",
    )
    .bind(id)
    .bind(expected)
    .execute(&state.pool)
    .await
    .map_err(|err| {
        still_held(
            err,
            &[(
                "sw_releases_package_id_fkey",
                codes::SW_PACKAGE_HAS_RELEASES,
                "a package with releases cannot be deleted — delete its releases first",
            )],
        )
    })?;
    if result.rows_affected() == 0 {
        return Err(stale_or_missing(&state.pool, "sw_packages", id).await);
    }
    Ok(StatusCode::NO_CONTENT)
}

fn validate(body: &UpsertSwPackage) -> ApiResult<()> {
    if body.name.trim().is_empty() {
        return Err(ApiError::Validation("name must not be empty".into()));
    }
    Ok(())
}
