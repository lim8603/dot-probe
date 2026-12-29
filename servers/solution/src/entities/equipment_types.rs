//! `equipment_types` — the equipment **reference tier**: one row per vendor
//! model of a kind. See ADR-062.
//!
//! Three layers: kind (code catalogue, `equipment_kinds.rs`) → **type** (this
//! table — manufacturer + shared spec, global) → instance (`equipments`, one
//! installed unit, global) → placement (per-solution overlay). A type exists
//! so that twelve identical dock connectors carry their maker, power and
//! dimensions once instead of twelve times.
//!
//! The seven kinds are seeded as **system rows** (`is_system`, migration
//! 0039): generic types with no manufacturer, so a site whose vendor is not
//! decided yet can register "a charger" and swap the type later. System rows
//! cannot be deleted and cannot change kind; a type with instances cannot be
//! deleted either — both are 409, not FK noise.

use std::collections::{HashMap, HashSet};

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

use super::{empty_object, equipments};
use crate::app::AppState;
use crate::error::{ApiError, ApiResult};
use crate::message_codes as codes;
use crate::page::{
    ExactKind, ListSpec, PageParams, Paged, expected_updated_at, fetch_page, json_with_etag,
    stale_or_missing,
};

/// The key of a charger type's `spec` that lists the robot models it can charge.
/// No key asks nothing; an empty list charges no robot.
pub(crate) const CHARGE_MODELS: &str = "charge_models";

/// Reads go through the view so the master list can show how many instances
/// point at each type without a second query per row.
const SPEC: ListSpec = ListSpec {
    table: "equipment_type_rows",
    sortable: &["name", "kind", "instance_count", "created_at", "updated_at"],
    filter_exact: &[
        ("kind", ExactKind::Text),
        ("manufacturer_id", ExactKind::Uuid),
        ("is_system", ExactKind::Bool),
    ],
    filter_like: &["name"],
};

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct EquipmentType {
    pub id: Uuid,
    pub name: String,
    /// Catalogue kind (`GET /equipment-kinds`) — decides the `spec` schema.
    pub kind: String,
    /// Manufacturer — an organization in its manufacturer role (ADR-030).
    pub manufacturer_id: Option<Uuid>,
    /// Shared model spec, shaped by the kind's JSON Schema.
    pub spec: Value,
    /// A `CellArray` whose cells **are** its units' ports (ADR-066) — changing
    /// it reaches every unit of this type.
    #[schema(value_type = Object)]
    pub ports: Value,
    /// Physical envelope, mm. Kind-specific specs stay in `spec`.
    pub width_mm: Option<i32>,
    pub depth_mm: Option<i32>,
    pub height_mm: Option<i32>,
    /// Seeded generic row: undeletable, kind is fixed.
    pub is_system: bool,
    /// Instances (`equipments`) pointing at this type.
    pub instance_count: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertEquipmentType {
    pub name: String,
    pub kind: String,
    /// `null` clears it.
    pub manufacturer_id: Option<Uuid>,
    #[serde(default = "empty_object")]
    pub spec: Value,
    /// `CellArray`; omitted = no ports.
    #[serde(default = "super::empty_cell_array")]
    #[schema(value_type = Object)]
    pub ports: Value,
    #[serde(default)]
    pub width_mm: Option<i32>,
    #[serde(default)]
    pub depth_mm: Option<i32>,
    #[serde(default)]
    pub height_mm: Option<i32>,
}

/// `/equipment-types` CRUD routes.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/equipment-types", get(list).post(create))
        .route(
            "/equipment-types/{id}",
            get(get_one).put(update).delete(delete),
        )
}

fn validate(body: &UpsertEquipmentType) -> ApiResult<()> {
    if body.kind.trim().is_empty() {
        return Err(ApiError::Validation("kind must not be empty".to_owned()));
    }
    if !body.spec.is_object() {
        return Err(ApiError::Validation(
            "spec must be a JSON object".to_owned(),
        ));
    }
    let ports = super::validate_cell_array(&body.ports, "ports")?;
    // Only robot slots name payloads; a port gets the field once something judges
    // a port against a payload. See ADR-086 D1.
    if let Some(cell) = ports.cells.iter().find(|c| !c.payload_ids.is_empty()) {
        return Err(ApiError::Validation(format!(
            "ports: cell '{}' names payloads — only a robot slot does",
            cell.id
        )));
    }
    // Nor does a port sit on a body or have faces of one. See ADR-115.
    if let Some(cell) = ports
        .cells
        .iter()
        .find(|c| c.body_offset.is_some() || !c.transfer_mrad.is_empty())
    {
        return Err(ApiError::Validation(format!(
            "ports: cell '{}' says where it sits on a robot or which faces it is loaded \
             through — only a robot slot does",
            cell.id
        )));
    }
    for (name, value) in [
        ("width_mm", body.width_mm),
        ("depth_mm", body.depth_mm),
        ("height_mm", body.height_mm),
    ] {
        if value.is_some_and(|v| v <= 0) {
            return Err(ApiError::Validation(format!("{name} must be positive")));
        }
    }
    Ok(())
}

/// `kind` as the kinds are named where it is one of them, however it is cased: lists are
/// filtered by the name as it is. A site's own kind stays as written.
fn named_kind(kind: &str) -> String {
    let kind = kind.trim();
    super::equipment_kinds::definitions()
        .into_iter()
        .map(|known| known.kind)
        .find(|known| known.eq_ignore_ascii_case(kind))
        .unwrap_or_else(|| kind.to_owned())
}

/// The robot models a charger type's `spec` lists, each a model id written as
/// the fleet is told it; `None` for another kind or a spec that lists none.
fn charge_models(body: &UpsertEquipmentType) -> ApiResult<Option<Vec<Uuid>>> {
    if !body.kind.trim().eq_ignore_ascii_case("charger") {
        return Ok(None);
    }
    let Some(listed) = body.spec.get(CHARGE_MODELS) else {
        return Ok(None);
    };
    let refused = || {
        ApiError::Validation(format!(
            "spec.{CHARGE_MODELS} must be a list of distinct robot model ids"
        ))
    };
    let mut seen = HashSet::new();
    listed
        .as_array()
        .ok_or_else(refused)?
        .iter()
        .map(|item| {
            item.as_str()
                .and_then(|text| {
                    Uuid::parse_str(text)
                        .ok()
                        .filter(|id| id.to_string() == text)
                })
                .filter(|id| seen.insert(*id))
                .ok_or_else(refused)
        })
        .collect::<ApiResult<Vec<_>>>()
        .map(Some)
}

/// Holds the listed models in place until the save commits, so none is deleted
/// between being found and being written into a list.
async fn hold_models(tx: &mut sqlx::PgConnection, listed: &[Uuid]) -> ApiResult<()> {
    let found: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM robot_models WHERE id = ANY($1) FOR KEY SHARE")
            .bind(listed)
            .fetch_all(tx)
            .await?;
    match listed.iter().find(|id| !found.contains(id)) {
        Some(missing) => Err(ApiError::Validation(format!(
            "spec.{CHARGE_MODELS}: `{missing}` is not a robot model"
        ))),
        None => Ok(()),
    }
}

async fn fetch(state: &AppState, id: Uuid) -> ApiResult<Option<EquipmentType>> {
    Ok(
        sqlx::query_as::<_, EquipmentType>("SELECT * FROM equipment_type_rows WHERE id = $1")
            .bind(id)
            .fetch_optional(&state.pool)
            .await?,
    )
}

async fn list(
    State(state): State<AppState>,
    Query(raw): Query<HashMap<String, String>>,
) -> ApiResult<Json<Paged<EquipmentType>>> {
    let params = PageParams::from_query(&raw)?;
    Ok(Json(fetch_page(&state.pool, &SPEC, &params, None).await?))
}

async fn get_one(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Response> {
    let row = fetch(&state, id).await?.ok_or(ApiError::NotFound)?;
    Ok(json_with_etag(row.updated_at, row))
}

async fn create(
    State(state): State<AppState>,
    Json(body): Json<UpsertEquipmentType>,
) -> ApiResult<(StatusCode, Json<EquipmentType>)> {
    validate(&body)?;
    let listed = charge_models(&body)?;
    let mut tx = state.pool.begin().await?;
    if let Some(listed) = &listed {
        hold_models(&mut tx, listed).await?;
    }
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO equipment_types
            (name, kind, manufacturer_id, spec, ports, width_mm, depth_mm, height_mm)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
         RETURNING id",
    )
    .bind(&body.name)
    .bind(named_kind(&body.kind))
    .bind(body.manufacturer_id)
    .bind(&body.spec)
    .bind(&body.ports)
    .bind(body.width_mm)
    .bind(body.depth_mm)
    .bind(body.height_mm)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    let row = fetch(&state, id).await?.ok_or(ApiError::NotFound)?;
    Ok((StatusCode::CREATED, Json(row)))
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(body): Json<UpsertEquipmentType>,
) -> ApiResult<Response> {
    let expected = expected_updated_at(&headers)?;
    validate(&body)?;
    // A system row keeps its kind — the seed row *is* the kind's generic type,
    // and instances registered under it rely on that meaning.
    let current = fetch(&state, id).await?.ok_or(ApiError::NotFound)?;
    if current.is_system && current.kind != named_kind(&body.kind) {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::EQUIPMENT_TYPE_SYSTEM_KEEPS_KIND,
            [],
            "system equipment type keeps its kind",
        ));
    }
    // The cells are the units' ports (ADR-066): one transaction changes the
    // type and fits every unit of it. A cell that a layout wires to a node is
    // not cut silently — the save is refused with 409 naming the wiring.
    let listed = charge_models(&body)?;
    let mut tx = state.pool.begin().await?;
    if let Some(listed) = &listed {
        hold_models(&mut tx, listed).await?;
    }
    let units: Vec<(Uuid, Value, Value)> = sqlx::query_as(
        "SELECT id, ports, capabilities FROM equipments WHERE type_id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    let kept: Vec<String> = equipments::seed_ports(&body.ports)
        .into_iter()
        .map(|p| p.id)
        .collect();
    let cut_keys: Vec<String> = equipments::seed_ports(&current.ports)
        .into_iter()
        .map(|p| p.id)
        .filter(|key| !kept.contains(key))
        .collect();
    let unit_ids: Vec<Uuid> = units.iter().map(|(unit, ..)| *unit).collect();
    let cut = equipments::contacts_on(&mut tx, &unit_ids, &cut_keys).await?;
    if !cut.is_empty() {
        return Err(equipments::contacts_conflict(&cut));
    }
    let updated: Option<Uuid> = sqlx::query_scalar(
        "UPDATE equipment_types SET
            name = $2, kind = $3, manufacturer_id = $4, spec = $5, ports = $7,
            width_mm = $8, depth_mm = $9, height_mm = $10,
            updated_at = now()
         WHERE id = $1 AND ($6::timestamptz IS NULL OR updated_at = $6)
         RETURNING id",
    )
    .bind(id)
    .bind(&body.name)
    .bind(named_kind(&body.kind))
    .bind(body.manufacturer_id)
    .bind(&body.spec)
    .bind(expected)
    .bind(&body.ports)
    .bind(body.width_mm)
    .bind(body.depth_mm)
    .bind(body.height_mm)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(id) = updated else {
        return Err(stale_or_missing(&mut *tx, SPEC.table, id).await);
    };
    for (unit, ports, capabilities) in &units {
        let own = equipments::parse_ports(ports);
        let next = equipments::follow_type(&body.ports, &own);
        if next != own {
            // A new cell may bring a sensing port, a cut one take the last away.
            sqlx::query(
                "UPDATE equipments SET ports = $2, capabilities = $3, updated_at = now()
                 WHERE id = $1",
            )
            .bind(unit)
            .bind(equipments::ports_json(&next))
            .bind(equipments::sensing_follows_ports(capabilities, &next))
            .execute(&mut *tx)
            .await?;
        }
    }
    tx.commit().await?;
    let row = fetch(&state, id).await?.ok_or(ApiError::NotFound)?;
    Ok(json_with_etag(row.updated_at, row))
}

async fn delete(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> ApiResult<StatusCode> {
    let expected = expected_updated_at(&headers)?;
    let current = fetch(&state, id).await?.ok_or(ApiError::NotFound)?;
    if current.is_system {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::EQUIPMENT_TYPE_SYSTEM_UNDELETABLE,
            [],
            "system equipment type cannot be deleted",
        ));
    }
    if current.instance_count > 0 {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::EQUIPMENT_TYPE_IN_USE,
            [("count", current.instance_count.to_string())],
            format!(
                "equipment type is used by {} equipment instance(s)",
                current.instance_count
            ),
        ));
    }
    let result = sqlx::query(
        "DELETE FROM equipment_types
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
