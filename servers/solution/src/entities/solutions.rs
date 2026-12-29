//! `solutions`: the solution lifecycle.
//!
//! Beyond plain CRUD this module owns two orthogonal state machines and the
//! profile beside them:
//!
//! - execution axis `state`: `Created` -> `Running(Simulation)` |
//!   `Running(Live)` -> `Stopped`, plus a fault `Error` state.
//! - promotion axis `lifecycle`: `draft` -> (gate) -> `live` <-> (switch) ->
//!   `retired`. Promoting from `retired` is the rollback (re-activate the previous
//!   bundle). At most one `live` per map, enforced by a partial unique index.
//! - `environment_profile`: `SIMULATION` / `SHADOW` / `CANARY` / `LIVE`.
//!
//! Guards: a running solution cannot be deleted; the environment profile can only
//! change while not running and only on a draft; `Running(Live)` requires
//! `lifecycle == live`, and promotion (the server-side gate, see
//! [`super::promotion_gates`]) is the only way there; a live or retired
//! solution's definition is immutable (clone to modify), with robot assignments
//! as the one operational exception. See ADR-020 and ADR-022.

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
use super::gate_catalog::{self, CheckResult, GateWaiver, detail_codes as code};
use super::promotion_gates::{NewGate, PromotionGate, insert_gate, require_force_reason};
use super::world_packs::PackError;
use super::{default_profile, empty_array, valid_profile};
use crate::app::AppState;
use crate::auth::{
    AuthUser, ClientIp, require_administrator, require_solution_operate, require_solution_write,
    require_stop_confirm,
};
use crate::error::{ApiError, ApiResult};
use crate::message_codes::{self as codes, Item, Message};
use crate::page::{
    ExactKind, ListSpec, PageParams, Paged, expected_version, fetch_page, json_with_version_etag,
    stale_or_missing,
};
use probe_fleet_interface::ScanSource;
use probe_fleet_interface::policy::{OnMismatch, PolicyError};

const SPEC: ListSpec = ListSpec {
    // The list reads the view so each row can say what it is built on; every
    // other route reads the table.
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
    /// The published background version this solution is built on. The editor
    /// and the fleet view read tiles and extent from *this* version, never from "the
    /// newest". `None` only while the background has no published version.
    /// See ADR-020.
    pub map_version_id: Option<Uuid>,
    /// Promotion output: the immutable world pack assembled from the pinned
    /// background version and this overlay when the solution went live.
    ///
    /// `None` for a draft that has not been promoted (a clone starts `None`; artifacts
    /// are not copied). A live solution has one unless it was force-promoted past a
    /// failed `background_assembles` check. See ADR-067.
    pub world_pack_hash: Option<String>,
    pub robot_assignments: Value,
    /// The site's options, shaped as `PolicyDocument`. Saving refuses a value
    /// outside its key's vocabulary or range and keys no option has; a policy
    /// saved before that may hold either, which the promotion gate reports.
    pub policy_json: Option<Value>,
    /// The SW package families this solution declares it runs on;
    /// `sw_release_pins` answers "at which version".
    pub sw_package_ids: Option<Value>,
    /// What promotion froze: `[{ package_id, release_id, version }]`, each declared
    /// family's newest release at that moment. The manifest carries these versions,
    /// and replay rests on them. See ADR-020.
    pub sw_release_pins: Value,
    pub state: String,
    pub lifecycle: String,
    pub environment_profile: String,
    /// Organization label. Independent of the pinned map's label: each is its own
    /// tag on its own object, and nothing requires them to agree, so a mismatch is not
    /// an error the UI should flag. See ADR-030.
    pub organization_id: Option<Uuid>,
    /// Manifest protocol pins `[{ protocol_id, version }]`, written at promotion
    /// from the overlay's `direct_comm` references at each protocol's head version. A
    /// retired solution keeps its pins so a rollback re-promotes exactly what it ran;
    /// a draft has none (`[]`). See ADR-063.
    pub protocol_pins: Value,
    /// Pins on work instructions `[{ pack_id, version }]` and job templates
    /// `[{ template_id, version }]`, the same shape as `protocol_pins` and written at
    /// the same moment: promotion freezes what the draft declared at each head's
    /// version. See ADR-065.
    pub work_instruction_pins: Value,
    pub job_template_pins: Value,
    /// What the draft declares it is built on `["<uuid>", …]`: the input side of
    /// the two pin columns above.
    ///
    /// Protocols keep the same split: the overlay holds the reference, promotion turns
    /// it into a pin. Work instructions and job templates have no overlay to hold it,
    /// so the solution does; each hangs off the organization as its own root.
    /// See ADR-030.
    pub work_instruction_ids: Value,
    pub job_template_ids: Value,
    /// Declared payload types `["<uuid>", …]`: what this solution carries. Not
    /// versioned, so no pin: the gate reads the rows as they are
    /// (`payload_handling_covered` and the loaded geometry envelope).
    pub payload_ids: Value,
    /// Gate checks this solution excuses `[{ key, reason, waived_by, waived_at }]`.
    /// A failed check with a waiver records as `waived` and does not block promotion;
    /// a check that passes ignores its waiver. Not copied by clone: an exception is a
    /// judgment about one solution. See ADR-075.
    pub gate_waivers: Value,
    /// The order simulator this solution starts. Both simulator columns are
    /// `sw_instances` rows (installed software on a host), which is what the solution
    /// sends a start request to.
    ///
    /// A `LIVE`-profile solution has both empty, and that is enforced: live is defined
    /// by the absence of this path, not by a flag that asks nicely. See ADR-070.
    pub sim_order_sw_instance_id: Option<Uuid>,
    /// The drive simulator. One row, not one per robot: the drive simulation
    /// server carries N virtual robots.
    pub sim_robot_sw_instance_id: Option<Uuid>,
    /// The fleet install this solution runs on; with redundancy on, the main, which
    /// takes the pair's first lease. `None` = the server's fleet address (`FLEET_GRPC_URL`).
    /// Chosen in every profile. See ADR-082.
    pub fleet_sw_instance_id: Option<Uuid>,
    /// The backup fleet install; `None` = redundancy off. The {main, backup} pair
    /// keeps one `fleet_pairs` row, shared by every solution that names the same two.
    pub fleet_backup_sw_instance_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub version: i32,
    /// With redundancy on, the one of the two fleet installs whose host holds the
    /// pair's lease now — after a failover the backup, not the main. `None` with
    /// redundancy off or no holder. Read by `GET /solutions/{id}` only; every other
    /// answer leaves it `None`. Not a column.
    #[sqlx(skip)]
    pub fleet_active_sw_instance_id: Option<Uuid>,
    /// Fleet installs (main, backup) running another release of a package than the
    /// one this live or retired solution pinned at promotion. A warning, not a
    /// block: the live solution runs what it froze (ADR-020), and an install updated
    /// since is told apart here. Read by `GET /solutions/{id}` only; every other
    /// answer leaves it empty. Not a column.
    #[sqlx(skip)]
    pub fleet_sw_drift: Vec<FleetSwDrift>,
}

/// One fleet install off its pinned release (see [`Solution::fleet_sw_drift`]).
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct FleetSwDrift {
    /// The install's host name.
    pub host: String,
    /// The package's name.
    pub package: String,
    /// The release version pinned at promotion.
    pub pinned: String,
    /// The release version the install runs.
    pub installed: String,
}

/// One line of the solution list (view `solution_rows`): the solution plus what
/// its line says about the background. List-only: every other route answers with
/// [`Solution`] and reads the table.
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
    /// Retired input. The world pack is a promotion output; a client still
    /// sending this key is running the old contract, so the request is refused (422)
    /// rather than silently ignored. Not part of the schema: the key is gone, and this
    /// only catches stragglers. See ADR-067.
    #[serde(default)]
    #[schema(ignore)]
    pub world_pack_hash: Option<Value>,
    #[serde(default = "empty_array")]
    pub robot_assignments: Value,
    /// The site's options, shaped as `PolicyDocument`. Saving refuses a value
    /// outside its key's vocabulary or range and keys no option has; a policy
    /// saved before that may hold either, which the promotion gate reports.
    pub policy_json: Option<Value>,
    pub sw_package_ids: Option<Value>,
    /// Declared work instructions and job templates `["<uuid>", …]`.
    #[serde(default = "empty_array")]
    pub work_instruction_ids: Value,
    #[serde(default = "empty_array")]
    pub job_template_ids: Value,
    /// Declared payload types `["<uuid>", …]`.
    #[serde(default = "empty_array")]
    pub payload_ids: Value,
    #[serde(default = "default_profile")]
    pub environment_profile: String,
    /// Organization label; `null` clears it.
    pub organization_id: Option<Uuid>,
    /// Simulators this solution starts. Only meaningful when the profile is a
    /// simulation one; sending either with `LIVE` is refused (409). See ADR-070.
    pub sim_order_sw_instance_id: Option<Uuid>,
    pub sim_robot_sw_instance_id: Option<Uuid>,
    /// Fleet install (the main with redundancy on); omitted = the server's fleet
    /// address, which only a draft runs on (ADR-082).
    /// An install in a redundant pair is refused here unless chosen as that pair
    /// (409). See ADR-082.
    pub fleet_sw_instance_id: Option<Uuid>,
    /// Backup fleet install; omitted = redundancy off. Needs a main (422).
    pub fleet_backup_sw_instance_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateSolution {
    pub name: String,
    #[serde(default = "empty_array")]
    pub robot_assignments: Value,
    /// The site's options, shaped as `PolicyDocument`. Saving refuses a value
    /// outside its key's vocabulary or range and keys no option has; a policy
    /// saved before that may hold either, which the promotion gate reports.
    pub policy_json: Option<Value>,
    pub sw_package_ids: Option<Value>,
    /// Declared work instructions, job templates and payload types. Absent =
    /// clear, like `robot_assignments`: this endpoint replaces the definition.
    #[serde(default = "empty_array")]
    pub work_instruction_ids: Value,
    #[serde(default = "empty_array")]
    pub job_template_ids: Value,
    #[serde(default = "empty_array")]
    pub payload_ids: Value,
    /// Retired input: re-pinning moves only the background version. A present key
    /// is refused (422), as on `CreateSolution`. See ADR-067.
    #[serde(default)]
    #[schema(ignore)]
    pub world_pack_hash: Option<Value>,
    /// Re-pin to another published version of the same map (a background update).
    /// Absent = keep.
    pub map_version_id: Option<Uuid>,
    /// Organization label; `null` clears it.
    pub organization_id: Option<Uuid>,
    /// Simulators this solution starts; `null` clears either. Refused (409) while
    /// the profile is `LIVE`.
    pub sim_order_sw_instance_id: Option<Uuid>,
    pub sim_robot_sw_instance_id: Option<Uuid>,
    /// Fleet installs, with the same rules as on create. Absent keeps, `null`
    /// clears: an editor that does not know the fields must not drop the fleet —
    /// clearing it can remove the pair record and its database roles.
    #[serde(default, deserialize_with = "present_id")]
    #[schema(value_type = Option<Uuid>)]
    pub fleet_sw_instance_id: Option<Option<Uuid>>,
    #[serde(default, deserialize_with = "present_id")]
    #[schema(value_type = Option<Uuid>)]
    pub fleet_backup_sw_instance_id: Option<Option<Uuid>>,
}

/// Tells an explicit `null` (`Some(None)`) from an absent key (`None`, via `default`).
// The three states (absent, null, value) are the contract; serde has no other shape
// for them.
#[allow(clippy::option_option)]
fn present_id<'de, D>(deserializer: D) -> Result<Option<Option<Uuid>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Option::<Uuid>::deserialize(deserializer).map(Some)
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SetProfile {
    pub profile: String,
}

/// A `LIVE` profile owns no simulators. See ADR-070.
///
/// Enforced in code rather than as a CHECK constraint: the profile itself is
/// editable, so a three-column constraint would refuse the middle of a two-step
/// edit. Here the two moves are ordered instead: setting a simulator while live is
/// refused, and going live clears both.
fn check_simulator_profile(
    profile: &str,
    order_sw: Option<Uuid>,
    robot_sw: Option<Uuid>,
) -> ApiResult<()> {
    if profile == "LIVE" && (order_sw.is_some() || robot_sw.is_some()) {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::SOLUTION_LIVE_OWNS_NO_SIMULATORS,
            [],
            "a LIVE solution owns no simulators — live is the absence of that path; \
             clear sim_order_sw_instance_id and sim_robot_sw_instance_id, or keep the profile \
             in simulation",
        ));
    }
    Ok(())
}

/// `PUT /solutions/{id}/fleet` body: the fleet installs the solution runs on,
/// both replaced. Writable on a live solution too — which machines run it is how
/// the site is set up, not part of the pinned definition — but not while it runs.
/// See ADR-082.
#[derive(Debug, Deserialize, ToSchema)]
pub struct SetFleet {
    pub fleet_sw_instance_id: Option<Uuid>,
    /// `null` turns redundancy off.
    pub fleet_backup_sw_instance_id: Option<Uuid>,
}

/// `PUT /solutions/{id}/robot-assignments` body: the one field that stays
/// writable on a live solution (operational instance mapping, not a pinned
/// definition).
#[derive(Debug, Deserialize, ToSchema)]
pub struct SetAssignments {
    pub robot_assignments: Value,
}

/// `POST /solutions/{id}/clone` body. The copy never inherits the source's
/// simulators or fleet installs; it may choose its own here, under the same
/// rules as a create, so a refused choice leaves no copy behind.
#[derive(Debug, Deserialize, ToSchema)]
pub struct CloneSolution {
    /// Name for the copy; defaults to `"<source name> (copy)"`.
    pub name: Option<String>,
    /// The copy's organization; omitted or `null` keeps the source's.
    #[serde(default)]
    pub organization_id: Option<Uuid>,
    #[serde(default)]
    pub sim_order_sw_instance_id: Option<Uuid>,
    #[serde(default)]
    pub sim_robot_sw_instance_id: Option<Uuid>,
    /// The copy's fleet install; omitted runs on the server's fleet address.
    #[serde(default)]
    pub fleet_sw_instance_id: Option<Uuid>,
    /// With [`Self::fleet_sw_instance_id`], the redundant pair's backup.
    #[serde(default)]
    pub fleet_backup_sw_instance_id: Option<Uuid>,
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

/// Running, or stopping while its fleet ends the work it started: either way
/// the solution is still in use.
fn is_active(state: &str) -> bool {
    is_running(state) || state == "Stopping"
}

/// `POST /solutions/{id}/stop` body; without one the stop is graceful.
#[derive(Debug, Default, Deserialize)]
pub struct StopRequest {
    /// How the fleet stops.
    #[serde(default)]
    pub mode: StopMode,
}

/// How the fleet stops for a solution (PROP-003 D5).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StopMode {
    /// Finish the work under way, then let go. The only mode for a live solution.
    #[default]
    Graceful,
    /// Stop at once in the fastest safe state (the same as a control E-stop, no
    /// return move). A simulation only.
    Immediate,
}

/// `PUT /solutions/{id}/gate-waivers/{key}` body.
#[derive(Debug, Deserialize, ToSchema)]
pub struct WaiveCheck {
    pub reason: String,
}

fn waivers_of(solution: &Solution) -> Vec<GateWaiver> {
    serde_json::from_value(solution.gate_waivers.clone()).unwrap_or_default()
}

/// Excuse one gate check for this solution. Administrator, like promotion: an
/// exception to the gate is a promotion-class decision. A live solution's gate is
/// already on record, so waivers are written on drafts and retired ones.
/// See ADR-075.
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
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::SOLUTION_LIVE_GATE_ON_RECORD,
            [],
            "a live solution's gate is on record — waive on a draft",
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
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::SOLUTION_LIVE_GATE_ON_RECORD,
            [],
            "a live solution's gate is on record — waivers change on a draft",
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
        .route("/solutions/{id}/confirm-stop", post(confirm_stop))
        // Integration reference sheet (json, csv or xlsx); every lifecycle exports.
        .route(
            "/solutions/{id}/reference-sheet",
            get(super::reference_sheet::export),
        )
        .route("/solutions/{id}/environment-profile", put(set_profile))
        .route("/solutions/{id}/robot-assignments", put(set_assignments))
        .route("/solutions/{id}/fleet", put(set_fleet))
        .route("/solutions/{id}/sync-fleet", post(sync_fleet))
        .route("/solutions/{id}/sync-simulation", post(sync_simulation))
        .route("/solutions/{id}/clone", post(clone_solution))
        .route("/solutions/{id}/promote", post(promote))
        .route(
            "/solutions/{id}/gate-waivers/{key}",
            put(waive_check).delete(unwaive_check),
        )
        .route("/solutions/{id}/history", get(history))
        .route("/solutions/{id}/fleet-console", get(fleet_console))
        .route("/solutions/{id}/order-sim-console", get(order_sim_console))
}

/// Where the console reaches a solution's fleet (`GET /solutions/{id}/fleet-console`).
#[derive(Debug, Serialize, ToSchema)]
pub struct FleetConsole {
    /// WebSocket URLs, main first; with redundancy only the active fleet answers.
    /// Empty = the solution chose no fleet install: the console's own fleet address.
    pub urls: Vec<String>,
}

async fn fleet_console(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<FleetConsole>> {
    fetch(&state, id).await?;
    let urls = crate::fleet_client::console_addresses(&state.pool, id)
        .await
        .map_err(|reason| failed_with(codes::SOLUTION_FLEET_ADDRESS_UNKNOWN, reason, ""))?;
    Ok(Json(FleetConsole { urls }))
}

/// Where the console reaches a solution's order simulator
/// (`GET /solutions/{id}/order-sim-console`).
#[derive(Debug, Serialize, ToSchema)]
pub struct OrderSimConsole {
    /// The simulator's console surface, `http://` or `https://`: the install's
    /// `console_url`, else its host at the console port. `null` = the solution
    /// chose no order simulator install, or one with no address: the console's
    /// own order simulator address.
    pub url: Option<String>,
}

async fn order_sim_console(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<OrderSimConsole>> {
    fetch(&state, id).await?;
    let url = crate::ordersim_client::console_address(&state.pool, id)
        .await
        .map_err(|reason| failed_with(codes::SOLUTION_ORDER_SIM_ADDRESS_UNKNOWN, reason, ""))?;
    Ok(Json(OrderSimConsole { url }))
}

async fn list(
    State(state): State<AppState>,
    Query(raw): Query<HashMap<String, String>>,
) -> ApiResult<Json<Paged<SolutionRow>>> {
    let params = PageParams::from_query(&raw)?;
    Ok(Json(fetch_page(&state.pool, &SPEC, &params, None).await?))
}

async fn get_one(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Response> {
    let mut row = fetch(&state, id).await?;
    row.fleet_active_sw_instance_id = active_fleet_install(&state.pool, id).await?;
    row.fleet_sw_drift = fleet_sw_drift(&state.pool, id).await?;
    // Solutions carry a `version` optimistic-lock counter; the ETag derives from
    // it (exact, monotonic) instead of the `updated_at` timestamp.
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
    check_policy(body.policy_json.as_ref())?;
    reject_repeated_declarations(&[
        ("work_instruction_ids", &body.work_instruction_ids),
        ("job_template_ids", &body.job_template_ids),
        ("payload_ids", &body.payload_ids),
    ])?;
    check_simulator_profile(
        &body.environment_profile,
        body.sim_order_sw_instance_id,
        body.sim_robot_sw_instance_id,
    )?;
    crate::solution_fleets::check_shape(
        body.fleet_sw_instance_id,
        body.fleet_backup_sw_instance_id,
    )?;
    if let Some(version_id) = body.map_version_id {
        check_map_version(&state, body.map_id, version_id).await?;
    }
    let mut tx = state.pool.begin().await?;
    validate_assignments(&mut tx, &body.robot_assignments).await?;
    crate::solution_fleets::lock(&mut tx).await?;
    crate::solution_fleets::check_live_reserved(
        &mut tx,
        None,
        &crate::solution_fleets::fields(
            body.fleet_sw_instance_id,
            body.fleet_backup_sw_instance_id,
        ),
    )
    .await?;
    // No version given pins the newest published one *now*: a draft pins from day
    // one, and there is no "follow the latest" state (ADR-020). `world_pack_hash`
    // is not written: promotion produces it (ADR-067).
    let row = sqlx::query_as::<_, Solution>(
        "INSERT INTO solutions
            (name, map_id, robot_assignments, policy_json,
             sw_package_ids, environment_profile, organization_id, map_version_id,
             sim_order_sw_instance_id, sim_robot_sw_instance_id,
             work_instruction_ids, job_template_ids, payload_ids,
             fleet_sw_instance_id, fleet_backup_sw_instance_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7,
                 COALESCE($8, (SELECT id FROM map_versions WHERE map_id = $2
                                ORDER BY version_no DESC LIMIT 1)),
                 $9, $10, $11, $12, $13, $14, $15)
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
    .bind(body.fleet_sw_instance_id)
    .bind(body.fleet_backup_sw_instance_id)
    .fetch_one(&mut *tx)
    .await?;
    crate::solution_fleets::settle(
        &mut tx,
        row.id,
        row.fleet_sw_instance_id,
        row.fleet_backup_sw_instance_id,
    )
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(row)))
}

/// Checks a policy being saved against the site options' one definition
/// ([`probe_fleet_interface::policy`]): a value outside its key's vocabulary or
/// range, and a key no option has, are refused here and named, rather than
/// found when the fleet takes the policy over — or, for a mistyped key, never,
/// the site running on the default it meant to change.
fn check_policy(policy: Option<&Value>) -> ApiResult<()> {
    let Some(policy) = policy else {
        return Ok(());
    };
    probe_fleet_interface::policy::PolicyDocument::parse_strict(&policy.to_string())
        .map(drop)
        .map_err(policy_refused)
}

/// A policy the fleet's reader refuses, with the code the policy tab places
/// beside the option it names.
fn policy_refused(error: PolicyError) -> ApiError {
    let message = error.to_string();
    let status = StatusCode::UNPROCESSABLE_ENTITY;
    match error {
        PolicyError::UnknownKeys(keys) => ApiError::coded(
            status,
            codes::SOLUTION_POLICY_UNKNOWN_KEYS,
            [("keys", keys.join(", "))],
            message,
        ),
        // The one range rule between two options.
        PolicyError::OutOfRange { key, why }
            if key == "charge.low_soc" && why.starts_with("must be below") =>
        {
            ApiError::coded(
                status,
                codes::SOLUTION_POLICY_LOW_SOC_NOT_BELOW_TARGET,
                [],
                message,
            )
        }
        PolicyError::OutOfRange { key, .. } => ApiError::coded(
            status,
            codes::SOLUTION_POLICY_OUT_OF_RANGE,
            [("key", key)],
            message,
        ),
        PolicyError::Invalid(reason) => ApiError::coded(
            status,
            codes::SOLUTION_POLICY_INVALID,
            [("reason", reason)],
            message,
        ),
    }
}

/// A 409 for what the fleet, the order simulator or the server's own lookup of
/// them answered: `reason` is their sentence, `lead` what leads it in English.
fn failed_with(code: &str, reason: String, lead: &str) -> ApiError {
    let message = format!("{lead}{reason}");
    ApiError::coded(StatusCode::CONFLICT, code, [("reason", reason)], message)
}

/// The world pack is no longer an input. A request that still carries the key
/// is an old client: refuse loudly instead of letting it run on a contract it
/// does not have. See ADR-067.
fn reject_world_pack_hash(present: Option<&Value>) -> ApiResult<()> {
    match present {
        None => Ok(()),
        Some(_) => Err(ApiError::Validation(
            "world_pack_hash is no longer an input — the world pack is produced at promotion; \
             pin a background version with map_version_id instead"
                .to_owned(),
        )),
    }
}

/// The pinned background version as the assembly check reads it
/// (`map_versions`, not the view: no user join is needed here).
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

/// The stored overlay as the gate must read it, with the version it was read at.
/// The stored document does not carry a unit port's `enabled` (it is filled on
/// read), so the gate assembles from the enriched copy or it would treat a
/// switched-off port as live. See ADR-066.
async fn enriched_overlay(state: &AppState, id: Uuid) -> ApiResult<Option<(Value, i32)>> {
    let row = sqlx::query_as::<_, (Value, i32)>(
        "SELECT data, version FROM overlays WHERE solution_id = $1",
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await?;
    match row {
        Some((mut data, version)) => {
            super::overlays::enrich(&state.pool, &mut data).await?;
            Ok(Some((data, version)))
        }
        None => Ok(None),
    }
}

/// The `background_assembles` check and the promotion artifact in one step:
/// the pinned background version must be published (a row of this map), and the
/// overlay must assemble into a valid World IR on top of it. `Ok(Err(detail))` is
/// a check failure with its reason; `Err(_)` is a database error. See ADR-067.
async fn assemble_pack(
    state: &AppState,
    current: &Solution,
    overlay: &Value,
    protocols: &[probe_world::PinnedProtocol],
) -> ApiResult<Result<super::world_ir::Assembled, Message>> {
    let Some(version_id) = current.map_version_id else {
        return Ok(Err(Message::new(
            code::BACKGROUND_NOT_PINNED,
            serde_json::json!({}),
            "no background version is pinned — publish the background and pin that version to \
             promote",
        )));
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
        return Ok(Err(Message::new(
            code::BACKGROUND_NOT_PUBLISHED,
            serde_json::json!({}),
            "the pinned background version is not a published version of this background",
        )));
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
    Ok(super::world_ir::assemble(
        &background,
        overlay,
        &units,
        protocols,
    ))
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
        Err(ApiError::coded(
            StatusCode::UNPROCESSABLE_ENTITY,
            codes::SOLUTION_MAP_VERSION_NOT_PUBLISHED,
            [],
            "map_version_id is not a published version of this solution's map",
        ))
    }
}

/// Refuses a declaration that names the same entry twice (422): a declaration is a
/// set of heads, and a repeat would read as two pins of one head.
fn reject_repeated_declarations(fields: &[(&str, &Value)]) -> ApiResult<()> {
    for (field, declared) in fields {
        let Some(items) = declared.as_array() else {
            continue;
        };
        let mut seen: Vec<&Value> = Vec::with_capacity(items.len());
        for item in items {
            if seen.contains(&item) {
                return Err(ApiError::Validation(format!(
                    "{field} names {item} more than once"
                )));
            }
            seen.push(item);
        }
    }
    Ok(())
}

/// Update the definition, draft only: live and retired bundles are immutable,
/// so clone to modify (ADR-020). The lifecycle predicate rides in the UPDATE so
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
    check_policy(body.policy_json.as_ref())?;
    reject_repeated_declarations(&[
        ("work_instruction_ids", &body.work_instruction_ids),
        ("job_template_ids", &body.job_template_ids),
        ("payload_ids", &body.payload_ids),
    ])?;
    // Re-pinning moves only the background version and must stay within the
    // solution's own map. See ADR-067.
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
    let mut tx = state.pool.begin().await?;
    validate_assignments(&mut tx, &body.robot_assignments).await?;
    crate::solution_fleets::lock(&mut tx).await?;
    check_fleet_save(&mut tx, id, &body).await?;
    let row = sqlx::query_as::<_, Solution>(
        "UPDATE solutions SET
            name = $2, robot_assignments = $3, policy_json = $4, sw_package_ids = $5,
            organization_id = $7,
            map_version_id = COALESCE($8, map_version_id),
            sim_order_sw_instance_id = $9, sim_robot_sw_instance_id = $10,
            work_instruction_ids = $11, job_template_ids = $12, payload_ids = $13,
            fleet_sw_instance_id = CASE WHEN $16 THEN $14 ELSE fleet_sw_instance_id END,
            fleet_backup_sw_instance_id =
                CASE WHEN $17 THEN $15 ELSE fleet_backup_sw_instance_id END,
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
    .bind(body.fleet_sw_instance_id.flatten())
    .bind(body.fleet_backup_sw_instance_id.flatten())
    .bind(body.fleet_sw_instance_id.is_some())
    .bind(body.fleet_backup_sw_instance_id.is_some())
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else {
        tx.rollback().await?;
        return Err(refusal(
            &state,
            id,
            &["draft"],
            codes::SOLUTION_LIVE_DEFINITION_FROZEN,
            "clone it to modify",
        )
        .await);
    };
    crate::solution_fleets::settle(
        &mut tx,
        id,
        row.fleet_sw_instance_id,
        row.fleet_backup_sw_instance_id,
    )
    .await?;
    tx.commit().await?;
    Ok(json_with_version_etag(row.version, row))
}

/// Judges the fleet installs a plain save may carry, under the fleet lock.
///
/// A key left out keeps the stored value, so the shape is checked on the two
/// together, before the table's own check would turn it into a server error.
async fn check_fleet_save(
    conn: &mut sqlx::PgConnection,
    id: Uuid,
    body: &UpdateSolution,
) -> ApiResult<()> {
    let stored: Option<(Option<Uuid>, Option<Uuid>, String)> = sqlx::query_as(
        "SELECT fleet_sw_instance_id, fleet_backup_sw_instance_id, state FROM solutions WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?;
    if let Some((main, backup, run_state)) = stored {
        crate::solution_fleets::check_shape(
            body.fleet_sw_instance_id.unwrap_or(main),
            body.fleet_backup_sw_instance_id.unwrap_or(backup),
        )?;
        // The rule of `set_fleet`: a solution in use keeps the installs it started
        // on, so two running solutions never name one fleet. A start takes the same
        // lock, so the state read here still holds at the UPDATE. See ADR-082.
        let moves = |chosen: Option<Option<Uuid>>, stored: Option<Uuid>| {
            chosen.is_some_and(|c| c != stored)
        };
        if is_active(&run_state)
            && (moves(body.fleet_sw_instance_id, main)
                || moves(body.fleet_backup_sw_instance_id, backup))
        {
            return Err(ApiError::coded(
                StatusCode::CONFLICT,
                codes::SOLUTION_STOP_BEFORE_FLEET_CHANGE,
                [],
                "stop the solution first — its fleet runs with the installs it started on",
            ));
        }
        // Only a changed choice is judged again: a draft that named an install before
        // it went live still saves its other fields, and its start refuses the install.
        let changed: Vec<(&str, Uuid)> = [
            ("main", body.fleet_sw_instance_id, main),
            ("backup", body.fleet_backup_sw_instance_id, backup),
        ]
        .into_iter()
        .filter_map(|(field, chosen, stored)| {
            chosen
                .flatten()
                .filter(|c| Some(*c) != stored)
                .map(|c| (field, c))
        })
        .collect();
        crate::solution_fleets::check_live_reserved(conn, Some(id), &changed).await?;
    }
    Ok(())
}

/// Why did a lifecycle-guarded UPDATE match zero rows? A disallowed lifecycle
/// beats stale-version in the message because it is the non-retryable
/// condition. `code` words a live solution's refusal; a retired one is read-only
/// whatever was asked.
async fn refusal(
    state: &AppState,
    id: Uuid,
    editable: &[&str],
    code: &str,
    hint: &str,
) -> ApiError {
    match fetch(state, id).await {
        Ok(current) if !editable.contains(&current.lifecycle.as_str()) => ApiError::coded(
            StatusCode::CONFLICT,
            if current.lifecycle == "retired" {
                codes::SOLUTION_RETIRED_READ_ONLY
            } else {
                code
            },
            [],
            format!(
                "a {} solution refuses this change — {hint}",
                current.lifecycle
            ),
        ),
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
    let mut tx = state.pool.begin().await?;
    validate_assignments(&mut tx, &body.robot_assignments).await?;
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
    .fetch_optional(&mut *tx)
    .await?;
    tx.commit().await?;
    match row {
        Some(row) => {
            crate::fleet_client::resync_running_solutions(
                &state.pool,
                crate::fleet_client::Scope::Robots,
            )
            .await;
            Ok(json_with_version_etag(row.version, row))
        }
        None => Err(refusal(
            &state,
            id,
            &["draft", "live"],
            codes::SOLUTION_RETIRED_READ_ONLY,
            "a retired solution is read-only",
        )
        .await),
    }
}

/// Set the fleet installs of a draft or live solution. Refused while it runs or
/// stops (409): its fleet runs with the installs it started on, and the pair rules
/// would otherwise change under a running lease. Another live solution's installs
/// are refused too (`fleet_live_reserved`): for a live solution this is how its
/// machines are replaced or its redundancy turned on and off. A live solution keeps
/// a main install (`fleet_missing`, ADR-082).
async fn set_fleet(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(body): Json<SetFleet>,
) -> ApiResult<Response> {
    require_solution_write(&user)?;
    let expected = expected_version(&headers)?;
    crate::solution_fleets::check_shape(
        body.fleet_sw_instance_id,
        body.fleet_backup_sw_instance_id,
    )?;
    let mut tx = state.pool.begin().await?;
    crate::solution_fleets::lock(&mut tx).await?;
    crate::solution_fleets::check_live_reserved(
        &mut tx,
        Some(id),
        &crate::solution_fleets::fields(
            body.fleet_sw_instance_id,
            body.fleet_backup_sw_instance_id,
        ),
    )
    .await?;
    let row = sqlx::query_as::<_, Solution>(
        "UPDATE solutions SET
            fleet_sw_instance_id = $2, fleet_backup_sw_instance_id = $3,
            version = version + 1, updated_at = now()
         WHERE id = $1 AND ($4::integer IS NULL OR version = $4)
           AND (lifecycle = 'draft' OR (lifecycle = 'live' AND $2::uuid IS NOT NULL))
           AND state NOT LIKE 'Running%' AND state <> 'Stopping'
         RETURNING *",
    )
    .bind(id)
    .bind(body.fleet_sw_instance_id)
    .bind(body.fleet_backup_sw_instance_id)
    .bind(expected)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else {
        tx.rollback().await?;
        let current = fetch(&state, id).await?;
        if is_running(&current.state) || current.state == "Stopping" {
            return Err(ApiError::coded(
                StatusCode::CONFLICT,
                codes::SOLUTION_STOP_BEFORE_FLEET_CHANGE,
                [],
                "stop the solution first — its fleet runs with the installs it started on",
            ));
        }
        if current.lifecycle == "live" && body.fleet_sw_instance_id.is_none() {
            return Err(crate::solution_fleets::fleet_missing(&current.name));
        }
        return Err(refusal(
            &state,
            id,
            &["draft", "live"],
            codes::SOLUTION_RETIRED_READ_ONLY,
            "a retired solution is read-only",
        )
        .await);
    };
    crate::solution_fleets::settle(
        &mut tx,
        id,
        row.fleet_sw_instance_id,
        row.fleet_backup_sw_instance_id,
    )
    .await?;
    tx.commit().await?;
    Ok(json_with_version_etag(row.version, row))
}

/// A robot assignment row names robot instances: `{ model_id, instances:
/// [robot_instance_id] }` in every lifecycle and mode (simulation and live differ
/// only by address, ADR-073). The instances are **master-data robot instances**
/// (the picker reads `GET /robot-instances`), so a row may only name ones that
/// exist and belong to that model; anything else would persist silently and only
/// fail at fleet sync. The retired `count` form is refused: it never named a unit,
/// so it commissioned nothing.
///
/// `conn` is the transaction that saves the rows: the robots they name are locked
/// until it ends, so none is deleted or moved to another model in between.
async fn validate_assignments(conn: &mut sqlx::PgConnection, value: &Value) -> ApiResult<()> {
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
                .fetch_one(&mut *conn)
                .await?;
        if !model_exists {
            return Err(ApiError::Validation(format!(
                "{ctx}.model_id `{model_id}` is not a robot model"
            )));
        }
        if row.get("count").is_some() {
            return Err(ApiError::Validation(format!(
                "{ctx}.count is retired — name the robot instances"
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
        let ids = ids
            .iter()
            .map(|instance| {
                instance
                    .as_str()
                    .and_then(|s| Uuid::parse_str(s).ok())
                    .ok_or_else(|| {
                        ApiError::Validation(format!(
                            "{ctx}.instances must hold robot instance ids"
                        ))
                    })
            })
            .collect::<ApiResult<Vec<Uuid>>>()?;
        // One read for the row's robots, however many it names; judged in its order.
        let models: HashMap<Uuid, Uuid> = sqlx::query_as::<_, (Uuid, Uuid)>(
            "SELECT id, model_id FROM robot_instances WHERE id = ANY($1) FOR KEY SHARE",
        )
        .bind(&ids)
        .fetch_all(&mut *conn)
        .await?
        .into_iter()
        .collect();
        for id in ids {
            match models.get(&id).map(|model| *model == model_id) {
                None => {
                    return Err(ApiError::coded(
                        StatusCode::UNPROCESSABLE_ENTITY,
                        codes::SOLUTION_ASSIGNMENT_NOT_INSTANCE,
                        [("id", id.to_string())],
                        format!("{ctx}.instances: `{id}` is not a robot instance"),
                    ));
                }
                Some(false) => {
                    return Err(ApiError::coded(
                        StatusCode::UNPROCESSABLE_ENTITY,
                        codes::SOLUTION_ASSIGNMENT_OTHER_MODEL,
                        [("id", id.to_string())],
                        format!("{ctx}.instances: `{id}` is not an instance of model `{model_id}`"),
                    ));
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
    /// `false` = the fleet already had exactly this master data; nothing was done.
    pub applied: bool,
    pub added: u32,
    pub updated: u32,
    pub removed: u32,
    /// Missions still running under the roster this one replaced.
    pub deferred: u32,
}

/// Push this solution's master data to its fleet again: the robot roster, job
/// templates, payload deadlines and the live `enabled` layer. See ADR-039.
///
/// Master-data saves do this on their own; this is the retry when one could not
/// reach the fleet. Without it the only way to re-commission a running fleet is to
/// stop and start the solution, which on a `Running(Live)` solution is a line
/// stoppage.
///
/// Safe to press twice: unchanged data is a no-op. The counts are the roster's.
async fn sync_fleet(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    user: AuthUser,
) -> ApiResult<Json<SyncFleetOutcome>> {
    require_solution_operate(&user)?;
    let current = fetch(&state, id).await?;
    if !is_running(&current.state) {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::SOLUTION_NOT_RUNNING_NO_SYNC,
            [],
            "a solution that is not running has no fleet to sync — start it first",
        ));
    }
    if !crate::fleet_client::fleet_ready(&state.pool, id)
        .await
        .map_err(crate::entities::solution_overrides::fleet_state_unknown)?
    {
        return Err(crate::entities::solution_overrides::fleet_not_ready());
    }
    let sync_failed = |reason| failed_with(codes::SOLUTION_FLEET_SYNC_FAILED, reason, "");
    let mut others_applied = false;
    for scope in [
        crate::fleet_client::Scope::JobTemplates,
        crate::fleet_client::Scope::Payloads,
    ] {
        if let Some(o) = crate::fleet_client::sync_scope(&state.pool, id, scope)
            .await
            .map_err(sync_failed)?
        {
            others_applied |= o.applied;
        }
    }
    if let Some(o) = crate::fleet_client::sync_overrides(&state.pool, id)
        .await
        .map_err(sync_failed)?
    {
        others_applied |= o.applied;
    }
    match crate::fleet_client::sync_robots(&state.pool, id).await {
        Ok(Some(o)) => Ok(Json(SyncFleetOutcome {
            applied: o.applied || others_applied,
            added: o.added,
            updated: o.updated,
            removed: o.removed,
            deferred: o.deferred,
        })),
        Ok(None) => Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::SOLUTION_NO_FLEET_CONFIGURED,
            [],
            "the solution chose no fleet install and the server has no fleet address \
             configured (FLEET_GRPC_URL)",
        )),
        Err(e) => Err(sync_failed(e)),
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
/// (ADR-043). Saves in the simulation domain do this on their own; this is the
/// retry when one could not reach the simulator.
///
/// Requires the solution-write rung (Administrator or above) rather than
/// `require_solution_operate` like `sync_fleet`: the whole simulation surface sits
/// there, and a Manager may run a solution but does not touch simulation
/// scenarios.
async fn sync_simulation(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    user: AuthUser,
) -> ApiResult<Json<SyncSimulationOutcome>> {
    require_solution_write(&user)?;
    let current = fetch(&state, id).await?;
    // Exactly `Running(Simulation)`: a live solution has no simulator to sync,
    // structurally.
    if current.state != "Running(Simulation)" {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::SOLUTION_NOT_IN_SIMULATION_NO_SYNC,
            [],
            "only a solution running in simulation has a simulator to sync — start it first",
        ));
    }
    match crate::ordersim_client::sync_simulation(&state.pool, id).await {
        Ok(Some(o)) => Ok(Json(SyncSimulationOutcome {
            applied: o.applied,
            reservations: o.reservations,
        })),
        Ok(None) => Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::SOLUTION_NO_ORDER_SIMULATOR_CONFIGURED,
            [],
            "no order simulator is configured for this server (ORDER_SIM_GRPC_URL)",
        )),
        Err(e) => Err(failed_with(codes::SOLUTION_ORDER_SIM_SYNC_FAILED, e, "")),
    }
}

/// Delete, refused while running. Promotion gates belong to the solution, so
/// they are removed in the same transaction.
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
    if is_active(&current.state) {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::SOLUTION_DELETE_RUNNING,
            [],
            "cannot delete a running or stopping solution",
        ));
    }
    // Deleting the live solution would silently drop the map's single live
    // solution; switch live to another solution first. See ADR-022.
    if current.lifecycle == "live" {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::SOLUTION_DELETE_LIVE,
            [],
            "cannot delete the live solution — promote another solution first",
        ));
    }
    let mut tx = state.pool.begin().await?;
    crate::solution_fleets::lock(&mut tx).await?;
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
    crate::solution_fleets::prune(&mut tx).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Refuses a simulation start for the simulators `current` does not name.
///
/// Starting in simulation mode *is* starting the two simulators, so a solution
/// that names neither has nothing to start (ADR-070). Naming what is missing
/// beats a generic refusal: the operator fixes one field, not two.
fn require_simulators(current: &Solution) -> ApiResult<()> {
    let (code, missing) = match (
        current.sim_order_sw_instance_id,
        current.sim_robot_sw_instance_id,
    ) {
        (Some(_), Some(_)) => return Ok(()),
        (None, Some(_)) => (codes::ORDER_SIMULATOR_MISSING, "order simulator"),
        (Some(_), None) => (codes::ROBOT_SIMULATOR_MISSING, "robot simulator"),
        (None, None) => (
            codes::SIMULATORS_MISSING,
            "order simulator and robot simulator",
        ),
    };
    Err(ApiError::coded(
        StatusCode::UNPROCESSABLE_ENTITY,
        code,
        [],
        format!(
            "choose the solution's {missing} first: starting it in simulation mode starts that software"
        ),
    ))
}

/// Start: `Created`/`Stopped`/`Error` -> running. `Running(Live)` eligibility
/// is the promotion axis itself: only a `live` solution runs live, and promotion
/// (the gate) is the only way there; gate rows are audit records, not a separate
/// authorization bit. Retired solutions are archives and cannot start.
#[allow(
    clippy::too_many_lines,
    reason = "one refusal after another, in the order they are judged"
)]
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
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::SOLUTION_ALREADY_RUNNING,
            [],
            "solution is already running",
        ));
    }
    if current.lifecycle == "retired" {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::SOLUTION_RETIRED_CANNOT_START,
            [],
            "a retired solution cannot start — promote it back to live first",
        ));
    }
    if current.lifecycle == "live" {
        check_live_start(&state.pool, &current).await?;
    }

    let target = if current.lifecycle == "live" {
        "Running(Live)"
    } else {
        if current.environment_profile == "LIVE" {
            return Err(ApiError::coded(
                StatusCode::UNPROCESSABLE_ENTITY,
                codes::SOLUTION_LIVE_PROFILE_NEEDS_PROMOTION,
                [],
                "a LIVE-profile solution must pass the promotion gate first (promote it to live)",
            ));
        }
        require_simulators(&current)?;
        "Running(Simulation)"
    };

    // State change + its audit row commit together — a bookkeeping failure
    // must not report 500 for a transition that already happened.
    let mut tx = state.pool.begin().await?;
    // One fleet serves one solution at a time, and takes a new one only once it
    // has let the stopping one go. Checked under the lock so two starts on one
    // fleet cannot both pass. Without a fleet address configured on the server, the
    // solutions that name no fleet install share nothing; a live solution must name
    // its main install. See ADR-082.
    crate::solution_fleets::lock(&mut tx).await?;
    // Read again under the lock: a save may have moved the solution to another fleet.
    let (main, backup): (Option<Uuid>, Option<Uuid>) = sqlx::query_as(
        "SELECT fleet_sw_instance_id, fleet_backup_sw_instance_id FROM solutions WHERE id = $1",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    if current.lifecycle == "live" && main.is_none() {
        tx.rollback().await?;
        return Err(crate::solution_fleets::fleet_missing(&current.name));
    }
    if let Some(reason) = crate::solution_fleets::start_refusal(
        &mut tx,
        id,
        main,
        backup,
        crate::fleet_client::server_fleet_url().as_deref(),
    )
    .await?
    {
        tx.rollback().await?;
        return Err(reason);
    }
    let Some(row) = set_state(&mut tx, id, target, expected).await? else {
        tx.rollback().await?;
        return Err(transition_refusal(&state, id, expected).await);
    };
    // An earlier run's session is over; this start opens its own (ADR-084).
    crate::fleet_session::end_any(&mut *tx, id).await?;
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
        Err(e) => {
            return Err(failed_with(
                codes::SOLUTION_STARTED_FLEET_FAILED,
                e,
                "solution started, but ",
            ));
        }
    }

    // A simulation start carries its scenario (ADR-043). Same stance as
    // commissioning: a simulator left running last week's scenario for a start that
    // reported success would be a lie.
    if target == "Running(Simulation)" {
        match crate::ordersim_client::sync_simulation(&state.pool, id).await {
            Ok(Some(o)) => tracing::info!(
                solution = %id,
                applied = o.applied,
                reservations = o.reservations,
                "pushed the simulation scenario"
            ),
            Ok(None) => {}
            Err(e) => {
                return Err(failed_with(
                    codes::SOLUTION_STARTED_SCENARIO_FAILED,
                    e,
                    "solution started, but ",
                ));
            }
        }
    }

    // Transitions bump `version`, so the response carries the fresh ETag; without
    // it the client's optimistic-lock cache goes stale after every start, stop or
    // profile change.
    Ok(json_with_version_etag(row.version, row))
}

/// Stop — any state -> `Stopped` (idempotent).
async fn stop(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    user: AuthUser,
    ip: ClientIp,
    headers: HeaderMap,
    body: Option<Json<StopRequest>>,
) -> ApiResult<Response> {
    require_solution_operate(&user)?;
    let expected = expected_version(&headers)?;
    let immediate = body.is_some_and(|Json(b)| b.mode == StopMode::Immediate);
    // Surface 404 for an unknown id rather than silently updating zero rows.
    let current = fetch(&state, id).await?;
    // A live solution always drains: stopping it at once would drop what robots
    // carry on a working site (PROP-003 D5).
    if immediate && current.lifecycle == "live" {
        return Err(ApiError::Validation(
            "a live solution stops gracefully; `immediate` is for a simulation".to_owned(),
        ));
    }
    // Idempotent no-op when already stopped: do not bump `version`, or a semantic
    // no-op would invalidate every other client's cached ETag. The If-Match still
    // gets an honest answer against the current version.
    if current.state == "Stopped" {
        if expected.is_some_and(|version| version != current.version) {
            return Err(ApiError::PreconditionFailed);
        }
        return Ok(json_with_version_etag(current.version, current));
    }
    // Asked again while stopping: ask the fleet again (an immediate request
    // escalates a graceful stop) and report where it stands.
    let simulation = crate::solution_stop::runs_as_simulation(&current.lifecycle);
    if current.state == "Stopping" {
        settle_with_fleet(&state, &user, &ip, id, simulation, immediate).await?;
        let row = fetch(&state, id).await?;
        return Ok(json_with_version_etag(row.version, row));
    }
    // Only a running solution has a fleet working for it; anything else stops
    // outright.
    let target = if is_running(&current.state) {
        "Stopping"
    } else {
        "Stopped"
    };
    let mut tx = state.pool.begin().await?;
    let Some(row) = set_state(&mut tx, id, target, expected).await? else {
        tx.rollback().await?;
        return Err(transition_refusal(&state, id, expected).await);
    };
    audit::record(
        &mut *tx,
        user.user_id,
        "solution.stop",
        "solution",
        id,
        serde_json::json!({ "from": current.state, "to": target, "immediate": immediate }),
        ip.0.as_deref(),
    )
    .await?;
    tx.commit().await?;
    if target == "Stopped" {
        return Ok(json_with_version_etag(row.version, row));
    }

    // ① Stopping the solution is what stops the simulator (ADR-070): the
    // scenario goes back first, so no new order is published while ② the fleet
    // drains. ③ (the robot simulator) waits for `SimulatorSwitchService`.
    settle_with_fleet(&state, &user, &ip, id, simulation, immediate).await?;
    let row = fetch(&state, id).await?;
    Ok(json_with_version_etag(row.version, row))
}

/// Ask for the stop of `id` ([`crate::solution_stop::ask`]) and settle
/// `Stopped` once the fleet has let the solution go. A fleet out of reach does
/// not block the stop (PROP-003 D5 S4): the solution stays `Stopping`, the
/// failure is audited, and the stop worker asks again. A scenario not taken
/// back is reported as a conflict; the worker asks for it again too.
async fn settle_with_fleet(
    state: &AppState,
    user: &AuthUser,
    ip: &ClientIp,
    id: Uuid,
    simulation: bool,
    immediate: bool,
) -> ApiResult<()> {
    use crate::solution_stop::{StopAskError, StopAsked};
    let by = probe_proto::fleet::Actor {
        sub: user.user_id.to_string(),
        role: user.role.clone(),
    };
    match crate::solution_stop::ask(&state.pool, id, simulation, immediate, Some(by)).await {
        Ok(asked) => {
            if let StopAsked::Answered(progress) = &asked
                && !progress.released
            {
                tracing::info!(
                    solution = %id,
                    blocking_missions = progress.blocking_missions,
                    "the fleet is draining"
                );
            }
            crate::solution_stop::settle_asked(&state.pool, id, &asked).await?;
        }
        Err(StopAskError::Scenario(e)) => {
            return Err(failed_with(
                codes::SOLUTION_STOPPING_SCENARIO_FAILED,
                e,
                "solution stopping, but ",
            ));
        }
        Err(StopAskError::Fleet(e)) => {
            tracing::warn!(solution = %id, error = %e, "the fleet does not answer the stop");
            audit::record(
                &state.pool,
                user.user_id,
                "solution.stop.fleet_unanswered",
                "solution",
                id,
                serde_json::json!({ "error": e }),
                ip.0.as_deref(),
            )
            .await?;
        }
    }
    Ok(())
}

/// `POST /solutions/{id}/confirm-stop` — settle a stop the fleet never
/// confirmed, for a fleet that will not come back (its host retired, say).
/// Administrator and above, only from `Stopping`, and audited: it is the one
/// `Stopped` recorded without the fleet's word (PROP-003 D5 S4).
async fn confirm_stop(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    user: AuthUser,
    ip: ClientIp,
    headers: HeaderMap,
) -> ApiResult<Response> {
    require_stop_confirm(&user)?;
    let expected = expected_version(&headers)?;
    let current = fetch(&state, id).await?;
    if current.state != "Stopping" {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::SOLUTION_NOT_STOPPING,
            [],
            "only a stopping solution can be confirmed stopped",
        ));
    }
    let mut tx = state.pool.begin().await?;
    let Some(row) = set_state(&mut tx, id, "Stopped", expected).await? else {
        tx.rollback().await?;
        return Err(transition_refusal(&state, id, expected).await);
    };
    audit::record(
        &mut *tx,
        user.user_id,
        "solution.stop.confirmed_without_fleet",
        "solution",
        id,
        serde_json::json!({ "from": "Stopping", "to": "Stopped" }),
        ip.0.as_deref(),
    )
    .await?;
    tx.commit().await?;
    Ok(json_with_version_etag(row.version, row))
}

/// Change the environment profile, only while not running and only on a
/// draft: a live solution's profile is coupled to the promotion axis (promotion
/// sets `LIVE`), and retired solutions are read-only.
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
    if is_active(&current.state) {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::SOLUTION_PROFILE_CHANGE_WHILE_ACTIVE,
            [],
            "cannot change environment profile while running or stopping",
        ));
    }
    // Going `LIVE` clears the simulators rather than refusing (ADR-070): the
    // operator's instruction is unambiguous (this solution is live now), and making
    // them undo two other fields first would be ceremony. The other direction is the
    // one that must be explicit, so `update` refuses instead.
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
            codes::SOLUTION_PROFILE_FROZEN,
            "the profile is managed by the promotion axis after draft",
        )
        .await),
    }
}

/// Clone: reuse is copying (ADR-020). Keeps the background pin (map and
/// version), deep-copies the owned definition (assignments, policy, SW package and
/// master-data declarations, organization, overlay) and starts the copy as a fresh
/// `SIMULATION` draft. Pins, waivers and the world pack are **not** copied: they
/// are promotion outputs or judgments about the source (ADR-067). Nor are the
/// simulators and the fleet installs: the copy chooses its own, in the body or
/// later. The simulation scenarios are copied — a live solution keeps them for
/// its next draft (ADR-082).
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
    crate::solution_fleets::check_shape(
        body.fleet_sw_instance_id,
        body.fleet_backup_sw_instance_id,
    )?;
    let mut tx = state.pool.begin().await?;
    crate::solution_fleets::lock(&mut tx).await?;
    // A draft never runs on a live fleet: the copy of a live solution would
    // simulate where real robots are attached.
    crate::solution_fleets::check_live_reserved(
        &mut tx,
        None,
        &crate::solution_fleets::fields(
            body.fleet_sw_instance_id,
            body.fleet_backup_sw_instance_id,
        ),
    )
    .await?;
    // The simulators are deliberately not copied (ADR-070, ADR-043): one
    // simulator instance binds to one solution, so a clone that inherited them would
    // name software already spoken for, and the copy would look ready to start when
    // it is not. The fleet installs are not copied either, for the reason above. A
    // new version still runs where the old one did — its promotion takes the
    // displaced solution's fleet (ADR-082).
    let row = sqlx::query_as::<_, Solution>(
        "INSERT INTO solutions
            (name, map_id, robot_assignments, policy_json,
             sw_package_ids, environment_profile, map_version_id,
             organization_id, work_instruction_ids, job_template_ids, payload_ids,
             sim_order_sw_instance_id, sim_robot_sw_instance_id,
             fleet_sw_instance_id, fleet_backup_sw_instance_id)
         VALUES ($1, $2, $3, $4, $5, 'SIMULATION', $6, $7, $8, $9, $10, $11, $12, $13, $14)
         RETURNING *",
    )
    .bind(&name)
    .bind(source.map_id)
    .bind(&source.robot_assignments)
    .bind(&source.policy_json)
    .bind(&source.sw_package_ids)
    .bind(source.map_version_id)
    // The organization and the declarations are part of the definition and are
    // copied; the pins are promotion outputs and the copy starts as a draft.
    .bind(body.organization_id.or(source.organization_id))
    .bind(&source.work_instruction_ids)
    .bind(&source.job_template_ids)
    .bind(&source.payload_ids)
    .bind(body.sim_order_sw_instance_id)
    .bind(body.sim_robot_sw_instance_id)
    .bind(body.fleet_sw_instance_id)
    .bind(body.fleet_backup_sw_instance_id)
    .fetch_one(&mut *tx)
    .await?;
    crate::solution_fleets::settle(
        &mut tx,
        row.id,
        row.fleet_sw_instance_id,
        row.fleet_backup_sw_instance_id,
    )
    .await?;
    // The overlay is the solution's own geometry and part of the deep copy.
    // Copying it in the same transaction keeps a clone from starting life with an
    // empty layout, which promotion's structural re-validation would also refuse.
    sqlx::query(
        "INSERT INTO overlays (solution_id, data)
         SELECT $1, data FROM overlays WHERE solution_id = $2",
    )
    .bind(row.id)
    .bind(source.id)
    .execute(&mut *tx)
    .await?;
    let scenarios = super::simulation_jobs::copy_to(&mut tx, source.id, row.id).await?;
    audit::record(
        &mut *tx,
        user.user_id,
        "solution.clone",
        "solution",
        row.id,
        serde_json::json!({
            "source_id": source.id,
            "source_name": source.name,
            "scenarios_copied": scenarios,
        }),
        ip.0.as_deref(),
    )
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(row)))
}

/// The skip the three simulation checks record until their engines exist.
fn no_engine(key: &'static str) -> CheckResult {
    CheckResult::skipped_with_code(
        key,
        code::NO_ENGINE,
        serde_json::json!({}),
        "not checked: there is no simulation engine yet",
    )
}

/// The layout side of the gate (`route_connected` and `background_assembles`),
/// plus the assembled pack when everything held: the very pack promotion stores
/// (ADR-067). `protocols` are the bodies of the protocol pins this promotion
/// writes; the pack carries them (ADR-085).
async fn layout_checks(
    state: &AppState,
    current: &Solution,
    overlay_data: Option<&Value>,
    protocols: &[probe_world::PinnedProtocol],
) -> ApiResult<LayoutVerdict> {
    // A saved overlay whose geometry still passes structural validation: rules
    // tightened after it was written must not let it go live.
    let overlay_fault = overlay_data.and_then(|data| super::overlays::validate(data).err());
    let overlay_ok = overlay_data.is_some() && overlay_fault.is_none();
    // The route graph actually connects. Structural validation only proves each
    // link points at a node that exists; a layout can pass it and still strand a
    // robot in a corner nothing routes back out of. Checked here rather than at save
    // time because a graph under construction is disconnected by definition.
    let route_defect = overlay_data
        .filter(|_| overlay_ok)
        .and_then(super::overlays::route_graph_defect);
    let route = if !overlay_ok {
        CheckResult::skipped_as(
            gate_catalog::ROUTE_CONNECTED,
            super::gate_checks::overlay_unchecked(),
        )
    } else if let Some(defect) = route_defect {
        CheckResult::failed_as(gate_catalog::ROUTE_CONNECTED, defect)
    } else {
        CheckResult::passed(gate_catalog::ROUTE_CONNECTED)
    };
    // A rollback runs the pack it ran: nothing is assembled from today's data, and
    // the field checks judge the ports the pack carries, not today's unit facts.
    // What the site changed since is shown, never blocking. See ADR-020.
    if current.lifecycle == "retired" {
        let (assembly, restored, ran) = restore_check(state, current).await?;
        let today = overlay_data.filter(|_| overlay_ok);
        let (overlay, ports_current) = match (today, ran.as_ref()) {
            (Some(today), Some(ir)) => (
                Some(super::world_ir::as_ran_overlay(today, ir)),
                recorded_ports_current(&super::world_ir::port_drift(ir, today)),
            ),
            (today, _) => (
                today.cloned(),
                CheckResult::skipped_with_code(
                    gate_catalog::RECORDED_PORTS_CURRENT,
                    gate_catalog::detail_codes::RECORDED_PORTS_UNKNOWN,
                    serde_json::json!({}),
                    "no recorded pack to compare the ports with",
                ),
            ),
        };
        return Ok(LayoutVerdict {
            route,
            assembly,
            ports_current,
            assembled: None,
            restored: Some(restored),
            overlay,
        });
    }
    // The pinned background version is published and the overlay assembles into
    // a World IR on top of it (a dry run of the very pack promotion will store,
    // ADR-067). Attempted once the overlay is structurally valid, whatever the route
    // verdict: a route defect waived for this site still needs a pack to run.
    let (assembly, assembled) = match overlay_data {
        None => (
            CheckResult::failed_with_code(
                gate_catalog::BACKGROUND_ASSEMBLES,
                code::OVERLAY_MISSING,
                serde_json::json!({}),
                "there is no overlay — draw the layout to promote",
            ),
            None,
        ),
        // The save's own words name the item and the rule, a curve's included.
        Some(_) if !overlay_ok => {
            let reason = overlay_fault
                .as_ref()
                .map_or_else(String::new, ToString::to_string);
            // A fault the editor can make goes in as a message of its own, so
            // the gate words it too.
            let worded = match &overlay_fault {
                Some(ApiError::Refused(fault)) => serde_json::json!({
                    "code": fault.code,
                    "params": fault.params,
                    "text": fault.message,
                }),
                _ => Value::from(reason.clone()),
            };
            (
                CheckResult::failed_with_code(
                    gate_catalog::BACKGROUND_ASSEMBLES,
                    code::OVERLAY_INVALID,
                    serde_json::json!({ "reason": worded }),
                    format!(
                        "the overlay fails its structure check: {reason} — fix it in the editor \
                         and save again"
                    ),
                ),
                None,
            )
        }
        Some(data) => match assemble_pack(state, current, data, protocols).await? {
            Ok(pack) => (
                CheckResult::passed(gate_catalog::BACKGROUND_ASSEMBLES),
                Some(pack),
            ),
            Err(reason) => (
                CheckResult::failed_as(gate_catalog::BACKGROUND_ASSEMBLES, reason),
                None,
            ),
        },
    };
    Ok(LayoutVerdict {
        route,
        assembly,
        // A draft's pack is assembled from today's unit facts: nothing to differ.
        ports_current: CheckResult::passed(gate_catalog::RECORDED_PORTS_CURRENT),
        assembled,
        restored: None,
        overlay: overlay_data.filter(|_| overlay_ok).cloned(),
    })
}

/// `recorded_ports_current` from the ports a rollback's pack carries that the site
/// has changed since: advisory, so the operator sees which, and the rollback still
/// runs the pack as recorded. Every port is named, for no other screen shows them.
fn recorded_ports_current(changed: &[Item]) -> CheckResult {
    if changed.is_empty() {
        return CheckResult::passed(gate_catalog::RECORDED_PORTS_CURRENT);
    }
    let named = changed
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    CheckResult::failed_with_code(
        gate_catalog::RECORDED_PORTS_CURRENT,
        code::RECORDED_PORTS_CHANGED,
        serde_json::json!({ "count": changed.len(), "ports": changed }),
        format!(
            "{} port(s) of the recorded pack changed in master data since: {named}",
            changed.len()
        ),
    )
}

/// A rollback's `background_assembles`: the retired solution's recorded pack still
/// exists and reproduces its hash. The inner `Err` carries the refusal code for
/// promotion, which neither a waiver nor a forced approval passes. The third value
/// is the pack's World IR, which the field checks judge a rollback by. See ADR-020
/// and ADR-067.
///
/// # Errors
/// A database error reading the pack: it is not a verdict on the pack, so it fails
/// the request like any other gate read instead of recording a failed check.
async fn restore_check(
    state: &AppState,
    current: &Solution,
) -> ApiResult<(CheckResult, Result<String, &'static str>, Option<Value>)> {
    let Some(hash) = current.world_pack_hash.as_deref() else {
        return Ok((
            CheckResult::failed_with_code(
                gate_catalog::BACKGROUND_ASSEMBLES,
                code::ROLLBACK_PACK_UNRECORDED,
                serde_json::json!({}),
                "there is no world pack on record to bring back: this solution was live \
                 without one — clone it and promote the clone",
            ),
            Err(codes::ROLLBACK_PACK_MISSING),
            None,
        ));
    };
    let error = match super::world_packs::pack_for(&state.pool, hash).await {
        Ok(pack) => {
            return Ok((
                CheckResult::passed(gate_catalog::BACKGROUND_ASSEMBLES),
                Ok(hash.to_owned()),
                serde_json::from_str(&pack.world_ir_json).ok(),
            ));
        }
        Err(error) => error,
    };
    let reason = error.to_string();
    let refusal = rollback_refusal_code(error)?;
    Ok((
        CheckResult::failed_with_code(
            gate_catalog::BACKGROUND_ASSEMBLES,
            code::ROLLBACK_PACK_UNUSABLE,
            serde_json::json!({ "reason": reason }),
            format!("the recorded world pack cannot be brought back: {reason}"),
        ),
        Err(refusal),
        None,
    ))
}

/// The refusal code for a recorded pack that cannot be run as recorded. A database
/// error says nothing about the pack and comes back as itself. A missing row is the
/// same "nothing to restore" as a solution that never had a pack.
fn rollback_refusal_code(error: PackError) -> Result<&'static str, sqlx::Error> {
    match error {
        PackError::Database { source, .. } => Err(source),
        PackError::Missing { .. } => Ok(codes::ROLLBACK_PACK_MISSING),
        PackError::Unreadable { .. } | PackError::HashMismatch { .. } => {
            Ok(codes::ROLLBACK_PACK_MISMATCH)
        }
    }
}

/// A promotion or start refused for a reason the console words by `code`.
fn promotion_refused(code: &str, message: String) -> ApiError {
    ApiError::coded(StatusCode::CONFLICT, code, [], message)
}

/// What [`layout_checks`] found.
struct LayoutVerdict {
    route: CheckResult,
    assembly: CheckResult,
    ports_current: CheckResult,
    assembled: Option<super::world_ir::Assembled>,
    /// A rollback's recorded pack: its hash, or the refusal code. `None` for a draft.
    restored: Option<Result<String, &'static str>>,
    /// The enriched overlay when it passed structural validation — the input
    /// of the field checks (`gate_checks`); `None` makes them `skipped`. A
    /// rollback's carries the recorded pack's ports.
    overlay: Option<Value>,
}

/// Whether the site's `order_targets` option lets a port's label stand for the
/// port: anything but `id`, the fleet's default being `auto`.
fn labels_name_ports(policy: Option<&Value>) -> bool {
    policy
        .and_then(|p| p.get("order_targets"))
        .and_then(Value::as_str)
        != Some("id")
}

/// The field checks (`gate_checks`) and the geometry checks (`gate_geometry`):
/// the roster, the chargers, the swap stations' spares, the declared payloads,
/// the route graph's finer defects, the wait spots, the ports, the declared job
/// templates' targets, and whether the loaded robots fit the drawing.
async fn field_checks(
    state: &AppState,
    current: &Solution,
    overlay: Option<&Value>,
    pins: &PromotionPins,
) -> ApiResult<Vec<CheckResult>> {
    let (charger_count, swap_stations, sizes) = match overlay {
        Some(data) => (
            charger_count(state, data).await?,
            swap_stations(state, data).await?,
            placement_sizes(state, data).await?,
        ),
        None => (0, Vec::new(), HashMap::new()),
    };
    let templates = declared_templates(state, &pins.job_template).await?;
    let undeclared_payload = undeclared_payload(&templates, &current.payload_ids);
    let skeletons: Vec<(String, Value)> = templates
        .into_iter()
        .map(|template| (template.name, template.mission_skeleton))
        .collect();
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
        templates_undeclared: &undeclared_payload,
        models: &models,
        swap_stations: &swap_stations,
        labels_name_ports: labels_name_ports(current.policy_json.as_ref()),
    });
    checks.extend(super::gate_checks::policy_checks(
        current.policy_json.as_ref(),
    ));
    checks.push(super::gate_checks::put_away_check(
        current.policy_json.as_ref(),
        &payloads,
        overlay,
        &pins.protocol_bodies,
    ));
    // The assigned models' envelopes, loaded with what the solution declares it
    // carries, against the drawing, with the pinned background's walls for lane
    // widths nobody typed in.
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
            sizes: &sizes,
        },
    ));
    Ok(checks)
}

/// What the gate reads of one robot model.
#[derive(FromRow)]
struct EnvelopeRow {
    id: Uuid,
    name: String,
    width_mm: Option<i32>,
    depth_mm: Option<i32>,
    drive: Option<String>,
    turning_radius_mm: Option<i32>,
    robot_kind: String,
    payload_slots: Value,
    max_payload_kg: Option<f64>,
    runtime_min: Option<i32>,
    charge_time_min: Option<i32>,
    path_deviation_mm: Option<i32>,
    heading_deviation_deg: Option<i32>,
    curve_radius_floor_mm: i32,
    support_width_mm: Option<i32>,
    deck_height_mm: Option<i32>,
    body_cog_height_mm: Option<i32>,
}

/// `(id, name, handling, length_mm, width_mm, weight_kg, height_mm, cog_height_mm,
/// on_mismatch, label_rule)` of one payload type; the last is `None` too for a type not
/// tracked by instance.
type PayloadRow = (
    Uuid,
    String,
    Option<String>,
    Option<i32>,
    Option<i32>,
    Option<f64>,
    Option<i32>,
    Option<i32>,
    Option<String>,
    Option<String>,
);

/// The declared payload types that exist, in metres, and how many declared ids
/// resolve to nothing (a type deleted from under the declaration; the delete
/// guard on payload types refuses that, so this is a second line of defence).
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
        "SELECT id, name, handling, length_mm, width_mm, weight_kg, height_mm, cog_height_mm,
                on_mismatch, CASE WHEN instance_tracking THEN label_rule END
           FROM payloads WHERE id = ANY($1) ORDER BY name",
    )
    .bind(&ids)
    .fetch_all(&state.pool)
    .await?;
    let missing = ids.len().saturating_sub(rows.len());
    let metres = |mm: Option<i32>| mm.map(|v| f64::from(v) / 1000.0);
    Ok((
        rows.into_iter()
            .map(
                |(
                    id,
                    name,
                    handling,
                    length,
                    width,
                    weight_kg,
                    height,
                    cog,
                    on_mismatch,
                    label_rule,
                )| {
                    super::gate_checks::DeclaredPayload {
                        id,
                        name,
                        handling,
                        length_m: metres(length),
                        width_m: metres(width),
                        weight_kg,
                        height_m: metres(height),
                        cog_height_m: metres(cog),
                        on_mismatch: on_mismatch.as_deref().and_then(OnMismatch::from_word),
                        is_read: label_rule
                            .as_deref()
                            .and_then(ScanSource::from_word)
                            .is_some(),
                    }
                },
            )
            .collect(),
        missing,
    ))
}

/// The names of the `templates` whose orders carry a payload type `declared` does not
/// list, one deleted since included.
fn undeclared_payload(
    templates: &[super::job_templates::RuntimeTemplate],
    declared: &Value,
) -> Vec<String> {
    let listed = |id: Uuid| {
        let mut ids = declared.as_array().into_iter().flatten();
        ids.any(|v| v.as_str().and_then(|s| Uuid::parse_str(s).ok()) == Some(id))
    };
    templates
        .iter()
        .filter(|template| template.payload_id.is_some_and(|id| !listed(id)))
        .map(|template| template.name.clone())
        .collect()
}

/// Units per model in a roster: a model may appear on several rows.
fn units_per_model(assignments: &Value) -> HashMap<Uuid, usize> {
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
    units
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
    let units = units_per_model(assignments);
    let ids: Vec<Uuid> = units.keys().copied().collect();
    if ids.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    let rows: Vec<EnvelopeRow> = sqlx::query_as(
        "SELECT id, name, width_mm, depth_mm, drive, turning_radius_mm, robot_kind, payload_slots,
                max_payload_kg, runtime_min, charge_time_min, path_deviation_mm,
                heading_deviation_deg, curve_radius_floor_mm, support_width_mm, deck_height_mm,
                body_cog_height_mm
         FROM robot_models WHERE id = ANY($1) ORDER BY name",
    )
    .bind(&ids)
    .fetch_all(&state.pool)
    .await?;
    // The models one of whose assigned units senses payloads, read as the fleet
    // declares a robot's capabilities: the unit's override, else its model's.
    let instances: Vec<Uuid> = assignments
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| row.get("instances").and_then(Value::as_array))
        .flatten()
        .filter_map(|id| id.as_str().and_then(|s| Uuid::parse_str(s).ok()))
        .collect();
    let sensing: Vec<Uuid> = sqlx::query_scalar(
        "SELECT DISTINCT i.model_id
         FROM robot_instances i
         JOIN robot_models m ON m.id = i.model_id
         WHERE i.id = ANY($1) AND COALESCE(i.capabilities_override, m.capabilities) @> $2",
    )
    .bind(&instances)
    .bind(serde_json::json!([
        probe_fleet_interface::capability::PAYLOAD_PRESENCE_DETECTION
    ]))
    .fetch_all(&state.pool)
    .await?;
    let pio = pio_modules(state, &instances).await?;
    let margins = field_margins(state, &ids).await?;
    let metres = |mm: Option<i32>| mm.map(|v| f64::from(v) / 1000.0);
    let mut envelopes = Vec::with_capacity(rows.len());
    let mut models = Vec::with_capacity(rows.len());
    for row in rows {
        // A stored slot array always deserializes (the write validated it);
        // a row older than the column reads as no slots.
        let slots: probe_world::CellArray =
            serde_json::from_value(row.payload_slots).unwrap_or_default();
        let accepts = slots.accepted_payloads();
        envelopes.push(super::gate_geometry::RobotEnvelope {
            name: row.name.clone().into(),
            width_m: metres(row.width_mm),
            depth_m: metres(row.depth_mm),
            drive: row.drive,
            turning_radius_m: metres(row.turning_radius_mm),
            curve_radius_floor_m: f64::from(row.curve_radius_floor_mm) / 1000.0,
            kind: row.robot_kind.clone(),
            slot_rows: slots.rows,
            slot_cols: slots.cols,
            accepts: accepts.clone(),
            pio: pio
                .iter()
                .filter(|(model, _)| *model == row.id)
                .map(|(_, module)| module.clone())
                .collect(),
            side_margin_m: margins.get(&row.id).map_or(0.0, |m| m.0),
            front_margin_m: margins.get(&row.id).map_or(0.0, |m| m.1),
        });
        models.push(super::gate_checks::AssignedModel {
            id: row.id.to_string(),
            name: row.name,
            kind: row.robot_kind,
            slots: slots.enabled_count(),
            // A model with no deck at all is judged by its kind, as the fleet does.
            accepts: accepts.filter(|_| !slots.cells.is_empty()),
            max_payload_kg: row.max_payload_kg,
            units: units.get(&row.id).copied().unwrap_or(0),
            runtime_min: row.runtime_min,
            charge_time_min: row.charge_time_min,
            path_deviation_mm: row.path_deviation_mm,
            heading_deviation_deg: row.heading_deviation_deg,
            senses_payload: sensing.contains(&row.id),
            support_width_mm: row.support_width_mm,
            deck_height_mm: row.deck_height_mm,
            body_cog_height_mm: row.body_cog_height_mm,
        });
    }
    Ok((envelopes, models))
}

/// Each of `models`' safety field margins, `(side, front)` in m; one no
/// longer stored takes the default a new model gets, and a front margin not
/// entered is the side margin.
async fn field_margins(state: &AppState, models: &[Uuid]) -> ApiResult<HashMap<Uuid, (f64, f64)>> {
    let rows: Vec<(Uuid, i32, Option<i32>)> = sqlx::query_as(
        "SELECT id, field_side_margin_mm, field_front_margin_mm FROM robot_models
         WHERE id = ANY($1)",
    )
    .bind(models)
    .fetch_all(&state.pool)
    .await?;
    let rows: HashMap<Uuid, (i32, Option<i32>)> = rows
        .into_iter()
        .map(|(id, side, front)| (id, (side, front)))
        .collect();
    Ok(models
        .iter()
        .map(|id| {
            let (side, front) = rows
                .get(id)
                .copied()
                .unwrap_or((super::robot_models::DEFAULT_FIELD_SIDE_MARGIN_MM, None));
            let m = |mm: i32| f64::from(mm) / 1000.0;
            (*id, (m(side), m(front.unwrap_or(side))))
        })
        .collect())
}

/// `(model id, module)` for each PIO module (`pio_rf` · `pio_ir`) one of
/// `instances` carries, read as the fleet declares a robot's capabilities: the
/// unit's override, else its model's.
async fn pio_modules(state: &AppState, instances: &[Uuid]) -> ApiResult<Vec<(Uuid, String)>> {
    Ok(sqlx::query_as(
        "SELECT DISTINCT i.model_id, c.capability
         FROM robot_instances i
         JOIN robot_models m ON m.id = i.model_id
         CROSS JOIN LATERAL jsonb_array_elements_text(
             COALESCE(i.capabilities_override, m.capabilities)) AS c(capability)
         WHERE i.id = ANY($1) AND c.capability = ANY($2)",
    )
    .bind(instances)
    .bind(
        [
            probe_fleet_interface::capability::PIO_RF,
            probe_fleet_interface::capability::PIO_IR,
        ]
        .map(str::to_owned)
        .to_vec(),
    )
    .fetch_all(&state.pool)
    .await?)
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
                    let name = placement.get("label").and_then(Value::as_str).map_or_else(
                        || {
                            Item::from(Message::new(
                                code::UNNAMED_SWAP_STATION,
                                serde_json::json!({}),
                                "swap station (no unit chosen)",
                            ))
                        },
                        Item::from,
                    );
                    out.push(super::gate_checks::SwapStation { name, spares: None });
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
                name: name.into(),
                spares: spares.and_then(|n| u32::try_from(n).ok()),
            }),
    );
    Ok(out)
}

/// Each unit-referencing placement's type envelope in metres, by placement id:
/// how wide a door opens and how far its leaf reaches, for the door checks.
async fn placement_sizes(
    state: &AppState,
    overlay: &Value,
) -> ApiResult<HashMap<String, super::gate_doors::PlacementSize>> {
    let placed: Vec<(&str, Uuid)> = overlay
        .get("equipments")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|e| {
            let id = e.get("id").and_then(Value::as_str)?;
            let unit = e
                .get("equipment_id")
                .and_then(Value::as_str)
                .and_then(|s| Uuid::parse_str(s).ok())?;
            Some((id, unit))
        })
        .collect();
    if placed.is_empty() {
        return Ok(HashMap::new());
    }
    let units: Vec<Uuid> = placed.iter().map(|(_, unit)| *unit).collect();
    let rows: Vec<(Uuid, Option<i32>, Option<i32>)> = sqlx::query_as(
        "SELECT e.id, t.width_mm, t.depth_mm
         FROM equipments e JOIN equipment_types t ON t.id = e.type_id
         WHERE e.id = ANY($1)",
    )
    .bind(&units)
    .fetch_all(&state.pool)
    .await?;
    let metres = |mm: Option<i32>| mm.map(|v| f64::from(v) / 1000.0);
    Ok(placed
        .into_iter()
        .filter_map(|(id, unit)| {
            let (_, width, depth) = rows.iter().find(|(u, _, _)| *u == unit)?;
            Some((
                id.to_owned(),
                super::gate_doors::PlacementSize {
                    width_m: metres(*width),
                    depth_m: metres(*depth),
                },
            ))
        })
        .collect())
}

/// The job templates the solution will run, by name: the gate resolves their literal step
/// targets against the layout, and their payload types against the declaration.
///
/// `pins` are the job template pins this promotion stores: a draft's heads as
/// frozen a moment ago, a retired solution's pins. The gate reads those snapshots
/// rather than the heads again, so a template saved while the gate runs cannot make
/// it judge one version and pin another. See ADR-065.
async fn declared_templates(
    state: &AppState,
    pins: &Value,
) -> ApiResult<Vec<super::job_templates::RuntimeTemplate>> {
    let mut rows = super::job_templates::pinned_templates(&state.pool, pins).await?;
    rows.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(rows)
}

/// Every catalogue verdict for `current` — catalogue order, the solution's
/// waivers applied — plus what promotion stores when the gate passes.
async fn evaluate_gate(
    state: &AppState,
    current: &Solution,
    id: Uuid,
) -> ApiResult<GateEvaluation> {
    // One overlay read feeds the layout checks and the protocol pins, and its version
    // fences the switch: two reads could each see a different save. The pin checks
    // are independent reads, so they run concurrently; the layout waits for the
    // protocol pins because the pack carries the bodies they pinned.
    let stored = enriched_overlay(state, id).await?;
    let overlay_version = stored.as_ref().map(|(_, version)| *version);
    let overlay_data = stored.as_ref().map(|(data, _)| data);
    let (sw_pins_ok, (pins, pins_ok), fleet) = tokio::try_join!(
        sw_pins_exist(state, current.sw_package_ids.as_ref()),
        promotion_pins_for(state, current, overlay_data),
        live_fleet_check(state, current)
    )?;
    let layout = layout_checks(state, current, overlay_data, &pins.protocol_bodies).await?;
    let LayoutVerdict {
        route,
        assembly,
        ports_current,
        assembled,
        restored,
        overlay,
    } = layout;
    let mut checks = field_checks(state, current, overlay.as_ref(), &pins).await?;
    // One item asks "does every pin resolve?" across all five domains: SW
    // package, protocol, work instruction, job template and SW release.
    let pins_check = if sw_pins_ok && pins_ok {
        CheckResult::passed(gate_catalog::PINS_RESOLVE)
    } else {
        CheckResult::failed_with_code(
            gate_catalog::PINS_RESOLVE,
            code::PINS_UNRESOLVED,
            serde_json::json!({}),
            "a pinned software package, protocol, work instruction, job template or release \
             does not resolve",
        )
    };
    checks.extend([
        fleet,
        route,
        assembly,
        ports_current,
        pins_check,
        no_engine(gate_catalog::REPLAY),
        no_engine(gate_catalog::BENCHMARK),
        no_engine(gate_catalog::CONTRACT),
    ]);
    gate_catalog::sort_by_catalog(&mut checks);
    // The solution's own exceptions (ADR-075) turn a failure into `waived`; the
    // failure's detail stays on record next to the reason.
    gate_catalog::apply_waivers(&mut checks, &waivers_of(current));
    Ok(GateEvaluation {
        checks,
        assembled,
        restored,
        pins,
        overlay_version,
    })
}

/// What [`evaluate_gate`] found, and what promotion stores when the gate passes.
struct GateEvaluation {
    checks: Vec<CheckResult>,
    /// A draft's freshly assembled pack.
    assembled: Option<super::world_ir::Assembled>,
    /// A rollback's recorded pack or refusal code; `None` for a draft.
    restored: Option<Result<String, &'static str>>,
    pins: PromotionPins,
    /// The overlay version the gate judged; `None` when there was no overlay.
    overlay_version: Option<i32>,
}

/// `live_fleet`: the fleet the promotion leaves this background's live solution on.
/// A new version takes the displaced live solution's fleet; a first live solution
/// keeps its draft's choice, which must not be another background's live fleet.
/// Either way it needs a main install: a live solution has nowhere to run without
/// one. See ADR-082.
async fn live_fleet_check(state: &AppState, current: &Solution) -> ApiResult<CheckResult> {
    let displaced: Option<(String, Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
        "SELECT name, fleet_sw_instance_id, fleet_backup_sw_instance_id FROM solutions
          WHERE map_id = $1 AND lifecycle = 'live' AND id <> $2",
    )
    .bind(current.map_id)
    .bind(current.id)
    .fetch_optional(&state.pool)
    .await?;
    let (main, backup) = displaced.as_ref().map_or(
        (
            current.fleet_sw_instance_id,
            current.fleet_backup_sw_instance_id,
        ),
        |(_, main, backup)| (*main, *backup),
    );
    if main.is_none() {
        return Ok(match &displaced {
            Some((solution, ..)) => CheckResult::failed_with_code(
                gate_catalog::LIVE_FLEET,
                gate_catalog::detail_codes::LIVE_FLEET_MISSING_INHERITED,
                serde_json::json!({ "solution": solution }),
                format!(
                    "the live solution {solution} names no main fleet install — choose one \
                     for it while it is stopped, then promote"
                ),
            ),
            None => CheckResult::failed_with_code(
                gate_catalog::LIVE_FLEET,
                gate_catalog::detail_codes::LIVE_FLEET_MISSING,
                serde_json::json!({}),
                "no main fleet install is chosen — a live solution needs one",
            ),
        });
    }
    let mut conn = state.pool.acquire().await?;
    if let Some((solution, ..)) = displaced {
        let hosts: Vec<String> = sqlx::query_scalar(
            "SELECT host_name FROM sw_instances WHERE id = ANY($1)
              ORDER BY id = $2 DESC",
        )
        .bind(main.into_iter().chain(backup).collect::<Vec<_>>())
        .bind(main)
        .fetch_all(&mut *conn)
        .await?;
        let fleet = hosts.join(" / ");
        return Ok(CheckResult::passed_with_code(
            gate_catalog::LIVE_FLEET,
            gate_catalog::detail_codes::LIVE_FLEET_INHERITED,
            serde_json::json!({ "solution": solution, "fleet": fleet }),
            format!("takes fleet {fleet} from the live solution {solution}"),
        ));
    }
    for install in main.into_iter().chain(backup) {
        if let Some(owner) =
            crate::solution_fleets::live_owner(&mut conn, Some(current.id), install).await?
        {
            return Ok(CheckResult::failed_with_code(
                gate_catalog::LIVE_FLEET,
                gate_catalog::detail_codes::LIVE_FLEET_RESERVED,
                serde_json::json!({
                    "host": owner.host,
                    "solution": owner.solution,
                    "background": owner.background,
                }),
                format!(
                    "{} is the live fleet of background {} (solution {}) — choose another fleet \
                     install",
                    owner.host, owner.background, owner.solution
                ),
            ));
        }
    }
    Ok(CheckResult::passed(gate_catalog::LIVE_FLEET))
}

/// Promote: evaluate the gate catalogue server-side, persist the gate record,
/// and (when it passes) atomically switch the map's live solution: the current
/// live one retires, this one goes live. Promoting a retired solution is the
/// rollback path. Administrator only. See ADR-075.
///
/// Check evaluation ([`evaluate_gate`]):
/// - the layout pair: `route_connected` (strongly connected enabled graph, with
///   the defect named by node) and `background_assembles` (pinned background
///   version published and the overlay assembles into a World IR, ADR-067, after
///   a structural re-validation);
/// - the field checks (`gate_checks`): roster, chargers, swap-station spares,
///   payload handling, link defects, port reachability, wait spots, RF protocol,
///   job-template targets;
/// - the geometry checks (`gate_geometry`): link length, lane spacing, two-way
///   width, turning radius, walls;
/// - `pins_resolve`: every declared SW package id exists, and every protocol,
///   work-instruction, job-template and release pin resolves;
/// - `replay` / `benchmark` / `contract`: recorded `skipped` until their engines
///   exist; they gain teeth without an API change.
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
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::SOLUTION_ALREADY_LIVE,
            [],
            "solution is already live",
        ));
    }
    if is_active(&current.state) {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::SOLUTION_RUNNING_BEFORE_PROMOTE,
            [],
            "stop the solution (and let its fleet finish) before promoting",
        ));
    }

    let GateEvaluation {
        checks,
        assembled,
        restored,
        pins,
        overlay_version,
    } = evaluate_gate(&state, &current, id).await?;

    let checks = NewGate {
        checks,
        force_approved: body.force_approved,
        force_reason: body.force_reason,
        approved_by: Some(user.user_id),
    };
    // Single pass definition shared with the manual gate endpoint: an inline
    // formula here would silently diverge.
    let passes = checks.passes();

    let mut tx = state.pool.begin().await?;
    // Before any row lock: every fleet save, start and delete takes this lock
    // first and then writes solution rows, so a promotion holding the displaced
    // live row (or, through the gate row's key, its own) while waiting for it
    // would deadlock with them.
    crate::solution_fleets::lock(&mut tx).await?;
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

    // A live solution always has a world pack: the fleet keeps whatever world it
    // had when handed none. A draft stores what it assembled (same content = same
    // hash = the existing row is reused, ADR-067); a rollback runs the pack it ran.
    // Neither a waiver nor a forced approval stands in for it; the attempt stays on
    // record.
    let world_pack_hash = match (restored, &assembled) {
        (Some(Ok(hash)), _) => hash,
        (Some(Err(code)), _) => {
            tx.commit().await?;
            return Err(promotion_refused(
                code,
                "the retired solution's world pack cannot be brought back — clone it and \
                 promote the clone"
                    .to_owned(),
            ));
        }
        (None, Some(pack)) => super::world_packs::store(&mut *tx, current.map_id, pack).await?,
        (None, None) => {
            tx.commit().await?;
            return Err(promotion_refused(
                codes::LIVE_NEEDS_WORLD_PACK,
                "nothing assembled, so a live solution would have no world pack — \
                 background_assembles has to pass, whatever is waived or forced"
                    .to_owned(),
            ));
        }
    };
    let promoted = switch_live(
        &mut tx,
        &user,
        &ip,
        &current,
        &gate,
        &pins,
        &world_pack_hash,
    )
    .await?;
    refuse_a_redrawn_overlay(&mut tx, current.id, overlay_version).await?;
    lock_pinned_heads(&mut tx, &pins).await?;
    refuse_a_resaved_protocol(&mut tx, &pins).await?;
    tx.commit().await?;
    Ok(Json(PromoteOutcome {
        promoted: true,
        solution: promoted,
        gate,
    }))
}

/// Refuses the switch when the overlay was saved after the gate read it: the pack,
/// the checks and the overrides carried across would each describe a different
/// drawing. The solution's version does not move on an overlay save, so it cannot
/// stand in for this.
///
/// Runs after [`switch_live`] has locked the solution row. An overlay save locks
/// that row for share before it writes, so a save either committed before this read
/// and shows here, or waits and then finds the solution no longer a draft.
async fn refuse_a_redrawn_overlay(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: Uuid,
    judged: Option<i32>,
) -> ApiResult<()> {
    let now: Option<i32> =
        sqlx::query_scalar("SELECT version FROM overlays WHERE solution_id = $1")
            .bind(id)
            .fetch_optional(&mut **tx)
            .await?;
    if now == judged {
        return Ok(());
    }
    Err(promotion_refused(
        codes::CHANGED_WHILE_PROMOTING,
        "the layout was saved after the gate judged it — run the promotion again".to_owned(),
    ))
}

/// Locks the protocol and work instruction heads this promotion pins, for share,
/// inside the switch's transaction, so a pinned version is never rewritten in
/// place once the pin is published.
///
/// A save of either locks its head for update before it decides whether the head
/// is pinned: a save either committed before this lock, or waits and then finds
/// the head pinned and saves a new version. A work instruction pack saved before
/// the lock needs nothing more, since nothing frozen here carries its content; a
/// protocol does, see [`refuse_a_resaved_protocol`]. See ADR-065.
async fn lock_pinned_heads(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    pins: &PromotionPins,
) -> ApiResult<()> {
    for (table, ids) in [
        ("protocols", pinned_ids(&pins.protocol, "protocol_id")),
        (
            "work_instruction_packs",
            pinned_ids(&pins.work_instruction, "pack_id"),
        ),
    ] {
        if ids.is_empty() {
            continue;
        }
        sqlx::query(&format!(
            "SELECT 1 FROM {table} WHERE id = ANY($1) ORDER BY id FOR SHARE"
        ))
        .bind(&ids)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

/// The ids a pin array names under `key`.
fn pinned_ids(pins: &Value, key: &str) -> Vec<Uuid> {
    pins.as_array()
        .into_iter()
        .flatten()
        .filter_map(|pin| pin.get(key)?.as_str()?.parse().ok())
        .collect()
}

/// Refuses the switch when a protocol version the gate pinned was rewritten in
/// place after the gate read it: the pack carries the body the gate read, and the
/// version's snapshot would name another.
///
/// Runs after [`lock_pinned_heads`], so no save can rewrite the snapshot between
/// this read and the commit.
async fn refuse_a_resaved_protocol(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    pins: &PromotionPins,
) -> ApiResult<()> {
    if pins.protocol_bodies.is_empty() {
        return Ok(());
    }
    let rows: Vec<PinnedProtocolRow> = sqlx::query_as(
        "SELECT v.protocol_id, v.version, v.medium, v.active_low, v.body
           FROM protocol_versions v
           JOIN jsonb_to_recordset($1) AS pin(protocol_id uuid, version int)
             ON v.protocol_id = pin.protocol_id AND v.version = pin.version
          ORDER BY v.protocol_id",
    )
    .bind(&pins.protocol)
    .fetch_all(&mut **tx)
    .await?;
    let now: Vec<_> = rows.into_iter().map(pinned_protocol).collect();
    if now == pins.protocol_bodies {
        return Ok(());
    }
    Err(promotion_refused(
        codes::CHANGED_WHILE_PROMOTING,
        "a protocol was saved after the gate judged it — run the promotion again".to_owned(),
    ))
}

/// A running live solution must be stopped before it can be switched out:
/// retiring it mid-run would leave a retired-but-`Running(Live)` orphan the UI can
/// no longer stop, and two live executions on one map. An atomic runtime
/// switchover would be the fleet's job. Locks the displaced row.
async fn refuse_while_live_runs(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    current: &Solution,
) -> ApiResult<()> {
    let displaced_running: Option<String> = sqlx::query_scalar(
        "SELECT state FROM solutions
         WHERE map_id = $1 AND lifecycle = 'live' AND id <> $2
         FOR UPDATE",
    )
    .bind(current.map_id)
    .bind(current.id)
    .fetch_optional(&mut **tx)
    .await?;
    if displaced_running.as_deref().is_some_and(is_active) {
        return Err(ApiError::coded(
            StatusCode::CONFLICT,
            codes::SOLUTION_CURRENT_LIVE_RUNNING,
            [],
            "the current live solution is running — stop it before switching live",
        ));
    }
    Ok(())
}

/// The live switch (ADR-020): retire the map's current live solution (if
/// any), then set `current` live. Runs inside the caller's transaction, which
/// already holds the fleet-install lock; the partial unique index backstops races.
///
/// The live fleet belongs to the background, so `current` takes the fleet installs
/// of the solution it displaces and drops the ones it simulated on; the pair record
/// hangs on the installs, and its lease, generation and standby database carry
/// over. A first live solution keeps the installs its draft chose. See ADR-082.
async fn switch_live(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user: &AuthUser,
    ip: &ClientIp,
    current: &Solution,
    gate: &PromotionGate,
    pins: &PromotionPins,
    world_pack_hash: &str,
) -> ApiResult<Solution> {
    refuse_while_live_runs(tx, current).await?;
    let displaced_row: Option<(Uuid, String, Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
        "UPDATE solutions SET lifecycle = 'retired', version = version + 1, updated_at = now()
         WHERE map_id = $1 AND lifecycle = 'live' AND id <> $2
         RETURNING id, name, fleet_sw_instance_id, fleet_backup_sw_instance_id",
    )
    .bind(current.map_id)
    .bind(current.id)
    .fetch_optional(&mut **tx)
    .await?;
    let displaced = displaced_row.as_ref().map(|(id, ..)| *id);
    let (main, backup) = crate::solution_fleets::live_fleet(
        tx,
        current.id,
        &current.name,
        displaced_row.map(|(_, name, main, backup)| (name, main, backup)),
    )
    .await?;
    // Live has no simulators (ADR-070): the two it was simulated with are let go, so
    // the next solution can use them.
    // Only the row the gate judged goes live: an edit since the verdict bumped the
    // version, and that row was never judged.
    let promoted = sqlx::query_as::<_, Solution>(
        "UPDATE solutions SET lifecycle = 'live', environment_profile = 'LIVE',
            sim_order_sw_instance_id = NULL, sim_robot_sw_instance_id = NULL,
            protocol_pins = $2, world_pack_hash = $3,
            work_instruction_pins = $4, job_template_pins = $5,
            sw_release_pins = $6,
            fleet_sw_instance_id = $7, fleet_backup_sw_instance_id = $8,
            version = version + 1, updated_at = now()
         WHERE id = $1 AND version = $9
         RETURNING *",
    )
    .bind(current.id)
    .bind(&pins.protocol)
    .bind(world_pack_hash)
    .bind(&pins.work_instruction)
    .bind(&pins.job_template)
    .bind(&pins.sw_release)
    .bind(main)
    .bind(backup)
    .bind(current.version)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or_else(|| {
        promotion_refused(
            codes::CHANGED_WHILE_PROMOTING,
            "the solution changed after the gate judged it — run the promotion again".to_owned(),
        )
    })?;
    crate::solution_fleets::settle(tx, promoted.id, main, backup).await?;
    // The operational overrides follow the site, not the solution row
    // (ADR-068): a repair that is not finished is still not finished under the new
    // design, so the incoming live solution inherits what the outgoing one had
    // turned off. They move rather than copy: a retired solution's overrides would
    // read as a second "currently off" list nobody can act on. Rows whose object the
    // new drawing lacks are dropped on the way.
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
            "fleet": {
                "main": promoted.fleet_sw_instance_id,
                "backup": promoted.fleet_backup_sw_instance_id,
                "inherited": displaced.is_some(),
            },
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

/// A protocol version as read for pinning: id, version, medium, active-low and body.
type PinnedProtocolRow = (
    Uuid,
    i32,
    String,
    bool,
    sqlx::types::Json<super::protocols::ProtocolBody>,
);

fn pinned_protocol(
    (id, version, medium, active_low, body): PinnedProtocolRow,
) -> probe_world::PinnedProtocol {
    probe_world::PinnedProtocol::new(
        id.to_string(),
        u32::try_from(version).unwrap_or_default(),
        medium,
        active_low,
        body.0,
    )
}

/// The protocol pins this promotion writes, and whether they all resolve
/// (ADR-063). A **draft** pins every protocol its overlay references, at the
/// protocol's head version: a protocol edited after this point becomes a new
/// version and the pin keeps the old one. A **retired** solution (rollback) keeps
/// the pins it went live with; resolution then means every
/// `{protocol_id, version}` still has its snapshot row.
///
/// `overlay` must be the enriched copy: the protocol is carried by the placed
/// instance's port and is absent from the stored document, so counting the stored
/// copy would always pin an empty list.
async fn protocol_pins_for(
    state: &AppState,
    current: &Solution,
    overlay: Option<&Value>,
) -> ApiResult<(Value, bool, Vec<probe_world::PinnedProtocol>)> {
    if current.lifecycle == "draft" {
        let ids = overlay
            .map(super::overlays::referenced_protocol_ids)
            .unwrap_or_default();
        if ids.is_empty() {
            return Ok((serde_json::json!([]), true, Vec::new()));
        }
        // The head and its snapshot in one statement: an in-place save between two
        // reads would pin one body and carry another in the pack.
        let heads: Vec<PinnedProtocolRow> = sqlx::query_as(
            "SELECT p.id, p.version, v.medium, v.active_low, v.body
                 FROM protocols p
                 JOIN protocol_versions v ON v.protocol_id = p.id AND v.version = p.version
                 WHERE p.id = ANY($1) ORDER BY p.id",
        )
        .bind(&ids)
        .fetch_all(&state.pool)
        .await?;
        let pins: Vec<Value> = heads
            .iter()
            .map(|(id, version, ..)| serde_json::json!({ "protocol_id": id, "version": version }))
            .collect();
        let resolved = heads.len() == ids.len();
        let bodies = heads.into_iter().map(pinned_protocol).collect();
        return Ok((Value::Array(pins), resolved, bodies));
    }
    // A rollback runs its recorded pack, which already carries its bodies.
    let pins = current.protocol_pins.clone();
    let Some(items) = pins.as_array() else {
        return Ok((serde_json::json!([]), false, Vec::new()));
    };
    for pin in items {
        let id = pin
            .get("protocol_id")
            .and_then(Value::as_str)
            .and_then(|s| Uuid::parse_str(s).ok());
        let version = pin.get("version").and_then(Value::as_i64);
        let (Some(id), Some(version)) = (id, version) else {
            return Ok((pins, false, Vec::new()));
        };
        let resolves: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM protocol_versions WHERE protocol_id = $1 AND version = $2)",
        )
        .bind(id)
        .bind(i32::try_from(version).unwrap_or(i32::MAX))
        .fetch_one(&state.pool)
        .await?;
        if !resolves {
            return Ok((pins, false, Vec::new()));
        }
    }
    Ok((pins, true, Vec::new()))
}

/// Which tables one master-data domain's declaration-to-pin rule reads.
#[derive(Clone, Copy)]
struct MasterPinSpec {
    /// The head row: a draft reads its head version here.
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

/// Declaration to pin, shared by work instructions and job templates.
///
/// A draft freezes **what it declares now, at each head's current version**: the
/// same move `protocol_pins_for` makes from overlay references, at the same moment
/// (promotion). A non-draft carries the pins it already froze: a live definition
/// is immutable (ADR-020), so all that happens here is re-checking that each pin
/// still resolves.
///
/// The second value answers *"does everything pinned exist?"* and feeds the
/// `pins_resolve` check, exactly as the protocol and SW pins do.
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
        // An entry that does not parse is garbage the gate must block. A repeated id
        // is one head, so it is compared once.
        let all_parsed = ids.len() == declared_count;
        ids.sort_unstable();
        ids.dedup();
        if ids.is_empty() {
            // An empty declaration pins nothing, and that passes.
            return Ok((Value::Array(Vec::new()), all_parsed));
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
        return Ok((Value::Array(frozen), all_parsed && heads.len() == ids.len()));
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

/// Declaration to pin for software.
///
/// A draft freezes **each declared family's newest release**, by the same order
/// the family row uses for `latest_version` (`created_at DESC, version DESC`): if
/// promotion picked differently from what the screen calls "latest", the two would
/// disagree about the same word. A non-draft keeps what it froze and only
/// re-checks that each pin still resolves; a release withdrawn under a live
/// solution fails `pins_resolve` rather than going unnoticed.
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

/// What promotion freezes: four domains, one rule each, written together.
struct PromotionPins {
    protocol: Value,
    /// The bodies of `protocol`, for the pack a draft's promotion assembles; empty
    /// for a rollback, whose recorded pack already carries them.
    protocol_bodies: Vec<probe_world::PinnedProtocol>,
    work_instruction: Value,
    job_template: Value,
    sw_release: Value,
}

/// Gather the four pin sets concurrently, and say whether every pin resolves
/// (an input of `pins_resolve`).
async fn promotion_pins_for(
    state: &AppState,
    current: &Solution,
    overlay: Option<&Value>,
) -> ApiResult<(PromotionPins, bool)> {
    let (
        (protocol, protocol_ok, protocol_bodies),
        (work_instruction, work_ok),
        (job_template, job_ok),
        (sw_release, sw_release_ok),
    ) = tokio::try_join!(
        protocol_pins_for(state, current, overlay),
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
            protocol_bodies,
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

/// The fleet install of solution `id`'s redundant pair whose host holds the
/// witness lease now. The pair is the one row both installs belong to; a lease
/// let go or never taken is no holder.
async fn active_fleet_install(pool: &sqlx::PgPool, id: Uuid) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT i.id FROM solutions s
           JOIN fleet_pairs p
             ON s.fleet_sw_instance_id IN (p.main_install_id, p.backup_install_id)
            AND s.fleet_backup_sw_instance_id IN (p.main_install_id, p.backup_install_id)
           JOIN sw_instances i
             ON i.id IN (s.fleet_sw_instance_id, s.fleet_backup_sw_instance_id)
            AND lower(i.host_name) = lower(p.holder_host)
          WHERE s.id = $1 AND p.holder_epoch IS NOT NULL
          LIMIT 1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
}

/// What a live start checks besides the lifecycle: a world pack on record (the
/// fleet would keep whatever world it had without one), and, as a warning in the
/// log, fleet installs off the release the solution pinned.
async fn check_live_start(pool: &sqlx::PgPool, current: &Solution) -> ApiResult<()> {
    for drift in fleet_sw_drift(pool, current.id).await? {
        tracing::warn!(
            solution = %current.id,
            host = %drift.host,
            package = %drift.package,
            pinned = %drift.pinned,
            installed = %drift.installed,
            "starting live on a fleet install off the release the solution pinned"
        );
    }
    if current.world_pack_hash.is_none() {
        return Err(promotion_refused(
            codes::LIVE_NEEDS_WORLD_PACK,
            "this live solution has no world pack on record, so its fleet would keep \
            whatever world it had — clone it and promote the clone"
                .to_owned(),
        ));
    }
    Ok(())
}

/// The fleet installs of a live or retired solution that run another release of
/// a pinned package than its pin. A draft pins nothing, so it has none.
async fn fleet_sw_drift(pool: &sqlx::PgPool, id: Uuid) -> Result<Vec<FleetSwDrift>, sqlx::Error> {
    let rows: Vec<(String, String, String, String)> = sqlx::query_as(
        "SELECT i.host_name, p.name, pin->>'version', r.version
           FROM solutions s
           JOIN sw_instances i ON i.id IN (s.fleet_sw_instance_id, s.fleet_backup_sw_instance_id)
           JOIN sw_release_artifacts a ON a.id = i.artifact_id
           JOIN sw_releases r ON r.id = a.release_id
           JOIN sw_packages p ON p.id = r.package_id
           JOIN LATERAL jsonb_array_elements(s.sw_release_pins) pin
             ON pin->>'package_id' = r.package_id::text
          WHERE s.id = $1 AND s.lifecycle <> 'draft'
            AND pin->>'release_id' <> r.id::text
          ORDER BY i.host_name, p.name",
    )
    .bind(id)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(host, package, pinned, installed)| FleetSwDrift {
            host,
            package,
            pinned,
            installed,
        })
        .collect())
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
/// together with its audit row. `expected` rides in the predicate so an If-Match
/// on start/stop is as atomic as the CRUD writes.
///
/// `None` = the predicate matched no row, and the caller disambiguates between a
/// stale If-Match and the row vanishing since its fetch: an unconditional 412
/// would mislabel a request without a precondition whose row was concurrently
/// deleted, sending clients into a 412-recovery loop against a 404.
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Only a pack that was read and found wanting refuses a rollback; a database
    /// that did not answer comes back as itself.
    #[test]
    fn a_rollback_is_refused_only_for_what_was_checked() {
        let hash = || "h".to_owned();
        assert_eq!(
            rollback_refusal_code(PackError::Missing { hash: hash() }).ok(),
            Some(codes::ROLLBACK_PACK_MISSING)
        );
        let unreadable = serde_json::from_str::<Value>("{").expect_err("not JSON");
        assert_eq!(
            rollback_refusal_code(PackError::Unreadable {
                hash: hash(),
                source: unreadable,
            })
            .ok(),
            Some(codes::ROLLBACK_PACK_MISMATCH)
        );
        assert_eq!(
            rollback_refusal_code(PackError::HashMismatch {
                hash: hash(),
                rebuilt: "r".to_owned(),
            })
            .ok(),
            Some(codes::ROLLBACK_PACK_MISMATCH)
        );
        assert!(
            rollback_refusal_code(PackError::Database {
                hash: hash(),
                source: sqlx::Error::PoolTimedOut,
            })
            .is_err()
        );
    }
}
