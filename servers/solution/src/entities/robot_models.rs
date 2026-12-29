//! `robot_models`: robot model master data, the vendor catalogue entry a robot
//! instance points at.

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use probe_fleet_interface::capability::Subject;
use probe_fleet_interface::robot_settings::{limits, slot_faces_refused};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::prelude::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use super::drive_limits::checked_profile;
use super::robot_settings::check_departure;
use super::{empty_array, empty_cell_array, empty_object, validate_cell_array};
use crate::app::AppState;
use crate::error::{ApiError, ApiResult};
use crate::message_codes as codes;
use crate::page::{
    ExactKind, ListSpec, PageParams, Paged, expected_updated_at, fetch_page, json_with_etag,
    stale_or_missing,
};

const SPEC: ListSpec = ListSpec {
    // `robot_model_rows` is `robot_models` plus `instance_count` and `solution_count`;
    // writes go to the table.
    table: "robot_model_rows",
    sortable: &["name", "instance_count", "created_at", "updated_at"],
    // The manufacturer is filtered like an organization, by id; its name lives in
    // `organizations`. See ADR-030.
    filter_exact: &[
        ("robot_kind", ExactKind::Text),
        ("is_system", ExactKind::Bool),
        ("manufacturer_id", ExactKind::Uuid),
    ],
    filter_like: &["name"],
};

/// The seven robot kinds the model form offers.
///
/// The **family** derived from a kind ([`family_of`]) decides which instance fields
/// make sense (a fixed robot has no seed pose to drive to) and which drive types the
/// model may declare.
pub const ROBOT_KINDS: &[&str] = &[
    "agv",
    "amr",
    "forklift",
    "cobot",
    "manipulator",
    "humanoid",
    "quadruped",
];

/// Kind family: the axis that instance fields and drive options follow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RobotFamily {
    Mobile,
    Fixed,
    Humanoid,
    Quadruped,
}

/// `kind` to family. Unknown strings read as mobile; the validated column never
/// holds one.
#[must_use]
pub fn family_of(kind: &str) -> RobotFamily {
    match kind {
        "cobot" | "manipulator" => RobotFamily::Fixed,
        "humanoid" => RobotFamily::Humanoid,
        "quadruped" => RobotFamily::Quadruped,
        _ => RobotFamily::Mobile,
    }
}

/// Drive types a family allows. A fixed robot has none: the column stays NULL and
/// the form locks the field.
#[must_use]
pub fn drives_for(family: RobotFamily) -> &'static [&'static str] {
    match family {
        RobotFamily::Mobile => &["differential", "steering", "mecanum", "omni"],
        RobotFamily::Fixed => &[],
        RobotFamily::Humanoid => &["bipedal"],
        RobotFamily::Quadruped => &["quadrupedal"],
    }
}

/// Battery and comm suggestions the form offers. A value outside the list is typed
/// in and stored as is: the escape hatch is the contract, so these are suggestions,
/// not validation.
pub const BATTERIES: &[&str] = &[
    "LiFePO₄ 48V",
    "LiFePO₄ 72V",
    "Li-ion 24V",
    "Li-ion 48V",
    "DC 48V (equipment power)",
    "AC 380V (equipment power)",
];
pub const COMMS: &[&str] = &[
    "Wi-Fi 5", "Wi-Fi 6", "Wi-Fi 7", "5G", "EtherCAT", "PROFINET",
];

/// One kind as the catalogue lists it.
#[derive(Debug, Serialize, ToSchema)]
pub struct RobotKindEntry {
    pub id: String,
    pub family: RobotFamily,
    /// Drive types this kind may declare; empty = the field is locked.
    pub drives: Vec<String>,
}

/// Body of `GET /robot-catalog`: the three lists the model form is built from.
#[derive(Debug, Serialize, ToSchema)]
pub struct RobotCatalog {
    pub kinds: Vec<RobotKindEntry>,
    pub batteries: Vec<String>,
    pub comms: Vec<String>,
}

/// Free-vocabulary columns whose existing values the form offers as suggestions
/// (`GET /robot-models/field-values/{field}`). The capability catalogue idiom
/// (ADR-038) applied to plain text, so "Li-ion" and "li-ion" stop accumulating as two
/// batteries.
const SUGGESTED_FIELDS: &[&str] = &["battery", "comm"];

/// A robot model as the list and detail reads return it.
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct RobotModel {
    pub id: Uuid,
    pub name: String,
    /// The manufacturer, an organization; its name lives in `organizations`. See
    /// ADR-030.
    pub manufacturer_id: Option<Uuid>,
    pub capabilities: Value,
    pub capability_params: Value,
    /// Width of the physical envelope, mm.
    pub width_mm: Option<i32>,
    /// Depth of the physical envelope, mm.
    pub depth_mm: Option<i32>,
    /// Height of the physical envelope, mm.
    pub height_mm: Option<i32>,
    /// Total payload across all slots, kg.
    pub max_payload_kg: Option<f64>,
    pub battery: Option<String>,
    pub comm: Option<String>,
    /// Working reach, mm; fixed kinds (arms) only, `None` for mobile kinds. A model
    /// property: the same model has the same reach.
    pub reach_mm: Option<i32>,
    /// Minimum turning radius, mm; steering drives only. The promotion gate's
    /// `turning_radius_fits` check reads it. `None` = not entered.
    pub turning_radius_mm: Option<i32>,
    /// Working minutes on a full battery. With `charge_time_min` it feeds the
    /// promotion gate's spare-battery estimate (`battery_swap_enough`). `None` = not
    /// entered.
    pub runtime_min: Option<i32>,
    /// Minutes to charge an empty battery full. `None` = not entered.
    pub charge_time_min: Option<i32>,
    /// Farthest a driving robot may be from its leg's line before it stops with
    /// `PATH_DEVIATION`, mm. The fleet hands it to every robot of the model; the
    /// promotion gate's `deviation_limits_set` refuses a driving model without
    /// it. `None` = not entered.
    pub path_deviation_mm: Option<i32>,
    /// Largest heading error on a leg that holds a heading, degrees (1 to 180).
    /// `None` = not entered.
    pub heading_deviation_deg: Option<i32>,
    /// Tightest radius a curved link may bend to for this model, mm. The
    /// promotion gate's `curves_above_radius_floor` refuses a curve tighter than
    /// the largest floor among the assigned models. Always set: 50 unless entered.
    pub curve_radius_floor_mm: i32,
    /// How far the model's safety fields reach past its body's sides, mm: what
    /// the simulated world draws a virtual scanner's fields with. Always set: 300
    /// unless entered. See ADR-101.
    pub field_side_margin_mm: i32,
    /// How far the fields of one slowing to stand on a node reach past its
    /// body the way it comes in, mm: what traffic planning and the promotion
    /// gate grow its stand by that way. `None` = the side margin. See ADR-105.
    pub field_front_margin_mm: Option<i32>,
    /// The site's tuned empty profile per axis, below the hardware's: a
    /// motion-kernel `Axes` (`speed_mps`, `accel_mps2`, …). An absent axis keeps
    /// the hardware's. See ADR-099.
    #[schema(value_type = Object)]
    pub drive_profile: Value,
    /// Mass without a load, kg; gross-mass scaling is left out while `None`.
    pub body_mass_kg: Option<f64>,
    /// Track between the outermost supporting wheels, mm.
    pub support_width_mm: Option<i32>,
    /// Height of the surface a load sits on, mm.
    pub deck_height_mm: Option<i32>,
    /// Height of the empty body's centre of gravity, mm.
    pub body_cog_height_mm: Option<i32>,
    /// Share of the theoretical tipping and sliding limits to drive by, in
    /// (0, 1]; `None` = the motion kernel's default. See ADR-099.
    pub stability_margin: Option<f64>,
    /// One of [`ROBOT_KINDS`].
    pub robot_kind: String,
    /// Drive type from the kind family's set ([`drives_for`]); `None` for fixed kinds.
    pub drive: Option<String>,
    /// Carries more than one payload at a time; off = at most one slot.
    pub multi_load: bool,
    /// What the robot carries: a `CellArray` of payload slots. See ADR-066.
    #[schema(value_type = Object)]
    pub payload_slots: Value,
    /// A seeded generic model ("vendor not decided yet"), one per kind: undeletable,
    /// and never the target of a swap from a real model. See ADR-069.
    pub is_system: bool,
    /// Serial prefix for units of this model; `None` = the solution-wide setting
    /// applies. A batch prefers the model's prefix to the setting.
    pub serial_prefix: Option<String>,
    /// Robot instances of this model; non-zero refuses the delete (409).
    pub instance_count: i64,
    /// Solutions whose roster (`robot_assignments`) names this model. The roster is
    /// JSON with no FK, so this count is the only thing standing between a delete and a
    /// dangling roster.
    pub solution_count: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Body of `POST /robot-models` and of `PUT /robot-models/{id}`, which replaces the
/// whole row but for the settings the model sets on its robots
/// (`/robot-models/{id}/robot-settings`). Sizes and the turning radius are positive mm;
/// `max_payload_kg` is non-negative.
#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertRobotModel {
    pub name: String,
    pub manufacturer_id: Option<Uuid>,
    #[serde(default = "empty_array")]
    pub capabilities: Value,
    #[serde(default = "empty_object")]
    pub capability_params: Value,
    #[serde(default)]
    pub width_mm: Option<i32>,
    #[serde(default)]
    pub depth_mm: Option<i32>,
    #[serde(default)]
    pub height_mm: Option<i32>,
    #[serde(default)]
    pub max_payload_kg: Option<f64>,
    #[serde(default)]
    pub battery: Option<String>,
    #[serde(default)]
    pub comm: Option<String>,
    #[serde(default)]
    pub reach_mm: Option<i32>,
    /// Minimum turning radius, mm, positive. Only steering drives use it; for the
    /// rest it is stored as sent.
    #[serde(default)]
    pub turning_radius_mm: Option<i32>,
    #[serde(default)]
    pub runtime_min: Option<i32>,
    #[serde(default)]
    pub charge_time_min: Option<i32>,
    /// mm, positive.
    #[serde(default)]
    pub path_deviation_mm: Option<i32>,
    /// Degrees, 1 to 180.
    #[serde(default)]
    pub heading_deviation_deg: Option<i32>,
    /// mm, positive; omitted = 50.
    #[serde(default = "default_curve_radius_floor")]
    pub curve_radius_floor_mm: i32,
    /// mm, 0 to 1000; omitted = 300.
    #[serde(default = "default_field_side_margin")]
    pub field_side_margin_mm: i32,
    /// mm, 0 to 5000; omitted = the side margin.
    #[serde(default)]
    pub field_front_margin_mm: Option<i32>,
    /// Omitted = untuned on every axis.
    #[serde(default = "empty_object")]
    #[schema(value_type = Object)]
    pub drive_profile: Value,
    /// kg, above zero.
    #[serde(default)]
    pub body_mass_kg: Option<f64>,
    /// mm, positive.
    #[serde(default)]
    pub support_width_mm: Option<i32>,
    /// mm, zero or more.
    #[serde(default)]
    pub deck_height_mm: Option<i32>,
    /// mm, positive.
    #[serde(default)]
    pub body_cog_height_mm: Option<i32>,
    /// In (0, 1]; omitted = the motion kernel's default.
    #[serde(default)]
    pub stability_margin: Option<f64>,
    /// Defaults to `amr`, the most common kind.
    #[serde(default = "default_kind")]
    pub robot_kind: String,
    /// Drive type; must belong to the kind's family. Omitted, `null` or blank = not
    /// declared.
    #[serde(default)]
    pub drive: Option<String>,
    /// Off (default) = the slot array holds at most one cell.
    #[serde(default)]
    pub multi_load: bool,
    /// `CellArray`; omitted = no slots.
    #[serde(default = "empty_cell_array")]
    #[schema(value_type = Object)]
    pub payload_slots: Value,
    /// Model-level serial prefix; omitted, `null` or blank = the setting applies.
    #[serde(default)]
    pub serial_prefix: Option<String>,
}

fn default_kind() -> String {
    "amr".to_owned()
}

/// A curve tighter than 5 cm is a hairpin no robot follows.
const fn default_curve_radius_floor() -> i32 {
    50
}

/// The side margin a model takes when none is entered, mm: the wider end of the
/// 0.2 to 0.3 m sites draw, so a drill is not more lenient than the site.
pub(crate) const DEFAULT_FIELD_SIDE_MARGIN_MM: i32 = 300;

const fn default_field_side_margin() -> i32 {
    DEFAULT_FIELD_SIDE_MARGIN_MM
}

/// Refuses safety field margins outside what a scanner draws: a side margin
/// past 1 m, a front margin past 5 m.
fn field_margins_in_range(body: &UpsertRobotModel) -> ApiResult<()> {
    if !(0..=1000).contains(&body.field_side_margin_mm) {
        return Err(ApiError::Validation(
            "field_side_margin_mm must be 0 to 1000".to_owned(),
        ));
    }
    if body
        .field_front_margin_mm
        .is_some_and(|mm| !(0..=5000).contains(&mm))
    {
        return Err(ApiError::Validation(
            "field_front_margin_mm must be 0 to 5000".to_owned(),
        ));
    }
    Ok(())
}

fn validate(body: &UpsertRobotModel) -> ApiResult<()> {
    if !ROBOT_KINDS.contains(&body.robot_kind.as_str()) {
        return Err(ApiError::Validation(format!(
            "robot_kind must be one of {}",
            ROBOT_KINDS.join(", ")
        )));
    }
    let family = family_of(&body.robot_kind);
    if let Some(drive) = body
        .drive
        .as_deref()
        .map(str::trim)
        .filter(|d| !d.is_empty())
    {
        let allowed = drives_for(family);
        if allowed.is_empty() {
            return Err(ApiError::Validation(
                "drive is not a fixed robot's property — leave it unset".to_owned(),
            ));
        }
        if !allowed.contains(&drive) {
            return Err(ApiError::Validation(format!(
                "drive `{drive}` is not one of {} for a {} robot",
                allowed.join(", "),
                body.robot_kind
            )));
        }
    }
    for (name, value) in [
        ("width_mm", body.width_mm),
        ("depth_mm", body.depth_mm),
        ("height_mm", body.height_mm),
        ("reach_mm", body.reach_mm),
        ("turning_radius_mm", body.turning_radius_mm),
        ("runtime_min", body.runtime_min),
        ("charge_time_min", body.charge_time_min),
        ("path_deviation_mm", body.path_deviation_mm),
        ("curve_radius_floor_mm", Some(body.curve_radius_floor_mm)),
    ] {
        if value.is_some_and(|v| v <= 0) {
            return Err(ApiError::Validation(format!("{name} must be positive")));
        }
    }
    field_margins_in_range(body)?;
    if body
        .heading_deviation_deg
        .is_some_and(|deg| !(1..=180).contains(&deg))
    {
        return Err(ApiError::Validation(
            "heading_deviation_deg must be from 1 to 180".to_owned(),
        ));
    }
    if body
        .max_payload_kg
        .is_some_and(|kg| !kg.is_finite() || kg < 0.0)
    {
        return Err(ApiError::Validation(
            "max_payload_kg must be a non-negative number".to_owned(),
        ));
    }
    let slots = validate_cell_array(&body.payload_slots, "payload_slots")?;
    slot_faces_fit(&slots)?;
    // Off means one payload at a time: a bigger array with the switch off is a form
    // slip, not a second way to say "multi".
    if !body.multi_load && slots.count() > 1 {
        return Err(ApiError::Validation(format!(
            "payload_slots declares {} slots but multi_load is off",
            slots.count()
        )));
    }
    if body
        .body_mass_kg
        .is_some_and(|kg| !(kg.is_finite() && kg > 0.0))
    {
        return Err(ApiError::coded(
            StatusCode::UNPROCESSABLE_ENTITY,
            codes::ROBOT_MODEL_BODY_MASS_NOT_POSITIVE,
            [],
            "body_mass_kg must be a number above zero",
        ));
    }
    for (name, value) in [
        ("support_width_mm", body.support_width_mm),
        ("body_cog_height_mm", body.body_cog_height_mm),
    ] {
        if value.is_some_and(|v| v <= 0) {
            return Err(ApiError::Validation(format!("{name} must be positive")));
        }
    }
    if body
        .stability_margin
        .is_some_and(|k| !(k > 0.0 && k <= 1.0))
    {
        return Err(ApiError::Validation(
            "stability_margin must be above zero and at most 1".to_owned(),
        ));
    }
    if body.deck_height_mm.is_some_and(|v| v < 0) {
        return Err(ApiError::Validation(
            "deck_height_mm must not be negative".to_owned(),
        ));
    }
    Ok(())
}

/// Refuses slots whose own faces could not be set as the model's transfer faces: the fleet
/// would leave the deck out of what it hands the robots. See ADR-115.
fn slot_faces_fit(slots: &probe_world::CellArray) -> ApiResult<()> {
    let refused = |cell: &&probe_world::Cell| slot_faces_refused(&cell.transfer_mrad).is_some();
    slots.cells.iter().find(refused).map_or(Ok(()), |cell| {
        Err(ApiError::Validation(format!(
            "payload_slots: the faces of cell '{}' (transfer_mrad) must be at most {} angles \
             from {} to {} mrad",
            cell.id,
            limits::FACES_MAX,
            limits::TRANSFER_FACE_MRAD.min,
            limits::TRANSFER_FACE_MRAD.max
        )))
    })
}

/// Refuses slots naming a payload that does not exist. The slot array is stored as
/// JSON, so no foreign key keeps the ids honest; a deleted payload still named by a
/// slot is the payload delete's concern. See ADR-086 D1.
async fn slot_payloads_exist(pool: &sqlx::PgPool, slots: &Value) -> ApiResult<()> {
    let slots = validate_cell_array(slots, "payload_slots")?;
    let mut named: Vec<Uuid> = slots
        .cells
        .iter()
        .flat_map(|cell| cell.payload_ids.iter().copied())
        .collect();
    named.sort_unstable();
    named.dedup();
    if named.is_empty() {
        return Ok(());
    }
    let found: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM payloads WHERE id = ANY($1)")
        .bind(&named)
        .fetch_all(pool)
        .await?;
    let missing: Vec<String> = named
        .iter()
        .filter(|id| !found.contains(id))
        .map(Uuid::to_string)
        .collect();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(ApiError::coded(
            StatusCode::UNPROCESSABLE_ENTITY,
            codes::ROBOT_MODEL_SLOT_PAYLOADS_MISSING,
            [],
            format!(
                "payload_slots name payloads that do not exist: {}",
                missing.join(", ")
            ),
        ))
    }
}

/// Trim free text; blank becomes `NULL` so the suggestion list stays clean.
fn tidy(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// `/robot-models` CRUD routes, plus the catalogue and field-value suggestion
/// reads.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/robot-catalog", get(catalog))
        .route("/robot-models", get(list).post(create))
        .route(
            "/robot-models/{id}",
            get(get_one).put(update).delete(delete),
        )
        .route("/robot-models/field-values/{field}", get(field_values))
}

/// The lists the model form is built from: the seven kinds with their families
/// and drive types, and the battery and comm suggestions. Served rather than
/// mirrored in the client, so they have one home.
#[utoipa::path(
    get, path = "/robot-catalog", tag = "robot-models",
    responses((status = 200, body = RobotCatalog)),
)]
async fn catalog() -> Json<RobotCatalog> {
    Json(RobotCatalog {
        kinds: ROBOT_KINDS
            .iter()
            .map(|kind| {
                let family = family_of(kind);
                RobotKindEntry {
                    id: (*kind).to_owned(),
                    family,
                    drives: drives_for(family).iter().map(|d| (*d).to_owned()).collect(),
                }
            })
            .collect(),
        batteries: BATTERIES.iter().map(|b| (*b).to_owned()).collect(),
        comms: COMMS.iter().map(|c| (*c).to_owned()).collect(),
    })
}

/// Distinct existing values of a free-vocabulary column, for the form's
/// suggestion list. Not a catalogue table: the vocabulary *is* what the site
/// has already typed, and the form lets a new value through.
async fn field_values(
    State(state): State<AppState>,
    Path(field): Path<String>,
) -> ApiResult<Json<Vec<String>>> {
    if !SUGGESTED_FIELDS.contains(&field.as_str()) {
        return Err(ApiError::NotFound);
    }
    // `field` is whitelisted above, so interpolating the identifier is safe.
    let values: Vec<String> = sqlx::query_scalar(&format!(
        "SELECT DISTINCT {field} FROM robot_models WHERE {field} IS NOT NULL ORDER BY {field}"
    ))
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(values))
}

async fn list(
    State(state): State<AppState>,
    Query(raw): Query<HashMap<String, String>>,
) -> ApiResult<Json<Paged<RobotModel>>> {
    let params = PageParams::from_query(&raw)?;
    Ok(Json(fetch_page(&state.pool, &SPEC, &params, None).await?))
}

async fn fetch_row(state: &AppState, id: Uuid) -> ApiResult<Option<RobotModel>> {
    Ok(
        sqlx::query_as::<_, RobotModel>("SELECT * FROM robot_model_rows WHERE id = $1")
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
    Json(body): Json<UpsertRobotModel>,
) -> ApiResult<(StatusCode, Json<RobotModel>)> {
    super::capabilities::validate(&body.capabilities, Subject::Robot)?;
    super::capabilities::validate_params(
        &body.capability_params,
        Some(&body.capabilities),
        Subject::Robot,
    )?;
    validate(&body)?;
    let drive_profile = checked_profile(&body.drive_profile, "drive_profile")?;
    slot_payloads_exist(&state.pool, &body.payload_slots).await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO robot_models
            (name, manufacturer_id, capabilities, capability_params, width_mm, depth_mm, height_mm,
             max_payload_kg, battery, comm, robot_kind, payload_slots, reach_mm,
             drive, multi_load, serial_prefix, turning_radius_mm, runtime_min, charge_time_min,
             path_deviation_mm, heading_deviation_deg, curve_radius_floor_mm,
             drive_profile, body_mass_kg, support_width_mm, deck_height_mm, body_cog_height_mm,
             stability_margin, field_side_margin_mm, field_front_margin_mm)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19,
                 $20, $21, $22, $23, $24, $25, $26, $27, $28, $29, $30)
         RETURNING id",
    )
    .bind(&body.name)
    .bind(body.manufacturer_id)
    .bind(&body.capabilities)
    .bind(&body.capability_params)
    .bind(body.width_mm)
    .bind(body.depth_mm)
    .bind(body.height_mm)
    .bind(body.max_payload_kg)
    .bind(tidy(body.battery.as_deref()))
    .bind(tidy(body.comm.as_deref()))
    .bind(&body.robot_kind)
    .bind(&body.payload_slots)
    .bind(body.reach_mm)
    .bind(tidy(body.drive.as_deref()))
    .bind(body.multi_load)
    .bind(tidy(body.serial_prefix.as_deref()))
    .bind(body.turning_radius_mm)
    .bind(body.runtime_min)
    .bind(body.charge_time_min)
    .bind(body.path_deviation_mm)
    .bind(body.heading_deviation_deg)
    .bind(body.curve_radius_floor_mm)
    .bind(&drive_profile)
    .bind(body.body_mass_kg)
    .bind(body.support_width_mm)
    .bind(body.deck_height_mm)
    .bind(body.body_cog_height_mm)
    .bind(body.stability_margin)
    .bind(body.field_side_margin_mm)
    .bind(body.field_front_margin_mm)
    .fetch_one(&state.pool)
    .await?;
    let row = fetch_row(&state, id).await?.ok_or(ApiError::NotFound)?;
    Ok((StatusCode::CREATED, Json(row)))
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(body): Json<UpsertRobotModel>,
) -> ApiResult<Response> {
    let expected = expected_updated_at(&headers)?;
    super::capabilities::validate(&body.capabilities, Subject::Robot)?;
    super::capabilities::validate_params(
        &body.capability_params,
        Some(&body.capabilities),
        Subject::Robot,
    )?;
    validate(&body)?;
    let drive_profile = checked_profile(&body.drive_profile, "drive_profile")?;
    slot_payloads_exist(&state.pool, &body.payload_slots).await?;
    let mut tx = state.pool.begin().await?;
    let updated: Option<Value> = sqlx::query_scalar(
        "UPDATE robot_models SET
            name = $2, manufacturer_id = $3, capabilities = $4, capability_params = $5,
            width_mm = $7, depth_mm = $8, height_mm = $9, max_payload_kg = $10,
            battery = $11, comm = $12, robot_kind = $13, payload_slots = $14,
            reach_mm = $15, drive = $16, multi_load = $17, serial_prefix = $18,
            turning_radius_mm = $19, runtime_min = $20, charge_time_min = $21,
            path_deviation_mm = $22, heading_deviation_deg = $23, curve_radius_floor_mm = $24,
            drive_profile = $25, body_mass_kg = $26, support_width_mm = $27,
            deck_height_mm = $28, body_cog_height_mm = $29, stability_margin = $30,
            field_side_margin_mm = $31, field_front_margin_mm = $32, updated_at = now()
         WHERE id = $1 AND ($6::timestamptz IS NULL OR updated_at = $6)
         RETURNING robot_settings",
    )
    .bind(id)
    .bind(&body.name)
    .bind(body.manufacturer_id)
    .bind(&body.capabilities)
    .bind(&body.capability_params)
    .bind(expected)
    .bind(body.width_mm)
    .bind(body.depth_mm)
    .bind(body.height_mm)
    .bind(body.max_payload_kg)
    .bind(tidy(body.battery.as_deref()))
    .bind(tidy(body.comm.as_deref()))
    .bind(&body.robot_kind)
    .bind(&body.payload_slots)
    .bind(body.reach_mm)
    .bind(tidy(body.drive.as_deref()))
    .bind(body.multi_load)
    .bind(tidy(body.serial_prefix.as_deref()))
    .bind(body.turning_radius_mm)
    .bind(body.runtime_min)
    .bind(body.charge_time_min)
    .bind(body.path_deviation_mm)
    .bind(body.heading_deviation_deg)
    .bind(body.curve_radius_floor_mm)
    .bind(&drive_profile)
    .bind(body.body_mass_kg)
    .bind(body.support_width_mm)
    .bind(body.deck_height_mm)
    .bind(body.body_cog_height_mm)
    .bind(body.stability_margin)
    .bind(body.field_side_margin_mm)
    .bind(body.field_front_margin_mm)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(robot_settings) = updated else {
        tx.rollback().await?;
        return Err(stale_or_missing(&state.pool, SPEC.table, id).await);
    };
    // Judged by what the row holds as it is written: the settings have a route of their
    // own, and a save of them may have come in since this model was read.
    check_departure(
        &robot_settings,
        body.path_deviation_mm,
        body.heading_deviation_deg,
    )?;
    tx.commit().await?;
    // Every unit of this model that does not override a field inherits the change,
    // so a running fleet gets it now. See ADR-039.
    crate::fleet_client::resync_running_solutions(&state.pool, crate::fleet_client::Scope::Robots)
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
    // A generic system model is seed data; like the generic equipment types, it
    // stays.
    if current.is_system {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::ROBOT_MODEL_SYSTEM_UNDELETABLE,
            [],
            "a generic system model cannot be deleted",
        ));
    }
    // A model in use is a state conflict that names the count, not the FK's generic
    // 422. The solution count has no FK behind it (`robot_assignments` is JSON), so
    // without this check a model under a solution's roster would simply vanish.
    if current.instance_count > 0 {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::ROBOT_MODEL_IN_USE,
            [("count", current.instance_count.to_string())],
            format!(
                "robot model is used by {} robot instance(s)",
                current.instance_count
            ),
        ));
    }
    if current.solution_count > 0 {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::ROBOT_MODEL_ASSIGNED,
            [("count", current.solution_count.to_string())],
            format!(
                "robot model is assigned in {} solution(s)",
                current.solution_count
            ),
        ));
    }
    let mut tx = state.pool.begin().await?;
    let result = sqlx::query(
        "DELETE FROM robot_models
         WHERE id = $1 AND ($2::timestamptz IS NULL OR updated_at = $2)",
    )
    .bind(id)
    .bind(expected)
    .execute(&mut *tx)
    .await?;
    if result.rows_affected() == 0 {
        tx.rollback().await?;
        return Err(stale_or_missing(&state.pool, SPEC.table, id).await);
    }
    // No constraint reaches into a type's spec: the model leaves every charger's
    // list here, after the delete so a list saved meanwhile is seen.
    sqlx::query(
        "UPDATE equipment_types
         SET spec = jsonb_set(spec, ARRAY[$1], (spec -> $1) - $2), updated_at = now()
         WHERE jsonb_typeof(spec -> $1) = 'array' AND (spec -> $1) ? $2",
    )
    .bind(super::equipment_types::CHARGE_MODELS)
    .bind(id.to_string())
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
