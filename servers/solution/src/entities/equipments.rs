//! `equipments` — equipment **instances**: one installed unit of an equipment
//! type (`data_model.md` §2.6). See ADR-062.
//!
//! Three layers: kind (code catalogue) → type (`equipment_types`, vendor model
//! with maker and shared spec) → **instance** (this table — asset identity,
//! owner organization, per-unit properties, declared capabilities, and the
//! `sw_instances` that are installed on it) → placement (per-solution
//! overlay). Instances are created only through this API; the layout editor
//! picks a registered instance and places it.
//!
//! The manufacturer lives on the type. Capabilities stay per instance because
//! capability matching is judged per (robot × equipment) pair (ADR-038).
//!
//! **Which ports exist is the type's; what each port is, the unit's** (ADR-066).
//! The unit's port set is its type's cell set — a unit never adds or removes a
//! port, and a change to the type's cells reaches every unit of it
//! (`follow_type`). A port's label, direction, contact offset and `enabled` are
//! copied from the cell once and are the unit's from then on; its RF comm id
//! and protocol are set on the unit only. A layout placement references these
//! ports by id and writes only the contact node and its own `enabled`
//! override.

use std::collections::{BTreeMap, HashMap};

use probe_world::ProtocolExecutor;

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
use crate::auth::AuthUser;
use crate::error::{ApiError, ApiResult, still_held};
use crate::message_codes as codes;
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
        // `false` = an instance no overlay places (the "unplaced" filter).
        ("placed", ExactKind::Bool),
    ],
    filter_like: &["name", "type_name"],
};

/// One port a unit owns (ADR-066). Seeded from the type's cell array at
/// registration; afterwards the unit's own list, which a layout placement
/// references by `id` (`overlays` `ports[].equipment_port_id`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct EquipmentPort {
    /// Key — the id of the type cell it stands for (`A1`, `A1-L2`). Unique
    /// within the unit.
    pub id: String,
    /// What the site calls it, when the key is not enough.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Stack order of a multi-level rack (0-based, low to high); absent on a
    /// single-level unit. Same meaning as `probe_world::Port::level`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<i32>,
    /// Which way payloads move through this port — `In` · `Out` · `Both`
    /// (absent reads as `Both`, the canonical default). The unit owns it because
    /// it is **the same axis as the protocol's direction** (ADR-066): with the
    /// protocol here and the direction on the placement, a layout could point a
    /// port at a two-way protocol and stand it as inbound.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<String>,
    /// Where this port sits from its contact node, in **mm** (ADR-094): `x` into
    /// the dock along the entry link, `y` to its left, `z` from the contact
    /// node's floor up to the load surface. A fact of the unit and its dock, so
    /// it follows the unit into every layout. Absent = never measured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact_offset: Option<ContactOffset>,
    /// Whether the unit senses a payload at this port: what a transfer that
    /// trades no signals can rest on besides the robot's own sensors (ADR-085).
    /// The unit's `payload_presence_detection` capability follows from its
    /// ports. Absent = not sensing.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub senses_payload: bool,
    /// How this port talks to a robot (ADR-063): the protocol it runs, plus
    /// per-stage timeout overrides. Absent = physical only, no
    /// direct-communication target.
    ///
    /// Next to `comm_id` because the two are one axis — the protocol's medium is
    /// what decides whether an address means anything. A placement reads it and
    /// never overrides it: a protocol is equipment spec, not a decision about
    /// where the unit stands.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direct_comm: Option<PortProtocol>,
    /// RF address a robot names this port by (ADR-061). A fact of the physical
    /// port, so it lives here and follows the unit into every layout.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comm_id: Option<String>,
    /// `false` = broken or blocked. The port stays on the list (disabling is
    /// never a deletion) and every placement reads it as off unless the
    /// placement overrides it.
    #[serde(default = "enabled_by_default")]
    pub enabled: bool,
}

const fn enabled_by_default() -> bool {
    true
}

/// Which way payloads move through a port — `probe_world::PortDirection` in wire
/// form (serde's default `PascalCase`), the same three the overlay validates.
pub const PORT_DIRECTIONS: [&str; 3] = ["In", "Out", "Both"];

/// The longest communication ID a port may carry: a robot's PIO module names
/// its peer with an address of at most 16 bytes, so a longer ID could never
/// be dialled.
pub const COMM_ID_MAX_BYTES: usize = 16;

/// Where a port sits from its contact node, in mm — the same shape the World IR
/// carries (`probe_world::ContactOffset`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ContactOffset {
    pub x: i32,
    pub y: i32,
    /// Height of the load surface above the contact node's floor. `0` is the
    /// floor, not "unknown".
    pub z: i32,
}

/// A port's protocol reference — the same shape the World IR carries
/// (`probe_world::DirectComm`), so a placement can pass it through untouched.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct PortProtocol {
    /// `protocols.id` of the master data. The body is never copied here; a
    /// promotion pins it by version (ADR-063).
    pub protocol_id: Uuid,
    /// Stage index → seconds, replacing that stage's timeout. The escape hatch
    /// for the equipment-response stage PLC latency makes the most frequent
    /// failure point; empty = the protocol's own timeouts.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub timeout_overrides: BTreeMap<u32, u32>,
    /// Who runs the handshake at this port: the robot (default, never written)
    /// or the Fleet. See ADR-085.
    #[serde(default, skip_serializing_if = "ProtocolExecutor::is_robot")]
    pub executor: ProtocolExecutor,
    /// How many times a failure before the transfer may start over at this port:
    /// whether starting over is safe depends on the equipment. 0 (the default,
    /// never written) = never. See ADR-085.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub retries: u8,
    /// How long one pause of the equipment may hold a step up at this port, s.
    /// Absent = the robot's own limit. See ADR-085.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pause_limit_s: Option<u32>,
}

#[allow(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if passes a reference"
)]
const fn is_zero(n: &u8) -> bool {
    *n == 0
}

/// The type's cell array, one port per cell — the list a new unit starts with.
/// `level` is written only for a stacked array (a single level says nothing).
#[must_use]
pub(crate) fn seed_ports(type_ports: &Value) -> Vec<EquipmentPort> {
    let Ok(array) = serde_json::from_value::<probe_world::CellArray>(type_ports.clone()) else {
        return Vec::new();
    };
    let stacked = array.levels > 1;
    array
        .cells
        .iter()
        .map(|cell| EquipmentPort {
            id: cell.id.clone(),
            label: cell.label.clone(),
            level: stacked.then(|| i32::try_from(cell.level).unwrap_or(i32::MAX)),
            // Copied from the cell once; from here on the unit's value is the
            // source of truth.
            direction: cell.direction.map(|d| d.as_wire().to_owned()),
            contact_offset: cell.contact_offset.map(|o| ContactOffset {
                x: o.x,
                y: o.y,
                z: o.z,
            }),
            senses_payload: cell.senses_payload,
            // The protocol is the unit's to set; a cell declares only a position.
            direct_comm: None,
            comm_id: None,
            enabled: cell.enabled,
        })
        .collect()
}

/// A unit's ports after its type's cells (ADR-066): the type decides
/// which ports exist and in what order, the unit keeps what it knew about each.
/// A surviving key keeps its values, a new cell starts from its initial
/// values, a key the type no longer has is gone. `id` and `level` are the
/// cell's — they are its position, not something the unit decides.
#[must_use]
pub(crate) fn follow_type(type_ports: &Value, current: &[EquipmentPort]) -> Vec<EquipmentPort> {
    seed_ports(type_ports)
        .into_iter()
        .map(|seed| match current.iter().find(|p| p.id == seed.id) {
            Some(own) => EquipmentPort {
                id: seed.id,
                level: seed.level,
                ..own.clone()
            },
            None => seed,
        })
        .collect()
}

/// The unit's capability list with `payload_presence_detection` following its
/// ports: there while a port senses the payload, gone when none does. The port
/// is where the fact is kept, because a transfer rests on the sensor at its own
/// port; deriving the unit's word from it keeps the two from disagreeing, so a
/// value sent for this one capability is not kept (ADR-085).
#[must_use]
pub(crate) fn sensing_follows_ports(capabilities: &Value, ports: &[EquipmentPort]) -> Value {
    use probe_fleet_interface::capability::PAYLOAD_PRESENCE_DETECTION;
    let mut list: Vec<Value> = capabilities
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter(|c| c.as_str() != Some(PAYLOAD_PRESENCE_DETECTION))
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    if ports.iter().any(|p| p.senses_payload) {
        list.push(Value::from(PAYLOAD_PRESENCE_DETECTION));
    }
    Value::Array(list)
}

/// A list the client sent must name exactly the type's cells — a unit edits
/// its ports, never their number (ADR-066). Stored in the type's order.
fn conform_ports(type_ports: &Value, given: &[EquipmentPort]) -> ApiResult<Vec<EquipmentPort>> {
    let expected: Vec<String> = seed_ports(type_ports).into_iter().map(|p| p.id).collect();
    let mut want: Vec<&str> = expected.iter().map(String::as_str).collect();
    let mut got: Vec<&str> = given.iter().map(|p| p.id.as_str()).collect();
    want.sort_unstable();
    got.sort_unstable();
    if want != got {
        return Err(ApiError::Validation(format!(
            "ports follow the type — a unit edits its ports, not their number; \
             expected keys [{}], got [{}]",
            expected.join(", "),
            got.join(", ")
        )));
    }
    Ok(follow_type(type_ports, given))
}

/// Layout contacts that would be cut if these units lost these port keys —
/// `(solution, unit, key)`. Only a port wired to a node counts: a reference
/// without a contact is dropped on the next read or save anyway.
pub(crate) async fn contacts_on(
    conn: &mut sqlx::PgConnection,
    unit_ids: &[Uuid],
    keys: &[String],
) -> ApiResult<Vec<(String, String, String)>> {
    if unit_ids.is_empty() || keys.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<String> = unit_ids.iter().map(Uuid::to_string).collect();
    Ok(sqlx::query_as(
        "SELECT s.name, e.name, port ->> 'equipment_port_id'
         FROM overlays o
         JOIN solutions s ON s.id = o.solution_id
         CROSS JOIN LATERAL jsonb_array_elements(CASE WHEN jsonb_typeof(o.data -> 'equipments') = 'array'
             THEN o.data -> 'equipments' ELSE '[]'::jsonb END) AS pl
         CROSS JOIN LATERAL jsonb_array_elements(CASE WHEN jsonb_typeof(o.data -> 'ports') = 'array'
             THEN o.data -> 'ports' ELSE '[]'::jsonb END) AS port
         JOIN equipments e ON e.id::text = pl ->> 'equipment_id'
         WHERE pl ->> 'equipment_id' = ANY($1)
           AND port ->> 'equip_id' = pl ->> 'id'
           AND port ->> 'equipment_port_id' = ANY($2)
           AND COALESCE(port ->> 'node_id', '') <> ''
         ORDER BY 1, 2, 3",
    )
    .bind(&ids)
    .bind(keys)
    .fetch_all(conn)
    .await?)
}

/// The 409 that names every layout contact a port cut would disconnect.
pub(crate) fn contacts_conflict(cut: &[(String, String, String)]) -> ApiError {
    let wired = cut
        .iter()
        .map(|(solution, unit, key)| format!("{unit} · {key} @ {solution}"))
        .collect::<Vec<_>>()
        .join(", ");
    ApiError::coded(
        StatusCode::CONFLICT,
        codes::EQUIPMENT_PORTS_WIRED,
        [("wired", wired.clone())],
        format!("these ports are wired to a node in a layout — unwire them first: {wired}"),
    )
}

/// The list as the column stores it. Serializing plain strings, ints and
/// bools cannot fail; the fallback only keeps the type total.
pub(crate) fn ports_json(ports: &[EquipmentPort]) -> Value {
    serde_json::to_value(ports).unwrap_or_else(|_| Value::Array(Vec::new()))
}

/// The unit's list as stored (`equipment_rows.ports`). Rows that predate unit
/// ports hold `[]`; a malformed value reads as no ports rather than failing
/// the read — the write side validated it.
#[must_use]
pub(crate) fn parse_ports(value: &Value) -> Vec<EquipmentPort> {
    serde_json::from_value(value.clone()).unwrap_or_default()
}

/// A port list the unit can own: every key non-empty and unique; a comm id,
/// when given, non-empty (absent means "no address", not "").
fn validate_ports(ports: &[EquipmentPort]) -> Result<(), ApiError> {
    let mut seen: Vec<&str> = Vec::with_capacity(ports.len());
    for (i, port) in ports.iter().enumerate() {
        let id = port.id.trim();
        if id.is_empty() {
            return Err(ApiError::Validation(format!(
                "ports[{i}].id must be a non-empty string"
            )));
        }
        if seen.contains(&id) {
            return Err(ApiError::Validation(format!(
                "ports[{i}].id `{id}` is used more than once"
            )));
        }
        seen.push(id);
        if port.comm_id.as_deref().is_some_and(|c| c.trim().is_empty()) {
            return Err(ApiError::Validation(format!(
                "ports[{i}].comm_id must be a non-empty string or absent"
            )));
        }
        if port
            .comm_id
            .as_deref()
            .is_some_and(|c| c.len() > COMM_ID_MAX_BYTES)
        {
            return Err(ApiError::coded(
                StatusCode::UNPROCESSABLE_ENTITY,
                codes::EQUIPMENT_PORT_COMM_ID_TOO_LONG,
                [
                    ("port", port.id.clone()),
                    ("max", COMM_ID_MAX_BYTES.to_string()),
                ],
                format!("ports[{i}].comm_id holds at most {COMM_ID_MAX_BYTES} bytes"),
            ));
        }
        // Catch a typo at save time; an absent direction reads as `Both`.
        if let Some(direction) = &port.direction
            && !PORT_DIRECTIONS.contains(&direction.as_str())
        {
            return Err(ApiError::Validation(format!(
                "ports[{i}].direction must be one of {PORT_DIRECTIONS:?}"
            )));
        }
        // A zero-second timeout is not a shorter wait, it is a stage that can
        // never pass. Whether the index names a stage at all needs the protocol
        // (`check_port_protocols`).
        if let Some(dc) = &port.direct_comm
            && let Some(stage) = dc
                .timeout_overrides
                .iter()
                .find_map(|(stage, seconds)| (*seconds == 0).then_some(*stage))
        {
            return Err(ApiError::Validation(format!(
                "ports[{i}].direct_comm.timeout_overrides[{stage}] must be at least 1 second"
            )));
        }
        // A zero-second pause limit is not a shorter wait: every pause of the
        // equipment would fail the step the moment it began.
        if port
            .direct_comm
            .as_ref()
            .is_some_and(|dc| dc.pause_limit_s == Some(0))
        {
            return Err(ApiError::Validation(format!(
                "ports[{i}].direct_comm.pause_limit_s must be at least 1 second"
            )));
        }
    }
    Ok(())
}

/// The protocols a port list references, in first-appearance order with the
/// highest stage index each override set names.
fn protocol_refs(ports: &[EquipmentPort]) -> Vec<(usize, Uuid, Option<u32>)> {
    ports
        .iter()
        .enumerate()
        .filter_map(|(i, p)| {
            let dc = p.direct_comm.as_ref()?;
            Some((
                i,
                dc.protocol_id,
                dc.timeout_overrides.keys().copied().max(),
            ))
        })
        .collect()
}

/// Every protocol a port points at must exist, belong to this unit's
/// organization or be a standard template (ADR-063), and every timeout
/// override must name one of its stages.
async fn check_port_protocols(
    pool: &sqlx::PgPool,
    organization_id: Option<Uuid>,
    ports: &[EquipmentPort],
) -> ApiResult<()> {
    let refs = protocol_refs(ports);
    if refs.is_empty() {
        return Ok(());
    }
    let ids: Vec<Uuid> = refs.iter().map(|(_, id, _)| *id).collect();
    let facts: Vec<(Uuid, String, Option<Uuid>, bool, i32)> = sqlx::query_as(
        "SELECT id, name, organization_id, is_system, protocol_stage_count(body)
         FROM protocols WHERE id = ANY($1)",
    )
    .bind(&ids)
    .fetch_all(pool)
    .await?;
    for (i, id, max_stage) in refs {
        let ctx = format!("ports[{i}].direct_comm");
        let port = ports[i].id.clone();
        let Some((_, name, org, is_system, stage_count)) = facts.iter().find(|f| f.0 == id) else {
            return Err(ApiError::coded(
                StatusCode::UNPROCESSABLE_ENTITY,
                codes::EQUIPMENT_PORT_PROTOCOL_MISSING,
                [("port", port)],
                format!("{ctx}.protocol_id `{id}` is not a registered protocol"),
            ));
        };
        if !is_system && *org != organization_id {
            return Err(ApiError::coded(
                StatusCode::UNPROCESSABLE_ENTITY,
                codes::EQUIPMENT_PORT_PROTOCOL_OTHER_ORGANIZATION,
                [("port", port), ("protocol", name.clone())],
                format!(
                    "{ctx}: protocol `{name}` belongs to another organization — only standard \
                     templates and this unit's organization's protocols can be referenced"
                ),
            ));
        }
        if let Some(stage) = max_stage
            && i64::from(stage) >= i64::from(*stage_count)
        {
            return Err(ApiError::coded(
                StatusCode::UNPROCESSABLE_ENTITY,
                codes::EQUIPMENT_PORT_STAGE_OUT_OF_RANGE,
                [
                    ("port", port),
                    ("protocol", name.clone()),
                    ("stage", stage.to_string()),
                    ("count", stage_count.to_string()),
                ],
                format!(
                    "{ctx}.timeout_overrides: stage {stage} is out of range — protocol `{name}` \
                     has {stage_count} stage(s)"
                ),
            ));
        }
    }
    Ok(())
}

/// The type's cell array, or 422 when the type does not exist — read inside
/// the caller's transaction so the seed and the insert see the same row.
async fn type_ports(conn: &mut sqlx::PgConnection, type_id: Uuid) -> ApiResult<Value> {
    sqlx::query_scalar::<_, Value>("SELECT ports FROM equipment_types WHERE id = $1")
        .bind(type_id)
        .fetch_optional(conn)
        .await?
        .ok_or_else(|| ApiError::Validation("unknown type_id".to_owned()))
}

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
    /// Owner organization (ADR-030) — a filter aid, not an access
    /// boundary.
    pub organization_id: Option<Uuid>,
    /// The unit's ports — `EquipmentPort[]`: one per cell of its type, in the
    /// type's order, each with the unit's own values (ADR-066).
    #[schema(value_type = Vec<EquipmentPort>)]
    pub ports: Value,
    /// Where this unit is placed — every overlay whose `equipments[]` points at
    /// it: `[{ solution_id, solution_name, map_id, lifecycle }]`, empty =
    /// unplaced. Read-only; the layout editor writes placements.
    pub placements: Value,
    /// `placements` non-empty — the exact-filter shadow of the array.
    pub placed: bool,
    /// `{ id, name, at, by }` of the type this unit pointed at before its last
    /// type swap (a `PUT` whose `type_id` differs, ADR-069); `None` = never.
    #[schema(value_type = Option<Object>)]
    pub type_swapped_from: Option<Value>,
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
    /// `payload_presence_detection` is not taken from here: the server sets it
    /// while a port has `senses_payload`.
    #[serde(default = "super::empty_array")]
    pub capabilities: Value,
    /// Owner organization; `null` clears it.
    pub organization_id: Option<Uuid>,
    /// The unit's ports — given, it must name exactly the type's cells (422
    /// otherwise, ADR-066). **Create**: omitted = seeded from the cells.
    /// **Update**: omitted = kept, re-fitted to the type's cells (a type swap
    /// takes the new type's cells and keeps the values of the keys both share).
    #[serde(default)]
    pub ports: Option<Vec<EquipmentPort>>,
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
/// `prefix + number`. Names are unique per site by convention, so a taken
/// name is a 409, as a taken robot serial is.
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
    let seeded = seed_ports(&type_ports(&mut tx, body.type_id).await?);
    let capabilities = sensing_follows_ports(&body.capabilities, &seeded);
    let ports = ports_json(&seeded);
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
                "INSERT INTO equipments (name, type_id, properties, capabilities, organization_id, ports)
                 VALUES ($1, $2, $3, $4, $5, $6)
                 RETURNING id",
            )
            .bind(name)
            .bind(body.type_id)
            .bind(&body.properties)
            .bind(&capabilities)
            .bind(body.organization_id)
            .bind(&ports)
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
    if let Some(ports) = &body.ports {
        validate_ports(ports)?;
        check_port_protocols(&state.pool, body.organization_id, ports).await?;
    }
    let mut tx = state.pool.begin().await?;
    // Omitted = the cells are the first fill; given = the site already knows
    // these ports' values (an import, a tested fixture) — for the same cells.
    let cells = type_ports(&mut tx, body.type_id).await?;
    let ports = match &body.ports {
        Some(given) => conform_ports(&cells, given)?,
        None => seed_ports(&cells),
    };
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO equipments (name, type_id, properties, capabilities, organization_id, ports)
         VALUES ($1, $2, $3, $4, $5, $6)
         RETURNING id",
    )
    .bind(&body.name)
    .bind(body.type_id)
    .bind(&body.properties)
    .bind(sensing_follows_ports(&body.capabilities, &ports))
    .bind(body.organization_id)
    .bind(ports_json(&ports))
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    let row = fetch(&state, id).await?.ok_or(ApiError::NotFound)?;
    Ok((StatusCode::CREATED, Json(row)))
}

/// A `PUT` whose `type_id` differs is an equipment type swap (ADR-069). The
/// rules every type swap shares: the kind stays (ports and placements were
/// laid out for it), a real unit does not go back to a generic type, and the
/// swap is recorded. Returns the record, or `None` when there is no swap.
async fn type_swap(
    state: &AppState,
    current: &Equipment,
    type_id: Uuid,
    by: Uuid,
) -> ApiResult<Option<Value>> {
    if type_id == current.type_id {
        return Ok(None);
    }
    let target: Option<(String, String, bool)> =
        sqlx::query_as("SELECT name, kind, is_system FROM equipment_types WHERE id = $1")
            .bind(type_id)
            .fetch_optional(&state.pool)
            .await?;
    let Some((to_name, to_kind, to_system)) = target else {
        return Err(ApiError::Validation("unknown type_id".to_owned()));
    };
    if to_kind != current.equipment_type {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::EQUIPMENT_KIND_MISMATCH,
            [("name", to_name.clone())],
            format!(
                "a swap keeps the kind — the unit is a {} type, `{to_name}` is {to_kind}",
                current.equipment_type
            ),
        ));
    }
    super::refuse_real_to_generic(
        current.type_is_system,
        to_system,
        codes::EQUIPMENT_REAL_TO_GENERIC,
        "equipment type",
    )?;
    Ok(Some(super::type_swap_record(
        current.type_id,
        &current.type_name,
        by,
    )))
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    user: AuthUser,
    Json(body): Json<UpsertEquipment>,
) -> ApiResult<Response> {
    let expected = expected_updated_at(&headers)?;
    super::capabilities::validate(&body.capabilities, Subject::Equipment)?;
    if let Some(ports) = &body.ports {
        validate_ports(ports)?;
        check_port_protocols(&state.pool, body.organization_id, ports).await?;
    }
    let current = fetch(&state, id).await?.ok_or(ApiError::NotFound)?;
    let swapped = type_swap(&state, &current, body.type_id, user.user_id).await?;
    let mut tx = state.pool.begin().await?;
    // The set is the (new) type's cells; the values are the unit's.
    let cells = type_ports(&mut tx, body.type_id).await?;
    let own = parse_ports(&current.ports);
    let ports = match &body.ports {
        Some(given) => conform_ports(&cells, given)?,
        None => follow_type(&cells, &own),
    };
    // A swap to a type with fewer cells may not take a layout contact with it.
    let lost: Vec<String> = own
        .iter()
        .filter(|p| !ports.iter().any(|q| q.id == p.id))
        .map(|p| p.id.clone())
        .collect();
    let cut = contacts_on(&mut tx, &[id], &lost).await?;
    if !cut.is_empty() {
        return Err(contacts_conflict(&cut));
    }
    let updated: Option<Uuid> = sqlx::query_scalar(
        "UPDATE equipments SET
            name = $2, type_id = $3, properties = $4, capabilities = $5,
            organization_id = $6, ports = $8,
            type_swapped_from = COALESCE($9, type_swapped_from), updated_at = now()
         WHERE id = $1 AND ($7::timestamptz IS NULL OR updated_at = $7)
         RETURNING id",
    )
    .bind(id)
    .bind(&body.name)
    .bind(body.type_id)
    .bind(&body.properties)
    .bind(sensing_follows_ports(&body.capabilities, &ports))
    .bind(body.organization_id)
    .bind(expected)
    .bind(ports_json(&ports))
    .bind(swapped)
    .fetch_optional(&mut *tx)
    .await?;
    tx.commit().await?;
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
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::EQUIPMENT_PLACED,
            [("count", n.to_string())],
            format!(
                "equipment is placed in {n} solution overlay(s) — remove it from the layout first"
            ),
        ));
    }
    let result = sqlx::query(
        "DELETE FROM equipments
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
                "sw_instances_equipment_id_fkey",
                codes::EQUIPMENT_HAS_INSTALL,
                "a software install is bound to this equipment — delete it first",
            )],
        )
    })?;
    if result.rows_affected() == 0 {
        return Err(stale_or_missing(&state.pool, SPEC.table, id).await);
    }
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The robot runs a port's handshake unless the port says the Fleet does, and
    /// the default is never written, so units saved before the field read and
    /// write the same JSON. See ADR-085.
    #[test]
    fn a_port_protocol_writes_its_executor_only_when_it_is_the_fleet() {
        let id = Uuid::nil();
        let robot: PortProtocol =
            serde_json::from_value(serde_json::json!({ "protocol_id": id })).unwrap();
        assert_eq!(robot.executor, ProtocolExecutor::Robot);
        assert!(
            serde_json::to_value(&robot)
                .unwrap()
                .get("executor")
                .is_none()
        );

        let fleet: PortProtocol =
            serde_json::from_value(serde_json::json!({ "protocol_id": id, "executor": "fleet" }))
                .unwrap();
        assert_eq!(serde_json::to_value(&fleet).unwrap()["executor"], "fleet");
    }

    /// A port's pause limit is kept as given, never written when unset, and a
    /// zero-second one is refused: every pause would fail the step at once.
    #[test]
    fn a_port_keeps_its_pause_limit_and_refuses_zero() {
        let port = |limit: serde_json::Value| -> EquipmentPort {
            serde_json::from_value(serde_json::json!({
                "id": "A1",
                "direct_comm": { "protocol_id": Uuid::nil(), "pause_limit_s": limit },
            }))
            .unwrap()
        };
        let set = port(serde_json::json!(90));
        assert_eq!(
            set.direct_comm.as_ref().and_then(|dc| dc.pause_limit_s),
            Some(90)
        );
        assert!(validate_ports(std::slice::from_ref(&set)).is_ok());
        let unset = port(serde_json::Value::Null);
        assert!(
            serde_json::to_value(unset.direct_comm.as_ref().unwrap())
                .unwrap()
                .get("pause_limit_s")
                .is_none()
        );
        let zero = port(serde_json::json!(0));
        let refused = validate_ports(std::slice::from_ref(&zero)).unwrap_err();
        assert!(refused.to_string().contains("pause_limit_s"), "{refused}");
    }
}
