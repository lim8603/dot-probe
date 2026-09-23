//! `solutions` — solution lifecycle (`data_model.md` §2.12, TASK-016; promotion
//! axis per ADR-020, TASK-058E).
//!
//! Beyond plain CRUD this module owns two orthogonal state machines:
//!
//! - execution axis `state`: `Created` -> `Running(Simulation)` |
//!   `Running(Live)` -> `Stopped`, plus a fault `Error` state.
//! - promotion axis `lifecycle`: `draft` -> (gate) -> `live` <-> (switch) ->
//!   `retired`. Promoting from `retired` is the ADR-020 rollback (re-activate
//!   the previous bundle). At most one `live` per map (ADR-022, enforced by
//!   a partial unique index).
//! - `environment_profile`: `SIMULATION` / `SHADOW` / `CANARY` / `LIVE`.
//!
//! Guards: a running solution cannot be deleted (BR-SOL-01); the environment
//! profile can only change while not running (BR-SOL-02) and only on a draft;
//! `Running(Live)` requires `lifecycle == live` — promotion (the server-side
//! gate, see [`super::promotion_gates`]) is the only way there; a live/retired
//! solution's definition is immutable — clone to modify (ADR-020), with robot
//! assignments as the one operational exception.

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

use super::audit::{self, AuditEntry};
use super::gate_catalog::{self, CheckResult, GateWaiver};
use super::promotion_gates::{NewGate, PromotionGate, insert_gate, require_force_reason};
use super::{default_profile, empty_array, valid_profile};
use crate::app::AppState;
use crate::auth::{
    AuthUser, ClientIp, require_administrator, require_solution_operate, require_solution_write,
};
use crate::error::{ApiError, ApiResult};
use crate::page::{
    ExactKind, ListSpec, PageParams, Paged, expected_version, fetch_page, json_with_version_etag,
    stale_or_missing,
};

const SPEC: ListSpec = ListSpec {
    // The list reads the view so each row can say what it is built on (0065);
    // every other route reads the table.
    table: "solution_rows",
    sortable: &[
        "name",
        "state",
        "lifecycle",
        "environment_profile",
        "created_at",
        "updated_at",
    ],
    filter_exact: &[
        ("state", ExactKind::Text),
        ("lifecycle", ExactKind::Text),
        ("environment_profile", ExactKind::Text),
        ("map_id", ExactKind::Uuid),
        ("organization_id", ExactKind::Uuid),
    ],
    filter_like: &["name"],
};

/// How many history rows one solution serves at most.
const HISTORY_LIMIT: i64 = 200;

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct Solution {
    pub id: Uuid,
    pub name: String,
    pub map_id: Uuid,
    /// The published background version this solution is built on (ADR-020
    /// §4 `MapPin`, migration 0045) — the editor and the fleet view read tiles
    /// and extent from *this* version, never from "the newest". `None` only
    /// while the background has no published version.
    pub map_version_id: Option<Uuid>,
    /// Promotion output (ADR-067): the immutable world pack assembled from the
    /// pinned background version + this overlay when the solution went live.
    /// `None` for a draft that has not been promoted (a clone starts `None`;
    /// artifacts are not copied). A live solution always has one (BR-SOL-07).
    pub world_pack_hash: Option<String>,
    pub robot_assignments: Value,
    pub policy_json: Option<Value>,
    /// The families this solution declares it runs on (0012). Until 0031 this
    /// was a version pin — that table carried the version. The three-tier split
    /// renamed the versioned table out from under it, so today it names a
    /// family and `sw_release_pins` below answers "at which version"
    /// (B47, 0074).
    pub sw_package_ids: Option<Value>,
    /// What promotion froze: `[{ package_id, release_id, version }]`, each
    /// declared family's newest release at that moment (ADR-020 §87 —
    /// 매니페스트는 **SW 패키지 버전들**을 든다, and replay rests on it).
    pub sw_release_pins: Value,
    pub state: String,
    pub lifecycle: String,
    pub environment_profile: String,
    /// Organization label (ADR-030). Independent of the pinned map's label —
    /// each is its own tag on its own object, and nothing requires them to
    /// agree, so a mismatch is not an error the UI should flag.
    pub organization_id: Option<Uuid>,
    /// Manifest protocol pins `[{ protocol_id, version }]` (ADR-063 결정 6) —
    /// written at promotion from the overlay's `direct_comm` references at each
    /// protocol's head version. A retired solution keeps its pins so a rollback
    /// re-promotes exactly what it ran; a draft has none (`[]`).
    pub protocol_pins: Value,
    /// Pins on work instructions `[{ pack_id, version }]` and job templates
    /// `[{ template_id, version }]` (ADR-065 결과, 0053) — the same shape as
    /// `protocol_pins`, and written at the same moment: promotion freezes what
    /// the draft declared at each head's version (TASK-162 ⓑ, 0073).
    pub work_instruction_pins: Value,
    pub job_template_pins: Value,
    /// What the draft declares it is built on `["<uuid>", …]` (0073) — the
    /// input side of the two pin columns above. Protocols keep the same split:
    /// the overlay holds the reference, promotion turns it into a pin. These
    /// two domains have no overlay to hold it, so the solution does
    /// (ADR-030 결정 — 조직 → 작업지시서 → 솔루션 과 조직 → 작업양식 → 솔루션,
    /// 별개 두 루트).
    pub work_instruction_ids: Value,
    pub job_template_ids: Value,
    /// Declared payload types `["<uuid>", …]` (TASK-165 S3, 0078) — what this
    /// solution carries. Not versioned, so no pin: the gate reads the rows as
    /// they are (`payload_handling_covered` · the loaded geometry envelope).
    pub payload_ids: Value,
    /// Gate checks this solution excuses `[{ key, reason, waived_by, waived_at }]`
    /// (ADR-075 결정 4, 0075). A failed check with a waiver records as `waived`
    /// and does not block promotion; a check that passes ignores its waiver.
    /// Not copied by clone — an exception is a judgment about one solution.
    pub gate_waivers: Value,
    /// The simulators this solution starts (ADR-070 결정 2, 0059). Both are
    /// `sw_instances` rows — installed software on a host, which is what the
    /// solution sends a start request to (concept design SOL-SLN-003).
    ///
    /// A `LIVE`-profile solution has both empty, and that is enforced: live is
    /// defined by the absence of this path, not by a flag that asks nicely.
    pub sim_order_sw_instance_id: Option<Uuid>,
    /// One row, not one per robot — the drive simulation server carries N
    /// virtual robots (SIM-002). See 0059 for why splitting it per robot breaks
    /// the address, ledger and supervision axes at once.
    pub sim_robot_sw_instance_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub version: i32,
}

/// One line of the solution list (TASK-178 S1-a, view `solution_rows` 0065):
/// the solution plus what its line says about the background. List-only —
/// every other route answers with [`Solution`] and reads the table.
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SolutionRow {
    #[serde(flatten)]
    #[sqlx(flatten)]
    pub solution: Solution,
    pub map_name: String,
    /// `version_no` of the pinned background version; `None` while unpinned.
    pub map_version_no: Option<i32>,
    /// Newest published `version_no` of the same background. Pinned < latest
    /// means a newer drawing exists that this solution is not built on.
    pub map_latest_version_no: Option<i32>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateSolution {
    pub name: String,
    pub map_id: Uuid,
    /// Background version to pin; must belong to `map_id`. Omitted = the
    /// map's newest published version *at creation time* (still a pin —
    /// later publishes do not move it).
    pub map_version_id: Option<Uuid>,
    /// Retired input (ADR-067 결정 1). The world pack is a promotion output;
    /// a client still sending this key is running the old contract, so the
    /// request is refused (422) rather than silently ignored. Not part of the
    /// schema — the key is gone, this only catches stragglers.
    #[serde(default)]
    #[schema(ignore)]
    pub world_pack_hash: Option<Value>,
    #[serde(default = "empty_array")]
    pub robot_assignments: Value,
    pub policy_json: Option<Value>,
    pub sw_package_ids: Option<Value>,
    /// Declared work instructions / job templates `["<uuid>", …]` (TASK-162 ⓑ).
    #[serde(default = "empty_array")]
    pub work_instruction_ids: Value,
    #[serde(default = "empty_array")]
    pub job_template_ids: Value,
    /// Declared payload types `["<uuid>", …]` (TASK-165 S3).
    #[serde(default = "empty_array")]
    pub payload_ids: Value,
    #[serde(default = "default_profile")]
    pub environment_profile: String,
    /// Organization label; `null` clears it.
    pub organization_id: Option<Uuid>,
    /// Simulators this solution starts (ADR-070). Only meaningful when the
    /// profile is a simulation one; sending either with `LIVE` is refused.
    pub sim_order_sw_instance_id: Option<Uuid>,
    pub sim_robot_sw_instance_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateSolution {
    pub name: String,
    #[serde(default = "empty_array")]
    pub robot_assignments: Value,
    pub policy_json: Option<Value>,
    pub sw_package_ids: Option<Value>,
    /// Declared work instructions / job templates (TASK-162 ⓑ). Absent = clear,
    /// like `robot_assignments` — this endpoint replaces the definition.
    #[serde(default = "empty_array")]
    pub work_instruction_ids: Value,
    #[serde(default = "empty_array")]
    pub job_template_ids: Value,
    #[serde(default = "empty_array")]
    pub payload_ids: Value,
    /// Retired input (ADR-067 결정 4): re-pin is the background **version**
    /// axis only. A present key is refused (422) — see `CreateSolution`.
    #[serde(default)]
    #[schema(ignore)]
    pub world_pack_hash: Option<Value>,
    /// ADR-020 "배경 업데이트" for the background version: re-pin to another
    /// published version of the same map. Absent = keep.
    pub map_version_id: Option<Uuid>,
    /// Organization label; `null` clears it.
    pub organization_id: Option<Uuid>,
    /// Simulators this solution starts (ADR-070); `null` clears either. Refused
    /// while the profile is `LIVE` — see [`check_simulator_profile`].
    pub sim_order_sw_instance_id: Option<Uuid>,
    pub sim_robot_sw_instance_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SetProfile {
    pub profile: String,
}

/// ADR-070 결정 2 — a `LIVE` profile owns no simulators.
///
/// Enforced in code rather than as a CHECK constraint: the profile itself is
/// editable (BR-SOL-02), so a three-column constraint would refuse the middle
/// of a two-step edit. Here the two moves are ordered instead — setting a
/// simulator while live is refused, and going live clears both.
fn check_simulator_profile(
    profile: &str,
    order_sw: Option<Uuid>,
    robot_sw: Option<Uuid>,
) -> ApiResult<()> {
    if profile == "LIVE" && (order_sw.is_some() || robot_sw.is_some()) {
        return Err(ApiError::Conflict(
            "a LIVE solution owns no simulators — live is the absence of that path (ADR-070); \
             clear sim_order_sw_instance_id and sim_robot_sw_instance_id, or keep the profile in simulation"
                .to_owned(),
        ));
    }
    Ok(())
}

/// `PUT /solutions/{id}/robot-assignments` — the one field that stays writable
/// on a live solution (operational instance mapping, not a pinned definition).
#[derive(Debug, Deserialize, ToSchema)]
pub struct SetAssignments {
    pub robot_assignments: Value,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CloneSolution {
    /// Name for the copy; defaults to `"<source name> (copy)"`.
    pub name: Option<String>,
}

/// `POST /solutions/{id}/promote` input. The checks are evaluated by the
/// server — the client only chooses whether to force-approve a failing gate.
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct PromoteRequest {
    #[serde(default)]
    pub force_approved: bool,
    pub force_reason: Option<String>,
}

/// `POST /solutions/{id}/promote` outcome. `promoted: false` means the gate
/// did not pass — the persisted `gate` carries the per-check results so the
/// client can render the failure and offer the force-approval path.
#[derive(Debug, Serialize, ToSchema)]
pub struct PromoteOutcome {
    pub promoted: bool,
    pub solution: Solution,
    pub gate: PromotionGate,
}

/// True while the solution is in either running state.
fn is_running(state: &str) -> bool {
    state.starts_with("Running")
}

/// `PUT /solutions/{id}/gate-waivers/{key}` body.
#[derive(Debug, Deserialize, ToSchema)]
pub struct WaiveCheck {
    pub reason: String,
}

fn waivers_of(solution: &Solution) -> Vec<GateWaiver> {
    serde_json::from_value(solution.gate_waivers.clone()).unwrap_or_default()
}

/// Excuse one gate check for this solution (ADR-075 결정 4 — Master #209
/// "옵션으로 예외 허용"). Administrator, like promotion: an exception to the
/// gate is a promotion-class decision. A live solution's gate is already on
/// record, so waivers are written on drafts and retired ones.
async fn waive_check(
    State(state): State<AppState>,
    Path((id, key)): Path<(Uuid, String)>,
    user: AuthUser,
    ip: ClientIp,
    Json(body): Json<WaiveCheck>,
) -> ApiResult<Json<Solution>> {
    require_administrator(&user)?;
    if gate_catalog::spec(&key).is_none() {
        return Err(ApiError::Validation(format!("unknown gate check: {key}")));
    }
    let reason = body.reason.trim().to_owned();
    if reason.is_empty() {
        return Err(ApiError::Validation(
            "reason is required to waive a gate check".to_owned(),
        ));
    }
    let current = fetch(&state, id).await?;
    if current.lifecycle == "live" {
        return Err(ApiError::Conflict(
            "a live solution's gate is on record — waive on a draft".to_owned(),
        ));
    }
    let mut waivers = waivers_of(&current);
    waivers.retain(|w| w.key != key);
    waivers.push(GateWaiver {
        key: key.clone(),
        reason: reason.clone(),
        waived_by: user.user_id,
        waived_at: Utc::now(),
    });
    write_waivers(
        &state,
        &user,
        &ip,
        id,
        &waivers,
        "solution.gate.waive",
        serde_json::json!({ "key": key, "reason": reason }),
    )
    .await
}

/// `DELETE /solutions/{id}/gate-waivers/{key}` — the check blocks again.
async fn unwaive_check(
    State(state): State<AppState>,
    Path((id, key)): Path<(Uuid, String)>,
    user: AuthUser,
    ip: ClientIp,
) -> ApiResult<Json<Solution>> {
    require_administrator(&user)?;
    let current = fetch(&state, id).await?;
    if current.lifecycle == "live" {
        return Err(ApiError::Conflict(
            "a live solution's gate is on record — waivers change on a draft".to_owned(),
        ));
    }
    let mut waivers = waivers_of(&current);
    let before = waivers.len();
    waivers.retain(|w| w.key != key);
    if waivers.len() == before {
        return Err(ApiError::NotFound);
    }
    write_waivers(
        &state,
        &user,
        &ip,
        id,
        &waivers,
        "solution.gate.unwaive",
        serde_json::json!({ "key": key }),
    )
    .await
}

async fn write_waivers(
    state: &AppState,
    user: &AuthUser,
    ip: &ClientIp,
    id: Uuid,
    waivers: &[GateWaiver],
    action: &str,
    detail: Value,
) -> ApiResult<Json<Solution>> {
    let mut tx = state.pool.begin().await?;
    let row = sqlx::query_as::<_, Solution>(
        "UPDATE solutions SET gate_waivers = $2, version = version + 1, updated_at = now()
         WHERE id = $1
         RETURNING *",
    )
    .bind(id)
    .bind(sqlx::types::Json(waivers))
    .fetch_one(&mut *tx)
    .await?;
    audit::record(
        &mut *tx,
        user.user_id,
        action,
        "solution",
        id,
        detail,
        ip.0.as_deref(),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(row))
}

/// `/solutions` CRUD + lifecycle routes.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/solutions", get(list).post(create))
        .route("/solutions/{id}", get(get_one).put(update).delete(delete))
        .route("/solutions/{id}/start", post(start))
        .route("/solutions/{id}/stop", post(stop))
        // 연동 참조표 (TASK-178 S0 ③) — 라이브만, 형식 json/csv/xlsx.
        .route(
            "/solutions/{id}/reference-sheet",
            get(super::reference_sheet::export),
        )
        .route("/solutions/{id}/environment-profile", put(set_profile))
        .route("/solutions/{id}/robot-assignments", put(set_assignments))
        .route("/solutions/{id}/sync-fleet", post(sync_fleet))
        .route("/solutions/{id}/sync-simulation", post(sync_simulation))
        .route("/solutions/{id}/clone", post(clone_solution))
        .route("/solutions/{id}/promote", post(promote))
        .route(
            "/solutions/{id}/gate-waivers/{key}",
            put(waive_check).delete(unwaive_check),
        )
        .route("/solutions/{id}/history", get(history))
}

async fn list(
    State(state): State<AppState>,
    Query(raw): Query<HashMap<String, String>>,
) -> ApiResult<Json<Paged<SolutionRow>>> {
    let params = PageParams::from_query(&raw)?;
    Ok(Json(fetch_page(&state.pool, &SPEC, &params, None).await?))
}

async fn get_one(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Response> {
    let row = fetch(&state, id).await?;
    // Solutions carry a `version` optimistic-lock counter — derive the ETag
    // from it (exact, monotonic) instead of the updated_at timestamp.
    Ok(json_with_version_etag(row.version, row))
}

async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<CreateSolution>,
) -> ApiResult<(StatusCode, Json<Solution>)> {
    require_solution_write(&user)?;
    if !valid_profile(&body.environment_profile) {
        return Err(ApiError::Validation(format!(
            "invalid environment_profile: {}",
            body.environment_profile
        )));
    }
    reject_world_pack_hash(body.world_pack_hash.as_ref())?;
    check_simulator_profile(
        &body.environment_profile,
        body.sim_order_sw_instance_id,
        body.sim_robot_sw_instance_id,
    )?;
    validate_assignments(&state, &body.robot_assignments).await?;
    if let Some(version_id) = body.map_version_id {
        check_map_version(&state, body.map_id, version_id).await?;
    }
    // No version given = pin the newest published one *now* (ADR-020 §4: a
    // draft pins from day one; there is no "follow the latest" state).
    // `world_pack_hash` is not written: promotion produces it (ADR-067).
    let row = sqlx::query_as::<_, Solution>(
        "INSERT INTO solutions
            (name, map_id, robot_assignments, policy_json,
             sw_package_ids, environment_profile, organization_id, map_version_id,
             sim_order_sw_instance_id, sim_robot_sw_instance_id,
             work_instruction_ids, job_template_ids, payload_ids)
         VALUES ($1, $2, $3, $4, $5, $6, $7,
                 COALESCE($8, (SELECT id FROM map_versions WHERE map_id = $2
                                ORDER BY version_no DESC LIMIT 1)),
                 $9, $10, $11, $12, $13)
         RETURNING *",
    )
    .bind(&body.name)
    .bind(body.map_id)
    .bind(&body.robot_assignments)
    .bind(&body.policy_json)
    .bind(&body.sw_package_ids)
    .bind(&body.environment_profile)
    .bind(body.organization_id)
    .bind(body.map_version_id)
    .bind(body.sim_order_sw_instance_id)
    .bind(body.sim_robot_sw_instance_id)
    .bind(&body.work_instruction_ids)
    .bind(&body.job_template_ids)
    .bind(&body.payload_ids)
    .fetch_one(&state.pool)
    .await?;
    Ok((StatusCode::CREATED, Json(row)))
}

/// ADR-067 결정 1: the world pack is not an input any more. A request that still
/// carries the key is an old client — refuse loudly instead of letting it run
/// on a contract it does not have.
fn reject_world_pack_hash(present: Option<&Value>) -> ApiResult<()> {
    match present {
        None => Ok(()),
        Some(_) => Err(ApiError::Validation(
            "world_pack_hash is no longer an input — the world pack is produced at promotion \
             (ADR-067); pin a background version with map_version_id instead"
                .to_owned(),
        )),
    }
}

/// The pinned background version as gate (a) reads it (`map_versions`, not the
/// view — no user join needed here).
#[derive(sqlx::FromRow)]
struct BackgroundRow {
    id: Uuid,
    map_id: Uuid,
    version_no: i32,
    content_hash: String,
    crs: Value,
    extent: Value,
    layer_mapping: Value,
}

#[derive(sqlx::FromRow)]
struct UnitRow {
    id: Uuid,
    name: String,
    equipment_type: String,
}

/// The stored overlay as the gate must read it. The stored document does not
/// carry a unit port's `enabled` (it is filled on read, ADR-066 Amendment 2),
/// so the gate assembles from the enriched copy or it would treat a switched-off
/// port as live.
async fn enriched_overlay(state: &AppState, id: Uuid) -> ApiResult<Option<Value>> {
    let data = sqlx::query_scalar::<_, Value>("SELECT data FROM overlays WHERE solution_id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?;
    match data {
        Some(mut data) => {
            super::overlays::enrich(&state.pool, &mut data).await?;
            Ok(Some(data))
        }
        None => Ok(None),
    }
}

/// Gate (a) and the promotion artifact in one step (ADR-067 결정 3): the
/// pinned background version must be published (a row of this map), and the
/// overlay must assemble into a valid World IR on top of it. `Ok(Err(detail))`
/// is a gate failure with its reason; `Err(_)` is a database error.
async fn assemble_pack(
    state: &AppState,
    current: &Solution,
    overlay: &Value,
) -> ApiResult<Result<super::world_ir::Assembled, String>> {
    let Some(version_id) = current.map_version_id else {
        return Ok(Err(
            "핀된 배경 버전이 없습니다 — 배경을 발행하고 그 버전을 핀해야 승격할 수 있습니다"
                .to_owned(),
        ));
    };
    let background = sqlx::query_as::<_, BackgroundRow>(
        "SELECT id, map_id, version_no, content_hash, crs, extent, layer_mapping
         FROM map_versions WHERE id = $1 AND map_id = $2",
    )
    .bind(version_id)
    .bind(current.map_id)
    .fetch_optional(&state.pool)
    .await?;
    let Some(bg) = background else {
        return Ok(Err(
            "핀된 배경 버전이 이 배경의 발행 버전이 아닙니다".to_owned()
        ));
    };
    let refs = super::overlays::equipment_refs(overlay);
    let units = if refs.is_empty() {
        Vec::new()
    } else {
        sqlx::query_as::<_, UnitRow>(
            "SELECT id, name, equipment_type FROM equipment_rows WHERE id = ANY($1)",
        )
        .bind(&refs)
        .fetch_all(&state.pool)
        .await?
    };
    let units: Vec<super::world_ir::UnitFact> = units
        .into_iter()
        .map(|u| super::world_ir::UnitFact {
            id: u.id,
            name: u.name,
            kind: u.equipment_type,
        })
        .collect();
    let background = super::world_ir::Background {
        map_id: bg.map_id,
        version_id: bg.id,
        version_no: bg.version_no,
        content_hash: bg.content_hash,
        crs: bg.crs,
        extent: bg.extent,
        layer_mapping: bg.layer_mapping,
    };
    Ok(super::world_ir::assemble(&background, overlay, &units))
}

/// A background-version pin must name a published version of *this* map —
/// a cross-map pin would put the overlay on another site's coordinate system
/// and only surface as a wrong drawing much later.
async fn check_map_version(state: &AppState, map_id: Uuid, version_id: Uuid) -> ApiResult<()> {
    let same_map: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM map_versions WHERE id = $1 AND map_id = $2)",
    )
    .bind(version_id)
    .bind(map_id)
    .fetch_one(&state.pool)
    .await?;
    if same_map {
        Ok(())
    } else {
        Err(ApiError::Validation(
            "map_version_id is not a published version of this solution's map".to_owned(),
        ))
    }
}

/// Update the definition — draft only (ADR-020: live/retired bundles are
/// immutable; clone to modify). The lifecycle predicate rides in the UPDATE so
/// the guard is as atomic as the version check.
async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(body): Json<UpdateSolution>,
) -> ApiResult<Response> {
    require_solution_write(&user)?;
    let expected = expected_version(&headers)?;
    reject_world_pack_hash(body.world_pack_hash.as_ref())?;
    validate_assignments(&state, &body.robot_assignments).await?;
    // Re-pin ("배경 업데이트") is the background-version axis only (ADR-067
    // 결정 4) and must stay within the solution's own map.
    if body.map_version_id.is_some()
        || body.sim_order_sw_instance_id.is_some()
        || body.sim_robot_sw_instance_id.is_some()
    {
        let current = fetch(&state, id).await?;
        if let Some(version_id) = body.map_version_id {
            check_map_version(&state, current.map_id, version_id).await?;
        }
        // The profile is the current one — this endpoint does not change it
        // (`set_profile` does), so a live solution cannot acquire simulators here.
        check_simulator_profile(
            &current.environment_profile,
            body.sim_order_sw_instance_id,
            body.sim_robot_sw_instance_id,
        )?;
    }
    let row = sqlx::query_as::<_, Solution>(
        "UPDATE solutions SET
            name = $2, robot_assignments = $3, policy_json = $4, sw_package_ids = $5,
            organization_id = $7,
            map_version_id = COALESCE($8, map_version_id),
            sim_order_sw_instance_id = $9, sim_robot_sw_instance_id = $10,
            work_instruction_ids = $11, job_template_ids = $12, payload_ids = $13,
            version = version + 1, updated_at = now()
         WHERE id = $1 AND ($6::integer IS NULL OR version = $6) AND lifecycle = 'draft'
         RETURNING *",
    )
    .bind(id)
    .bind(&body.name)
    .bind(&body.robot_assignments)
    .bind(&body.policy_json)
    .bind(&body.sw_package_ids)
    .bind(expected)
    .bind(body.organization_id)
    .bind(body.map_version_id)
    .bind(body.sim_order_sw_instance_id)
    .bind(body.sim_robot_sw_instance_id)
    .bind(&body.work_instruction_ids)
    .bind(&body.job_template_ids)
    .bind(&body.payload_ids)
    .fetch_optional(&state.pool)
    .await?;
    match row {
        Some(row) => Ok(json_with_version_etag(row.version, row)),
        None => Err(refusal(&state, id, &["draft"], "clone it to modify (ADR-020)").await),
    }
}

/// Why did a lifecycle-guarded UPDATE match zero rows? A disallowed lifecycle
/// beats stale-version in the message because it is the non-retryable
/// condition. Shared by every guarded write (update/assignments/profile).
async fn refusal(state: &AppState, id: Uuid, editable: &[&str], hint: &str) -> ApiError {
    match fetch(state, id).await {
        Ok(current) if !editable.contains(&current.lifecycle.as_str()) => {
            ApiError::Conflict(format!(
                "a {} solution refuses this change — {hint}",
                current.lifecycle
            ))
        }
        Ok(_) => ApiError::PreconditionFailed,
        Err(err) => err,
    }
}

/// Robot assignments stay writable on draft *and* live (operational instance
/// mapping); retired solutions are fully read-only.
async fn set_assignments(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(body): Json<SetAssignments>,
) -> ApiResult<Response> {
    require_solution_write(&user)?;
    let expected = expected_version(&headers)?;
    validate_assignments(&state, &body.robot_assignments).await?;
    let row = sqlx::query_as::<_, Solution>(
        "UPDATE solutions SET
            robot_assignments = $2, version = version + 1, updated_at = now()
         WHERE id = $1 AND ($3::integer IS NULL OR version = $3)
           AND lifecycle IN ('draft', 'live')
         RETURNING *",
    )
    .bind(id)
    .bind(&body.robot_assignments)
    .bind(expected)
    .fetch_optional(&state.pool)
    .await?;
    match row {
        Some(row) => {
            crate::fleet_client::resync_running_solutions(&state.pool).await;
            Ok(json_with_version_etag(row.version, row))
        }
        None => Err(refusal(
            &state,
            id,
            &["draft", "live"],
            "a retired solution is read-only",
        )
        .await),
    }
}

/// A robot assignment row names robot instances — `{ model_id, instances:
/// [robot_instance_id] }` in every lifecycle and mode (ADR-073: simulation and
/// live differ only by address). The instances are **master-data robot
/// instances** (design ④ — the picker reads `GET /robot-instances`), so a row
/// may only name ones that exist and belong to that model; anything else would
/// persist silently and only fail at fleet sync. The retired `count` form is
/// refused: it never named a unit, so it commissioned nothing.
async fn validate_assignments(state: &AppState, value: &Value) -> ApiResult<()> {
    let Some(rows) = value.as_array() else {
        return Err(ApiError::Validation(
            "robot_assignments must be an array".to_owned(),
        ));
    };
    for (i, row) in rows.iter().enumerate() {
        let ctx = format!("robot_assignments[{i}]");
        let model_id = row
            .get("model_id")
            .and_then(Value::as_str)
            .and_then(|s| Uuid::parse_str(s).ok())
            .ok_or_else(|| {
                ApiError::Validation(format!("{ctx}.model_id must be a robot model id"))
            })?;
        let model_exists: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM robot_models WHERE id = $1)")
                .bind(model_id)
                .fetch_one(&state.pool)
                .await?;
        if !model_exists {
            return Err(ApiError::Validation(format!(
                "{ctx}.model_id `{model_id}` is not a robot model"
            )));
        }
        if row.get("count").is_some() {
            return Err(ApiError::Validation(format!(
                "{ctx}.count is retired — name the robot instances (ADR-073)"
            )));
        }
        let ids = row
            .get("instances")
            .and_then(Value::as_array)
            .filter(|ids| !ids.is_empty())
            .ok_or_else(|| {
                ApiError::Validation(format!(
                    "{ctx}.instances must name at least one robot instance"
                ))
            })?;
        for instance in ids {
            let id = instance
                .as_str()
                .and_then(|s| Uuid::parse_str(s).ok())
                .ok_or_else(|| {
                    ApiError::Validation(format!("{ctx}.instances must hold robot instance ids"))
                })?;
            let same_model: Option<bool> =
                sqlx::query_scalar("SELECT model_id = $2 FROM robot_instances WHERE id = $1")
                    .bind(id)
                    .bind(model_id)
                    .fetch_optional(&state.pool)
                    .await?;
            match same_model {
                None => {
                    return Err(ApiError::Validation(format!(
                        "{ctx}.instances: `{id}` is not a robot instance"
                    )));
                }
                Some(false) => {
                    return Err(ApiError::Validation(format!(
                        "{ctx}.instances: `{id}` is not an instance of model `{model_id}`"
                    )));
                }
                Some(true) => {}
            }
        }
    }
    Ok(())
}

/// What one reconciliation did, for the operator who asked for it.
#[derive(Debug, Serialize, ToSchema)]
pub struct SyncFleetOutcome {
    /// `false` = the fleet already had exactly this roster; nothing was done.
    pub applied: bool,
    pub added: u32,
    pub updated: u32,
    pub removed: u32,
    /// Missions still running under the roster this one replaced.
    pub deferred: u32,
}

/// Push this solution's robot roster to its fleet again (ADR-039).
///
/// Master-data saves do this on their own; this is the retry when one could
/// not reach the fleet. Before it existed the only way to re-commission a
/// running fleet was to stop and start the solution — which #127 hit for real,
/// with the solution already `Running(Live)` and the restart therefore a line
/// stoppage.
///
/// Safe to press twice: an unchanged roster is a no-op by hash.
async fn sync_fleet(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    user: AuthUser,
) -> ApiResult<Json<SyncFleetOutcome>> {
    require_solution_operate(&user)?;
    let current = fetch(&state, id).await?;
    if !is_running(&current.state) {
        return Err(ApiError::Conflict(
            "a solution that is not running has no fleet to sync — start it first".to_owned(),
        ));
    }
    match crate::fleet_client::sync_robots(&state.pool, id).await {
        Ok(Some(o)) => Ok(Json(SyncFleetOutcome {
            applied: o.applied,
            added: o.added,
            updated: o.updated,
            removed: o.removed,
            deferred: o.deferred,
        })),
        Ok(None) => Err(ApiError::Conflict(
            "no fleet is configured for this server (FLEET_GRPC_URL)".to_owned(),
        )),
        Err(e) => Err(ApiError::Conflict(e)),
    }
}

/// What one scenario push did (ADR-043).
#[derive(Debug, Serialize, ToSchema)]
pub struct SyncSimulationOutcome {
    /// `false` = the simulator already had exactly this scenario.
    pub applied: bool,
    /// Reservations now in force.
    pub reservations: u32,
}

/// Push this solution's active scenario to its order simulator again
/// (ADR-043). Saves in the simulation domain do this on their own; this is
/// the retry when one could not reach the simulator.
///
/// Gated to Developer/Administrator — the whole simulation surface is
/// (IA-Q9, #131), which is why this is not `require_solution_operate` like
/// its sync-fleet sibling: a Manager may run a solution but does not touch
/// simulation scenarios.
async fn sync_simulation(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    user: AuthUser,
) -> ApiResult<Json<SyncSimulationOutcome>> {
    require_solution_write(&user)?;
    let current = fetch(&state, id).await?;
    // Exactly `Running(Simulation)` — a live solution has no simulator to
    // sync, structurally (B33 first half).
    if current.state != "Running(Simulation)" {
        return Err(ApiError::Conflict(
            "only a solution running in simulation has a simulator to sync — start it first"
                .to_owned(),
        ));
    }
    match crate::ordersim_client::sync_simulation(&state.pool, id).await {
        Ok(Some(o)) => Ok(Json(SyncSimulationOutcome {
            applied: o.applied,
            reservations: o.reservations,
        })),
        Ok(None) => Err(ApiError::Conflict(
            "no order simulator is configured for this server (ORDER_SIM_GRPC_URL)".to_owned(),
        )),
        Err(e) => Err(ApiError::Conflict(e)),
    }
}

/// Delete — refused while running (BR-SOL-01). Promotion gates belong to the
/// solution, so they are removed in the same transaction.
async fn delete(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> ApiResult<StatusCode> {
    require_solution_write(&user)?;
    let expected = expected_version(&headers)?;
    let current = fetch(&state, id).await?;
    if expected.is_some_and(|version| version != current.version) {
        return Err(ApiError::PreconditionFailed);
    }
    if is_running(&current.state) {
        return Err(ApiError::Conflict(
            "cannot delete a running solution".to_owned(),
        ));
    }
    // ADR-022: deleting the live solution would silently drop the map's
    // single live "관제 연결" — switch live to another solution first.
    if current.lifecycle == "live" {
        return Err(ApiError::Conflict(
            "cannot delete the live solution — promote another solution first".to_owned(),
        ));
    }
    let mut tx = state.pool.begin().await?;
    sqlx::query("DELETE FROM promotion_gates WHERE solution_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    // Pin the version we inspected so a concurrent update between the fetch
    // and this DELETE surfaces as 412 instead of silently removing newer state.
    let result = sqlx::query("DELETE FROM solutions WHERE id = $1 AND version = $2")
        .bind(id)
        .bind(current.version)
        .execute(&mut *tx)
        .await?;
    if result.rows_affected() == 0 {
        tx.rollback().await?;
        return Err(stale_or_missing(&state.pool, SPEC.table, id).await);
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Start — `Created`/`Stopped`/`Error` -> running. `Running(Live)` eligibility
/// is the promotion axis itself: only a `live` solution runs live, and
/// promotion (the gate) is the only way there — gate rows are audit records,
/// not a separate authorization bit (#092 Sage review). Retired solutions are
/// archives and cannot start.
async fn start(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    user: AuthUser,
    ip: ClientIp,
    headers: HeaderMap,
) -> ApiResult<Response> {
    require_solution_operate(&user)?;
    let expected = expected_version(&headers)?;
    let current = fetch(&state, id).await?;
    if is_running(&current.state) {
        return Err(ApiError::Conflict("solution is already running".to_owned()));
    }
    if current.lifecycle == "retired" {
        return Err(ApiError::Conflict(
            "a retired solution cannot start — promote it back to live first".to_owned(),
        ));
    }

    let target = if current.lifecycle == "live" {
        "Running(Live)"
    } else {
        if current.environment_profile == "LIVE" {
            return Err(ApiError::Validation(
                "a LIVE-profile solution must pass the promotion gate first (promote it to live)"
                    .to_owned(),
            ));
        }
        // ADR-070 결정 2 — starting in simulation mode *is* starting the two
        // simulators, so a solution that names neither has nothing to start.
        // The concept design says the same in one parenthesis (§8.2 Step 5:
        // "시뮬레이션 모드를 위해 주행 시뮬레이션 SW 가 솔루션에 등록되어 있어야 한다").
        // Naming what is missing beats a generic refusal: the operator fixes one
        // field, not two.
        let missing: Vec<&str> = [
            current
                .sim_order_sw_instance_id
                .is_none()
                .then_some("오더 시뮬레이터"),
            current
                .sim_robot_sw_instance_id
                .is_none()
                .then_some("로봇 시뮬레이터"),
        ]
        .into_iter()
        .flatten()
        .collect();
        if !missing.is_empty() {
            return Err(ApiError::Validation(format!(
                "시뮬레이션 모드로 시작하려면 {} 를 솔루션에 지정해야 합니다 — \
                 솔루션 시작이 그 소프트웨어를 켭니다 (ADR-070)",
                missing.join(" · ")
            )));
        }
        "Running(Simulation)"
    };

    // State change + its audit row commit together — a bookkeeping failure
    // must not report 500 for a transition that already happened.
    let mut tx = state.pool.begin().await?;
    let Some(row) = set_state(&mut tx, id, target, expected).await? else {
        tx.rollback().await?;
        return Err(transition_refusal(&state, id, expected).await);
    };
    audit::record(
        &mut *tx,
        user.user_id,
        "solution.start",
        "solution",
        id,
        serde_json::json!({ "from": current.state, "to": target }),
        ip.0.as_deref(),
    )
    .await?;
    tx.commit().await?;

    // Starting the solution is what starts the fleet, so the robots the
    // operator declared go with it (ADR-038). After the commit: a fleet that
    // learned robots for a start that then failed is worse than one told twice
    // — `InitFleet` is idempotent, a phantom commissioning is not.
    match crate::fleet_client::commission_robots(&state.pool, id).await {
        Ok(Some(count)) => tracing::info!(solution = %id, count, "commissioned robots"),
        Ok(None) => {}
        Err(e) => return Err(ApiError::Conflict(format!("solution started, but {e}"))),
    }

    // A simulation start carries its scenario (ADR-043, #133 Master 확인 —
    // "시뮬레이션 솔루션일 경우 주문 시뮬레이터한테 전송하여 시작"). Same
    // stance as commissioning: a simulator left running last week's scenario
    // for a start that reported success would be a lie.
    if target == "Running(Simulation)" {
        match crate::ordersim_client::sync_simulation(&state.pool, id).await {
            Ok(Some(o)) => tracing::info!(
                solution = %id,
                applied = o.applied,
                reservations = o.reservations,
                "pushed the simulation scenario"
            ),
            Ok(None) => {}
            Err(e) => return Err(ApiError::Conflict(format!("solution started, but {e}"))),
        }
    }

    // Transitions bump `version`, so the response carries the fresh ETag —
    // without it the client's optimistic-lock cache went stale after every
    // start/stop/profile change (#093 Sage, TASK-154 ⑥).
    Ok(json_with_version_etag(row.version, row))
}

/// Stop — any state -> `Stopped` (idempotent).
async fn stop(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    user: AuthUser,
    ip: ClientIp,
    headers: HeaderMap,
) -> ApiResult<Response> {
    require_solution_operate(&user)?;
    let expected = expected_version(&headers)?;
    // Surface 404 for an unknown id rather than silently updating zero rows.
    let current = fetch(&state, id).await?;
    // Idempotent no-op: already stopped — do not bump `version` (#101 Sage:
    // a semantic no-op was invalidating every other client's cached ETag).
    // The If-Match still gets an honest answer against the current version.
    if current.state == "Stopped" {
        if expected.is_some_and(|version| version != current.version) {
            return Err(ApiError::PreconditionFailed);
        }
        return Ok(json_with_version_etag(current.version, current));
    }
    let mut tx = state.pool.begin().await?;
    let Some(row) = set_state(&mut tx, id, "Stopped", expected).await? else {
        tx.rollback().await?;
        return Err(transition_refusal(&state, id, expected).await);
    };
    audit::record(
        &mut *tx,
        user.user_id,
        "solution.stop",
        "solution",
        id,
        serde_json::json!({ "from": current.state, "to": "Stopped" }),
        ip.0.as_deref(),
    )
    .await?;
    tx.commit().await?;

    // Stopping the solution is what stops the simulator — the other half of
    // ADR-070 결정 3. Without this the simulator keeps publishing against a
    // solution that is no longer running (#198 실기동: 정지 뒤에도 `running=true`
    // · 예약 1). Only a simulation run has a scenario out there; a live one
    // never reached the simulator in the first place.
    if current.state == "Running(Simulation)" {
        match crate::ordersim_client::release_simulation(id).await {
            Ok(Some(o)) => tracing::info!(
                solution = %id,
                applied = o.applied,
                "took the simulation scenario back"
            ),
            Ok(None) => {}
            Err(e) => return Err(ApiError::Conflict(format!("solution stopped, but {e}"))),
        }
    }

    Ok(json_with_version_etag(row.version, row))
}

/// Change the environment profile — only while not running (BR-SOL-02) and
/// only on a draft: a live solution's profile is coupled to the promotion
/// axis (promote sets LIVE), and retired solutions are read-only (#092).
async fn set_profile(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(body): Json<SetProfile>,
) -> ApiResult<Response> {
    require_solution_write(&user)?;
    let expected = expected_version(&headers)?;
    if !valid_profile(&body.profile) {
        return Err(ApiError::Validation(format!(
            "invalid environment_profile: {}",
            body.profile
        )));
    }
    let current = fetch(&state, id).await?;
    if is_running(&current.state) {
        return Err(ApiError::Conflict(
            "cannot change environment profile while running".to_owned(),
        ));
    }
    // Going LIVE clears the simulators rather than refusing (ADR-070 결정 2):
    // the operator's instruction is unambiguous — this solution is live now —
    // and making them undo two other fields first would be ceremony. The other
    // direction is the one that must be explicit, so `update` refuses instead.
    let row = sqlx::query_as::<_, Solution>(
        "UPDATE solutions SET environment_profile = $2,
            sim_order_sw_instance_id = CASE WHEN $2 = 'LIVE' THEN NULL ELSE sim_order_sw_instance_id END,
            sim_robot_sw_instance_id = CASE WHEN $2 = 'LIVE' THEN NULL ELSE sim_robot_sw_instance_id END,
            version = version + 1, updated_at = now()
         WHERE id = $1 AND lifecycle = 'draft'
           AND ($3::integer IS NULL OR version = $3)
         RETURNING *",
    )
    .bind(id)
    .bind(&body.profile)
    .bind(expected)
    .fetch_optional(&state.pool)
    .await?;
    match row {
        Some(row) => Ok(json_with_version_etag(row.version, row)),
        None => Err(refusal(
            &state,
            id,
            &["draft"],
            "the profile is managed by the promotion axis after draft",
        )
        .await),
    }
}

/// Clone — ADR-020 "재사용 = 복사": keep the background pin (map + version),
/// deep-copy the owned composition (assignments, policy, SW pins), and start
/// the copy as a fresh draft. The world pack is **not** copied (ADR-067
/// 결정 2): it is a promotion output, and the clone has not been promoted.
async fn clone_solution(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    user: AuthUser,
    ip: ClientIp,
    Json(body): Json<CloneSolution>,
) -> ApiResult<(StatusCode, Json<Solution>)> {
    require_solution_write(&user)?;
    let source = fetch(&state, id).await?;
    let name = body
        .name
        .unwrap_or_else(|| format!("{} (copy)", source.name));
    let mut tx = state.pool.begin().await?;
    // The simulators are deliberately not copied (ADR-070 · ADR-043): one
    // simulator instance binds to one solution, so a clone that inherited them
    // would name software already spoken for — and the copy would look ready to
    // start when it is not. The clone names its own.
    let row = sqlx::query_as::<_, Solution>(
        "INSERT INTO solutions
            (name, map_id, robot_assignments, policy_json,
             sw_package_ids, environment_profile, map_version_id,
             organization_id, work_instruction_ids, job_template_ids, payload_ids)
         VALUES ($1, $2, $3, $4, $5, 'SIMULATION', $6, $7, $8, $9, $10)
         RETURNING *",
    )
    .bind(&name)
    .bind(source.map_id)
    .bind(&source.robot_assignments)
    .bind(&source.policy_json)
    .bind(&source.sw_package_ids)
    .bind(source.map_version_id)
    // 조직 · 선언은 정의의 일부라 복사된다 (ADR-020 축 2 = 배경 핀 유지 + 나머지
    // deep copy). 핀은 복사하지 않는다 — 승격 산출물이고, 복사본은 초안으로 난다.
    .bind(source.organization_id)
    .bind(&source.work_instruction_ids)
    .bind(&source.job_template_ids)
    .bind(&source.payload_ids)
    .fetch_one(&mut *tx)
    .await?;
    // ADR-020 축 2: clone = 배경 핀 유지 + **나머지 deep copy**, and the overlay
    // is the solution's own geometry. Copying it in the same transaction keeps
    // a clone from starting life with an empty layout — which, since A3 (#106)
    // made Layout Integrity re-check the overlay, would also make the clone
    // unpromotable (surfaced by the browser E2E, #107).
    sqlx::query(
        "INSERT INTO overlays (solution_id, data)
         SELECT $1, data FROM overlays WHERE solution_id = $2",
    )
    .bind(row.id)
    .bind(source.id)
    .execute(&mut *tx)
    .await?;
    audit::record(
        &mut *tx,
        user.user_id,
        "solution.clone",
        "solution",
        row.id,
        serde_json::json!({ "source_id": source.id, "source_name": source.name }),
        ip.0.as_deref(),
    )
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(row)))
}

/// What the three MS-006 checks record until their engines exist — screen words
/// only, no work-item id (the client shows this string as is).
const NO_ENGINE: &str = "시뮬레이션 엔진이 아직 없어 검사하지 않았습니다";

/// The layout side of the gate (ADR-075 items `route_connected` and
/// `background_assembles`), plus the assembled pack when everything held —
/// the very pack promotion stores (ADR-067).
async fn layout_checks(state: &AppState, current: &Solution, id: Uuid) -> ApiResult<LayoutVerdict> {
    let overlay_data = enriched_overlay(state, id).await?;
    // (b) a saved overlay whose geometry still passes structural validation
    // (A3 — #106): rules tightened after it was written must not let it go live.
    let overlay_ok = overlay_data
        .as_ref()
        .is_some_and(|data| super::overlays::validate(data).is_ok());
    // (c) the route graph actually connects (D3). Structural validation
    // only proves each link points at a node that exists; a layout can pass
    // it and still strand a robot in a corner nothing routes back out of.
    // Checked here rather than at save time because a graph under
    // construction is disconnected by definition.
    let route_defect = overlay_data
        .as_ref()
        .filter(|_| overlay_ok)
        .and_then(super::overlays::route_graph_defect);
    let route = if !overlay_ok {
        CheckResult::skipped(
            gate_catalog::ROUTE_CONNECTED,
            "오버레이가 먼저 구조 검증을 통과해야 합니다",
        )
    } else if let Some(defect) = &route_defect {
        CheckResult::failed(gate_catalog::ROUTE_CONNECTED, defect.clone())
    } else {
        CheckResult::passed(gate_catalog::ROUTE_CONNECTED)
    };
    // (a) ADR-067: the pinned background version is published and the
    // overlay assembles into a World IR on top of it (dry-run of the very
    // pack promotion will store). Only attempted once (b)/(c) hold — their
    // detail is the more actionable one when they do not.
    let (assembly, assembled) = match overlay_data.as_ref() {
        None => (
            CheckResult::failed(
                gate_catalog::BACKGROUND_ASSEMBLES,
                "오버레이가 없습니다 — 레이아웃을 그려야 승격할 수 있습니다",
            ),
            None,
        ),
        Some(_) if !overlay_ok => (
            CheckResult::failed(
                gate_catalog::BACKGROUND_ASSEMBLES,
                "오버레이가 구조 검증을 통과하지 못했습니다 — 편집기에서 다시 저장해 확인하십시오",
            ),
            None,
        ),
        Some(_) if route_defect.is_some() => (
            CheckResult::skipped(
                gate_catalog::BACKGROUND_ASSEMBLES,
                "경로 그래프가 이어져야 조립을 시도합니다",
            ),
            None,
        ),
        Some(data) => match assemble_pack(state, current, data).await? {
            Ok(pack) => (
                CheckResult::passed(gate_catalog::BACKGROUND_ASSEMBLES),
                Some(pack),
            ),
            Err(reason) => (
                CheckResult::failed(gate_catalog::BACKGROUND_ASSEMBLES, reason),
                None,
            ),
        },
    };
    Ok(LayoutVerdict {
        route,
        assembly,
        assembled,
        overlay: overlay_data.filter(|_| overlay_ok),
    })
}

/// What [`layout_checks`] found.
struct LayoutVerdict {
    route: CheckResult,
    assembly: CheckResult,
    assembled: Option<super::world_ir::Assembled>,
    /// The enriched overlay when it passed structural validation — the input
    /// of the field checks (`gate_checks`); `None` makes them `skipped`.
    overlay: Option<Value>,
}

/// The S1 · S3 · S4 field checks (TASK-165): the roster, the chargers, the
/// swap stations' spares, the declared payloads, the route graph's finer
/// defects, the wait spots, the ports and the declared job templates' targets.
async fn field_checks(
    state: &AppState,
    current: &Solution,
    overlay: Option<&Value>,
) -> ApiResult<Vec<CheckResult>> {
    let (charger_count, swap_stations) = match overlay {
        Some(data) => (
            charger_count(state, data).await?,
            swap_stations(state, data).await?,
        ),
        None => (0, Vec::new()),
    };
    let skeletons = declared_skeletons(state, &current.job_template_ids).await?;
    let charger_ratio = super::settings::charger_ratio(&state.pool).await?;
    let (payloads, payloads_missing) = declared_payloads(state, &current.payload_ids).await?;
    let (robots, models) = assigned_envelopes(state, &current.robot_assignments).await?;
    let mut checks = super::gate_checks::evaluate(&super::gate_checks::Inputs {
        assignments: &current.robot_assignments,
        overlay,
        charger_count,
        charger_ratio,
        skeletons: &skeletons,
        payloads: &payloads,
        payloads_missing,
        models: &models,
        swap_stations: &swap_stations,
    });
    // S2 geometry — the assigned models' envelopes, loaded with what the
    // solution declares it carries (S3), against the drawing, with the pinned
    // background's walls for lane widths nobody typed in.
    let robots = super::gate_geometry::loaded(robots, &payloads);
    let walls = match (overlay, current.map_version_id) {
        (Some(_), Some(version_id)) => {
            super::map_versions::structure_segments(state, current.map_id, version_id).await?
        }
        _ => None,
    };
    checks.extend(super::gate_geometry::evaluate(
        &super::gate_geometry::Inputs {
            overlay,
            robots: &robots,
            walls: walls.as_deref(),
        },
    ));
    Ok(checks)
}

/// `(id, name, width_mm, depth_mm, drive, turning_radius_mm, robot_kind,
/// payload_slots, runtime_min, charge_time_min)` of one robot model.
type EnvelopeRow = (
    Uuid,
    String,
    Option<i32>,
    Option<i32>,
    Option<String>,
    Option<i32>,
    String,
    Value,
    Option<i32>,
    Option<i32>,
);

/// `(name, handling, length_mm, width_mm)` of one payload type.
type PayloadRow = (String, Option<String>, Option<i32>, Option<i32>);

/// The declared payload types that exist, in metres, and how many declared
/// ids resolve to nothing (a type deleted from under the declaration — the
/// 0078 guard refuses that, so this is a belt for a broken brace).
async fn declared_payloads(
    state: &AppState,
    declared: &Value,
) -> ApiResult<(Vec<super::gate_checks::DeclaredPayload>, usize)> {
    let mut ids: Vec<Uuid> = declared
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .filter_map(|s| Uuid::parse_str(s).ok())
                .collect()
        })
        .unwrap_or_default();
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() {
        return Ok((Vec::new(), 0));
    }
    let rows: Vec<PayloadRow> = sqlx::query_as(
        "SELECT name, handling, length_mm, width_mm FROM payloads WHERE id = ANY($1) ORDER BY name",
    )
    .bind(&ids)
    .fetch_all(&state.pool)
    .await?;
    let missing = ids.len().saturating_sub(rows.len());
    let metres = |mm: Option<i32>| mm.map(|v| f64::from(v) / 1000.0);
    Ok((
        rows.into_iter()
            .map(
                |(name, handling, length, width)| super::gate_checks::DeclaredPayload {
                    name,
                    handling,
                    length_m: metres(length),
                    width_m: metres(width),
                },
            )
            .collect(),
        missing,
    ))
}

/// The roster's models as envelopes in metres plus their handling facts —
/// one per distinct model.
async fn assigned_envelopes(
    state: &AppState,
    assignments: &Value,
) -> ApiResult<(
    Vec<super::gate_geometry::RobotEnvelope>,
    Vec<super::gate_checks::AssignedModel>,
)> {
    // Units per model — a model may appear on several roster rows.
    let mut units: HashMap<Uuid, usize> = HashMap::new();
    for row in assignments.as_array().into_iter().flatten() {
        let Some(id) = row
            .get("model_id")
            .and_then(Value::as_str)
            .and_then(|s| Uuid::parse_str(s).ok())
        else {
            continue;
        };
        let n = row
            .get("instances")
            .and_then(Value::as_array)
            .map_or(0, Vec::len);
        *units.entry(id).or_default() += n;
    }
    let ids: Vec<Uuid> = units.keys().copied().collect();
    if ids.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    let rows: Vec<EnvelopeRow> = sqlx::query_as(
        "SELECT id, name, width_mm, depth_mm, drive, turning_radius_mm, robot_kind, payload_slots,
                runtime_min, charge_time_min
         FROM robot_models WHERE id = ANY($1) ORDER BY name",
    )
    .bind(&ids)
    .fetch_all(&state.pool)
    .await?;
    let metres = |mm: Option<i32>| mm.map(|v| f64::from(v) / 1000.0);
    let mut envelopes = Vec::with_capacity(rows.len());
    let mut models = Vec::with_capacity(rows.len());
    for (id, name, width, depth, drive, radius, kind, slots, runtime, charge) in rows {
        // A stored slot array always deserializes (the write validated it);
        // a row older than the column reads as no slots.
        let slots: probe_world::CellArray = serde_json::from_value(slots).unwrap_or_default();
        envelopes.push(super::gate_geometry::RobotEnvelope {
            name: name.clone(),
            width_m: metres(width),
            depth_m: metres(depth),
            drive,
            turning_radius_m: metres(radius),
            kind: kind.clone(),
            slot_rows: slots.rows,
            slot_cols: slots.cols,
        });
        models.push(super::gate_checks::AssignedModel {
            name,
            kind,
            slots: slots.enabled_count(),
            units: units.get(&id).copied().unwrap_or(0),
            runtime_min: runtime,
            charge_time_min: charge,
        });
    }
    Ok((envelopes, models))
}

/// Enabled charger placements: registered units of the `Charger` kind plus
/// generic placements typed as one (a site that has not picked a vendor yet).
async fn charger_count(state: &AppState, overlay: &Value) -> ApiResult<usize> {
    let empty = Vec::new();
    let placements = overlay
        .get("equipments")
        .and_then(Value::as_array)
        .unwrap_or(&empty);
    let mut generic = 0usize;
    let mut refs = Vec::new();
    for placement in placements
        .iter()
        .filter(|e| e.get("enabled").and_then(Value::as_bool).unwrap_or(true))
    {
        match placement
            .get("equipment_id")
            .and_then(Value::as_str)
            .and_then(|s| Uuid::parse_str(s).ok())
        {
            Some(id) => refs.push(id),
            None => {
                if placement
                    .get("equipment_type")
                    .and_then(Value::as_str)
                    .is_some_and(|kind| kind.eq_ignore_ascii_case("charger"))
                {
                    generic += 1;
                }
            }
        }
    }
    if refs.is_empty() {
        return Ok(generic);
    }
    let units: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM equipment_rows
         WHERE id = ANY($1) AND lower(equipment_type) = 'charger'",
    )
    .bind(&refs)
    .fetch_one(&state.pool)
    .await?;
    Ok(generic + usize::try_from(units).unwrap_or(0))
}

/// Enabled swap-station placements: registered `SwapStation` units with the
/// spares their type spec declares (a unit's `properties` may override), plus
/// generic placements typed as one, whose spares nobody can know yet.
async fn swap_stations(
    state: &AppState,
    overlay: &Value,
) -> ApiResult<Vec<super::gate_checks::SwapStation>> {
    let empty = Vec::new();
    let placements = overlay
        .get("equipments")
        .and_then(Value::as_array)
        .unwrap_or(&empty);
    let mut out = Vec::new();
    let mut refs = Vec::new();
    for placement in placements
        .iter()
        .filter(|e| e.get("enabled").and_then(Value::as_bool).unwrap_or(true))
    {
        match placement
            .get("equipment_id")
            .and_then(Value::as_str)
            .and_then(|s| Uuid::parse_str(s).ok())
        {
            Some(id) => refs.push(id),
            None => {
                if placement
                    .get("equipment_type")
                    .and_then(Value::as_str)
                    .is_some_and(|kind| kind.eq_ignore_ascii_case("swapstation"))
                {
                    let label = placement
                        .get("label")
                        .and_then(Value::as_str)
                        .unwrap_or("교체장치 (개체 미지정)");
                    out.push(super::gate_checks::SwapStation {
                        name: label.to_owned(),
                        spares: None,
                    });
                }
            }
        }
    }
    if refs.is_empty() {
        return Ok(out);
    }
    let rows: Vec<(String, Option<i64>)> = sqlx::query_as(
        "SELECT e.name,
                COALESCE((e.properties ->> 'spare_batteries')::bigint,
                         (t.spec ->> 'spare_batteries')::bigint)
         FROM equipments e JOIN equipment_types t ON t.id = e.type_id
         WHERE e.id = ANY($1) AND lower(t.kind) = 'swapstation'
         ORDER BY e.name",
    )
    .bind(&refs)
    .fetch_all(&state.pool)
    .await?;
    out.extend(
        rows.into_iter()
            .map(|(name, spares)| super::gate_checks::SwapStation {
                name,
                spares: spares.and_then(|n| u32::try_from(n).ok()),
            }),
    );
    Ok(out)
}

/// The declared job templates' skeletons by name — whose literal step targets
/// the gate resolves against the layout. Read at the head: a re-promoted
/// retired solution pins again at promotion time (ADR-065), so the head is
/// what it would run.
async fn declared_skeletons(state: &AppState, declared: &Value) -> ApiResult<Vec<(String, Value)>> {
    let ids: Vec<Uuid> = declared
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .filter_map(|s| Uuid::parse_str(s).ok())
                .collect()
        })
        .unwrap_or_default();
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    Ok(sqlx::query_as::<_, (String, Value)>(
        "SELECT name, mission_skeleton FROM job_templates WHERE id = ANY($1) ORDER BY name",
    )
    .bind(&ids)
    .fetch_all(&state.pool)
    .await?)
}

/// Every catalogue verdict for `current` — catalogue order, the solution's
/// waivers applied — plus what promotion stores when the gate passes.
async fn evaluate_gate(
    state: &AppState,
    current: &Solution,
    id: Uuid,
) -> ApiResult<(
    Vec<CheckResult>,
    Option<super::world_ir::Assembled>,
    PromotionPins,
)> {
    // The layout checks share one overlay read; the pin checks are independent
    // reads — evaluate them concurrently (TASK-154 ⑤); the MS-006 engines slot
    // in as further join arms.
    let (layout, sw_pins_ok, (pins, pins_ok)) = tokio::try_join!(
        layout_checks(state, current, id),
        sw_pins_exist(state, current.sw_package_ids.as_ref()),
        promotion_pins_for(state, current)
    )?;
    let LayoutVerdict {
        route,
        assembly,
        assembled,
        overlay,
    } = layout;
    let mut checks = field_checks(state, current, overlay.as_ref()).await?;
    // One item asks "does every pin resolve?" across all five domains —
    // SW package · protocol · work instruction · job template · SW release.
    let pins_check = if sw_pins_ok && pins_ok {
        CheckResult::passed(gate_catalog::PINS_RESOLVE)
    } else {
        CheckResult::failed(
            gate_catalog::PINS_RESOLVE,
            "핀된 소프트웨어 · 규약 · 작업지시서 · 작업양식 · 릴리즈 중 해석되지 않는 것이 있습니다",
        )
    };
    checks.extend([
        route,
        assembly,
        pins_check,
        CheckResult::skipped(gate_catalog::REPLAY, NO_ENGINE),
        CheckResult::skipped(gate_catalog::BENCHMARK, NO_ENGINE),
        CheckResult::skipped(gate_catalog::CONTRACT, NO_ENGINE),
    ]);
    gate_catalog::sort_by_catalog(&mut checks);
    // The solution's own exceptions (ADR-075 결정 4) turn a failure into
    // `waived`; the failure's detail stays on record next to the reason.
    gate_catalog::apply_waivers(&mut checks, &waivers_of(current));
    Ok((checks, assembled, pins))
}

/// Promote — evaluate the gate catalogue server-side (ADR-075), persist the
/// gate record, and (when it passes) atomically switch the map's live
/// solution: the current live one retires, this one goes live. Promoting a
/// retired solution is the rollback path. Administrator only (#092).
///
/// Check evaluation today ([`evaluate_gate`]):
/// - the layout pair — `route_connected` (strongly connected enabled graph,
///   D3 — #108, with the defect named by node) and `background_assembles`
///   (pinned background version published + the overlay assembles into a
///   World IR, ADR-067; a structural re-validation on the way, A3 — #106);
/// - the S1 field checks (`gate_checks`) — roster, chargers, link defects,
///   port reachability, RF protocol, job-template targets;
/// - `pins_resolve`: every pinned SW package id exists, and every protocol ·
///   work-instruction · job-template · release pin resolves (ADR-063 결정 6);
/// - `replay` / `benchmark` / `contract`: recorded `skipped` — their engines are
///   MS-006 scope; they gain teeth as those land, without an API change.
///
/// Each verdict is one catalogue item (`gate_catalog`); the solution's
/// `gate_waivers` turn a failure into `waived`.
async fn promote(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    user: AuthUser,
    ip: ClientIp,
    Json(body): Json<PromoteRequest>,
) -> ApiResult<Json<PromoteOutcome>> {
    require_administrator(&user)?;
    require_force_reason(body.force_approved, body.force_reason.as_ref())?;

    let current = fetch(&state, id).await?;
    if current.lifecycle == "live" {
        return Err(ApiError::Conflict("solution is already live".to_owned()));
    }
    if is_running(&current.state) {
        return Err(ApiError::Conflict(
            "stop the solution before promoting".to_owned(),
        ));
    }

    let (checks, assembled, pins) = evaluate_gate(&state, &current, id).await?;

    let checks = NewGate {
        checks,
        force_approved: body.force_approved,
        force_reason: body.force_reason,
        approved_by: Some(user.user_id),
    };
    // Single pass definition shared with the manual gate endpoint — an inline
    // formula here would silently diverge (#092 Sage review).
    let passes = checks.passes();

    let mut tx = state.pool.begin().await?;
    let gate = insert_gate(&mut *tx, id, &checks, passes).await?;
    if !passes {
        // Keep the failed attempt on record, but no transition happens.
        tx.commit().await?;
        return Ok(Json(PromoteOutcome {
            promoted: false,
            solution: current,
            gate,
        }));
    }

    // ADR-067 결정 2: promotion writes the artifact. Same content = same hash =
    // the existing row is reused (never a 409 here). A *forced* promotion whose
    // gate (a) failed has nothing to store — the hash stays NULL and the gate
    // row on record says why; that is the one live shape without a pack.
    let world_pack_hash = match &assembled {
        Some(pack) => Some(super::world_packs::store(&mut *tx, current.map_id, pack).await?),
        None => None,
    };
    let promoted = switch_live(
        &mut tx,
        &user,
        &ip,
        &current,
        &gate,
        &pins,
        world_pack_hash.as_deref(),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(PromoteOutcome {
        promoted: true,
        solution: promoted,
        gate,
    }))
}

/// The live switch (ADR-020): retire the map's current live solution (if
/// any), then set `current` live. Runs inside the caller's transaction; the
/// partial unique index backstops races.
async fn switch_live(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user: &AuthUser,
    ip: &ClientIp,
    current: &Solution,
    gate: &PromotionGate,
    pins: &PromotionPins,
    world_pack_hash: Option<&str>,
) -> ApiResult<Solution> {
    // A running live solution must be stopped before it can be switched out —
    // retiring it mid-run would leave a retired-but-Running(Live) orphan the
    // UI can no longer stop, and two live executions on one map (#092 Sage
    // review). Atomic runtime switchover is Fleet (MS-005+) territory.
    let displaced_running: Option<String> = sqlx::query_scalar(
        "SELECT state FROM solutions
         WHERE map_id = $1 AND lifecycle = 'live' AND id <> $2
         FOR UPDATE",
    )
    .bind(current.map_id)
    .bind(current.id)
    .fetch_optional(&mut **tx)
    .await?;
    if displaced_running.as_deref().is_some_and(is_running) {
        return Err(ApiError::Conflict(
            "the current live solution is running — stop it before switching live".to_owned(),
        ));
    }
    let displaced: Option<Uuid> = sqlx::query_scalar(
        "UPDATE solutions SET lifecycle = 'retired', version = version + 1, updated_at = now()
         WHERE map_id = $1 AND lifecycle = 'live' AND id <> $2
         RETURNING id",
    )
    .bind(current.map_id)
    .bind(current.id)
    .fetch_optional(&mut **tx)
    .await?;
    let promoted = sqlx::query_as::<_, Solution>(
        "UPDATE solutions SET lifecycle = 'live', environment_profile = 'LIVE',
            protocol_pins = $2, world_pack_hash = COALESCE($3, world_pack_hash),
            work_instruction_pins = $4, job_template_pins = $5,
            sw_release_pins = $6,
            version = version + 1, updated_at = now()
         WHERE id = $1
         RETURNING *",
    )
    .bind(current.id)
    .bind(&pins.protocol)
    .bind(world_pack_hash)
    .bind(&pins.work_instruction)
    .bind(&pins.job_template)
    .bind(&pins.sw_release)
    .fetch_one(&mut **tx)
    .await?;
    // ADR-068 결정 5ⓐ — the operational overrides follow the site, not the
    // solution row: a repair that is not finished is still not finished under
    // the new design, so the incoming live solution inherits what the outgoing
    // one had turned off. They move rather than copy — a retired solution's
    // overrides would read as a second "지금 꺼진 것" list nobody can act on.
    // Rows whose object the new drawing lacks are dropped on the way (A3).
    let carried = match displaced {
        Some(from) => {
            super::solution_overrides::carry_across_promotion(tx, from, current.id).await?
        }
        None => super::solution_overrides::Carried::default(),
    };
    audit::record(
        &mut **tx,
        user.user_id,
        "solution.promote",
        "solution",
        current.id,
        serde_json::json!({
            "from": current.lifecycle,
            "gate_id": gate.id,
            "forced": gate.force_approved,
            "displaced": displaced,
            // How many overrides came across — the promotion record answers
            // "why is that link still off?" without a second query — and which
            // ones the new drawing had no object for, reason included, so
            // "what happened to the off I set?" has an answer too.
            "overrides_carried": carried.kept,
            "overrides_dropped": carried.dropped,
        }),
        ip.0.as_deref(),
    )
    .await?;
    if let Some(displaced) = displaced {
        audit::record(
            &mut **tx,
            user.user_id,
            "solution.retire",
            "solution",
            displaced,
            serde_json::json!({ "displaced_by": current.id }),
            ip.0.as_deref(),
        )
        .await?;
    }
    Ok(promoted)
}

/// Whether every id pinned in `sw_package_ids` exists. An empty/absent pin
/// list is vacuously compatible; a malformed entry (non-UUID) fails the check.
async fn sw_pins_exist(state: &AppState, pins: Option<&Value>) -> ApiResult<bool> {
    let Some(Value::Array(items)) = pins else {
        return Ok(true);
    };
    if items.is_empty() {
        return Ok(true);
    }
    let mut ids = Vec::with_capacity(items.len());
    for item in items {
        match item.as_str().and_then(|s| Uuid::parse_str(s).ok()) {
            Some(id) => ids.push(id),
            None => return Ok(false),
        }
    }
    // Canonicalize before the query so the count comparison below never
    // depends on later mutation (duplicate pins would otherwise under-count).
    ids.sort_unstable();
    ids.dedup();
    let found: i64 =
        sqlx::query_scalar("SELECT COUNT(DISTINCT id) FROM sw_packages WHERE id = ANY($1)")
            .bind(&ids)
            .fetch_one(&state.pool)
            .await?;
    Ok(found == i64::try_from(ids.len()).unwrap_or(i64::MAX))
}

/// The protocol pins this promotion writes, and whether they all resolve
/// (ADR-063 결정 6). A **draft** pins every protocol its overlay references,
/// at the protocol's head version — a protocol edited after this point
/// becomes a new version and the pin keeps the old one. A **retired**
/// solution (rollback) keeps the pins it went live with; resolution then
/// means every `{protocol_id, version}` still has its snapshot row.
async fn protocol_pins_for(state: &AppState, current: &Solution) -> ApiResult<(Value, bool)> {
    if current.lifecycle == "draft" {
        // 보강본이어야 한다 — 규약은 배치된 개체의 포트가 들고(ADR-063 Amendment 1
        // 결정 8) 저장본에는 없으므로, 저장본을 세면 핀이 늘 빈 배열로 선다.
        let overlay = enriched_overlay(state, current.id).await?;
        let ids = overlay
            .as_ref()
            .map(super::overlays::referenced_protocol_ids)
            .unwrap_or_default();
        if ids.is_empty() {
            return Ok((serde_json::json!([]), true));
        }
        let heads: Vec<(Uuid, i32)> =
            sqlx::query_as("SELECT id, version FROM protocols WHERE id = ANY($1) ORDER BY id")
                .bind(&ids)
                .fetch_all(&state.pool)
                .await?;
        let pins: Vec<Value> = heads
            .iter()
            .map(|(id, version)| serde_json::json!({ "protocol_id": id, "version": version }))
            .collect();
        return Ok((Value::Array(pins), heads.len() == ids.len()));
    }
    let pins = current.protocol_pins.clone();
    let Some(items) = pins.as_array() else {
        return Ok((serde_json::json!([]), false));
    };
    for pin in items {
        let id = pin
            .get("protocol_id")
            .and_then(Value::as_str)
            .and_then(|s| Uuid::parse_str(s).ok());
        let version = pin.get("version").and_then(Value::as_i64);
        let (Some(id), Some(version)) = (id, version) else {
            return Ok((pins, false));
        };
        let resolves: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM protocol_versions WHERE protocol_id = $1 AND version = $2)",
        )
        .bind(id)
        .bind(i32::try_from(version).unwrap_or(i32::MAX))
        .fetch_one(&state.pool)
        .await?;
        if !resolves {
            return Ok((pins, false));
        }
    }
    Ok((pins, true))
}

/// Which tables one master-data domain's 선언 → 핀 rule reads.
#[derive(Clone, Copy)]
struct MasterPinSpec {
    /// The head row — a draft reads its 머리 버전 here.
    head_table: &'static str,
    /// The snapshot table — a non-draft pin is checked against it.
    version_table: &'static str,
    /// The column naming the head, and the key inside a pin object. Same word.
    id_key: &'static str,
}

const WORK_INSTRUCTION_PINS: MasterPinSpec = MasterPinSpec {
    head_table: "work_instruction_packs",
    version_table: "work_instruction_versions",
    id_key: "pack_id",
};

const JOB_TEMPLATE_PINS: MasterPinSpec = MasterPinSpec {
    head_table: "job_templates",
    version_table: "job_template_versions",
    id_key: "template_id",
};

/// 선언 → 핀, shared by work instructions and job templates (TASK-162 ⓑ).
///
/// A draft freezes **what it declares now, at each head's current version** —
/// the same move `protocol_pins_for` makes from overlay references, at the same
/// moment (promotion). A non-draft carries the pins it already froze: a live
/// definition is immutable (ADR-020), so all that happens here is re-checking
/// that each pin still resolves.
///
/// The second value answers *"does everything pinned exist?"* and feeds the
/// `compatibility` gate, exactly as the protocol and SW pins do.
async fn master_pins_for(
    state: &AppState,
    lifecycle: &str,
    declared: &Value,
    pins: &Value,
    spec: MasterPinSpec,
) -> ApiResult<(Value, bool)> {
    fn pin_object(key: &str, id: Uuid, version: i32) -> Value {
        let mut obj = serde_json::Map::new();
        obj.insert(key.to_owned(), Value::String(id.to_string()));
        obj.insert("version".to_owned(), Value::from(version));
        Value::Object(obj)
    }

    if lifecycle == "draft" {
        let declared_count = declared.as_array().map_or(0, Vec::len);
        let ids: Vec<Uuid> = declared
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .filter_map(|s| Uuid::parse_str(s).ok())
                    .collect()
            })
            .unwrap_or_default();
        if ids.is_empty() {
            // 선언이 비었으면 핀도 비고, 그것은 통과다. 선언이 있는데 하나도 파싱되지
            // 않으면 쓰레기가 들어온 것이므로 게이트가 막아야 한다.
            return Ok((Value::Array(Vec::new()), declared_count == 0));
        }
        let heads: Vec<(Uuid, i32)> = sqlx::query_as(&format!(
            "SELECT id, version FROM {} WHERE id = ANY($1) ORDER BY id",
            spec.head_table
        ))
        .bind(&ids)
        .fetch_all(&state.pool)
        .await?;
        let frozen: Vec<Value> = heads
            .iter()
            .map(|(id, version)| pin_object(spec.id_key, *id, *version))
            .collect();
        return Ok((Value::Array(frozen), heads.len() == declared_count));
    }

    let pins = pins.clone();
    let Some(items) = pins.as_array() else {
        return Ok((Value::Array(Vec::new()), false));
    };
    for pin in items {
        let id = pin
            .get(spec.id_key)
            .and_then(Value::as_str)
            .and_then(|s| Uuid::parse_str(s).ok());
        let version = pin.get("version").and_then(Value::as_i64);
        let (Some(id), Some(version)) = (id, version) else {
            return Ok((pins, false));
        };
        let resolves: bool = sqlx::query_scalar(&format!(
            "SELECT EXISTS (SELECT 1 FROM {} WHERE {} = $1 AND version = $2)",
            spec.version_table, spec.id_key
        ))
        .bind(id)
        .bind(i32::try_from(version).unwrap_or(i32::MAX))
        .fetch_one(&state.pool)
        .await?;
        if !resolves {
            return Ok((pins, false));
        }
    }
    Ok((pins, true))
}

/// 선언 → 핀 for software (B47, 0074).
///
/// A draft freezes **each declared family's newest release**, by the same order
/// the family row calls `latest_version` (`created_at DESC, version DESC`,
/// 0031) — if promotion picked differently from what the screen calls "최신",
/// the two would disagree about the same word. A non-draft keeps what it
/// froze and only re-checks that each pin still resolves; a release that was
/// withdrawn under a live solution fails `compatibility` rather than going
/// unnoticed.
///
/// A family with no release yet pins nothing and is **not** a failure: the
/// declaration is legitimate, and `sw_pins_exist` already asks whether the
/// declared families exist at all.
async fn sw_release_pins_for(state: &AppState, current: &Solution) -> ApiResult<(Value, bool)> {
    if current.lifecycle == "draft" {
        let ids: Vec<Uuid> = current
            .sw_package_ids
            .as_ref()
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .filter_map(|s| Uuid::parse_str(s).ok())
                    .collect()
            })
            .unwrap_or_default();
        if ids.is_empty() {
            return Ok((Value::Array(Vec::new()), true));
        }
        let newest: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
            "SELECT DISTINCT ON (r.package_id) r.package_id, r.id, r.version
               FROM sw_releases r
              WHERE r.package_id = ANY($1)
              ORDER BY r.package_id, r.created_at DESC, r.version DESC",
        )
        .bind(&ids)
        .fetch_all(&state.pool)
        .await?;
        let pins: Vec<Value> = newest
            .iter()
            .map(|(package_id, release_id, version)| {
                let mut obj = serde_json::Map::new();
                obj.insert(
                    "package_id".to_owned(),
                    Value::String(package_id.to_string()),
                );
                obj.insert(
                    "release_id".to_owned(),
                    Value::String(release_id.to_string()),
                );
                obj.insert("version".to_owned(), Value::String(version.clone()));
                Value::Object(obj)
            })
            .collect();
        return Ok((Value::Array(pins), true));
    }

    let pins = current.sw_release_pins.clone();
    let Some(items) = pins.as_array() else {
        return Ok((Value::Array(Vec::new()), false));
    };
    for pin in items {
        let Some(release_id) = pin
            .get("release_id")
            .and_then(Value::as_str)
            .and_then(|s| Uuid::parse_str(s).ok())
        else {
            return Ok((pins, false));
        };
        let resolves: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM sw_releases WHERE id = $1)")
                .bind(release_id)
                .fetch_one(&state.pool)
                .await?;
        if !resolves {
            return Ok((pins, false));
        }
    }
    Ok((pins, true))
}

/// What promotion freezes — four domains, one rule each, written together.
struct PromotionPins {
    protocol: Value,
    work_instruction: Value,
    job_template: Value,
    sw_release: Value,
}

/// Gather all three, and say whether every pin resolves (the `compatibility`
/// input). Separate from [`promote`] because the three run concurrently and
/// the joined tuple is the whole reason that function would otherwise read as
/// plumbing.
async fn promotion_pins_for(
    state: &AppState,
    current: &Solution,
) -> ApiResult<(PromotionPins, bool)> {
    let (
        (protocol, protocol_ok),
        (work_instruction, work_ok),
        (job_template, job_ok),
        (sw_release, sw_release_ok),
    ) = tokio::try_join!(
        protocol_pins_for(state, current),
        master_pins_for(
            state,
            &current.lifecycle,
            &current.work_instruction_ids,
            &current.work_instruction_pins,
            WORK_INSTRUCTION_PINS,
        ),
        master_pins_for(
            state,
            &current.lifecycle,
            &current.job_template_ids,
            &current.job_template_pins,
            JOB_TEMPLATE_PINS,
        ),
        sw_release_pins_for(state, current)
    )?;
    Ok((
        PromotionPins {
            protocol,
            work_instruction,
            job_template,
            sw_release,
        },
        protocol_ok && work_ok && job_ok && sw_release_ok,
    ))
}

/// The solution's audit trail (promotions, retires, starts/stops, clone
/// provenance), newest first.
async fn history(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<AuditEntry>>> {
    // 404 for an unknown solution rather than an empty list.
    fetch(&state, id).await?;
    Ok(Json(
        audit::for_target(&state.pool, "solution", id, HISTORY_LIMIT).await?,
    ))
}

pub(crate) use fetch as fetch_solution;

/// Fetch a solution or map a missing row to 404.
///
/// Re-exported as `fetch_solution` for other entity modules, where a bare
/// `fetch` would not say what it fetches.
pub(crate) async fn fetch(state: &AppState, id: Uuid) -> ApiResult<Solution> {
    sqlx::query_as::<_, Solution>("SELECT * FROM solutions WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or(ApiError::NotFound)
}

/// Apply a state transition inside the caller's transaction so it commits
/// together with its audit row. `expected` rides in the predicate so an
/// If-Match on start/stop is as atomic as the CRUD writes (#097 B4).
/// `None` = the predicate matched no row; the caller disambiguates (a stale
/// If-Match vs the row vanishing since its fetch — #101 Sage: an
/// unconditional 412 mislabeled a no-precondition request whose row was
/// concurrently deleted, sending clients into a 412-recovery loop against a
/// 404).
async fn set_state(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: Uuid,
    new_state: &str,
    expected: Option<i32>,
) -> ApiResult<Option<Solution>> {
    Ok(sqlx::query_as::<_, Solution>(
        "UPDATE solutions SET state = $2, version = version + 1, updated_at = now()
         WHERE id = $1 AND ($3::integer IS NULL OR version = $3)
         RETURNING *",
    )
    .bind(id)
    .bind(new_state)
    .bind(expected)
    .fetch_optional(&mut **tx)
    .await?)
}

/// Map a zero-row transition to the right refusal: with an If-Match present
/// it is a stale precondition (412); without one the row must have vanished
/// since the fetch, which `stale_or_missing` resolves to 404/412 correctly.
async fn transition_refusal(state: &AppState, id: Uuid, expected: Option<i32>) -> ApiError {
    if expected.is_some() {
        ApiError::PreconditionFailed
    } else {
        stale_or_missing(&state.pool, SPEC.table, id).await
    }
}
