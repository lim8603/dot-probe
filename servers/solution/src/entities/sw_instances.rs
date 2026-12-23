//! `sw_instances`: the third software tier, the install. See ADR-046.
//!
//! An instance is not only a record but a remote hand. With `probe-agent` on a host, the order
//! simulator, robot simulator, fleet control and robot drive are started on that host from the
//! screen. The question this module answers, "which model and version runs in which
//! organization", falls out of that remote operation.
//!
//! # Tiers
//!
//! `SwPackage` (family, the model) -> `SwRelease` (version) -> `SwReleaseArtifact` (per-OS
//! build) -> `SwInstance` (install).
//!
//! An install points at an artifact, because what a host actually holds is one OS build. Family,
//! version, OS and deployment target are all derived, and the view carries them. The install
//! rule "no build for this host's OS, nothing to pick" follows directly from the schema.
//!
//! # Organization: once per host
//!
//! The organization is the owner, and ownership follows the host (ADR-030). The host's
//! `probe-agent` row carries it, and the other installs on that host inherit it through
//! `agent_instance_id`. The two tiers above are a vendor catalog with no owner; they carry a
//! manufacturer instead (another role in the same directory).
//!
//! # How rows are created
//!
//! `Discovered` rows are created by approving a discovery candidate
//! ([`crate::entities::agent_discovery`]). `Manual` rows are registered by a person through this
//! module; that path stays because some sites cannot be reached by discovery broadcasts.

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::get;
use axum::{Json, Router};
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

/// The list reads the view, so that one row states organization, model and version. Writes go
/// to the base table (`sw_instances`).
const SPEC: ListSpec = ListSpec {
    table: "sw_instances_list",
    sortable: &[
        "host_name",
        "package_name",
        "release_version",
        "state",
        "installed_at",
        "last_seen_at",
        "created_at",
        "updated_at",
    ],
    filter_exact: &[
        ("organization_id", ExactKind::Uuid),
        ("artifact_id", ExactKind::Uuid),
        // Two derived filters: by family (the drill-down chip of the instance list) and by release
        // ("hosts running this version"). With only the artifact id, the screen would have to split
        // the query per OS.
        ("package_id", ExactKind::Uuid),
        ("release_id", ExactKind::Uuid),
        ("os", ExactKind::Text),
        ("state", ExactKind::Text),
        ("source", ExactKind::Text),
        ("target_device_type", ExactKind::Text),
        // "What this host is", set by a person at approval.
        ("host_kind", ExactKind::Text),
        // "Which software runs on this robot": the direction the robot detail asks from.
        ("robot_instance_id", ExactKind::Uuid),
        ("equipment_id", ExactKind::Uuid),
        // "What else runs on this host": an install's start order is read against its neighbours.
        ("agent_instance_id", ExactKind::Uuid),
    ],
    filter_like: &[
        "host_name",
        "host_address",
        "package_name",
        "release_version",
        // Search by the names people know. A 200-robot site has 400+ instances, and a host name is
        // whatever the PC got when it was set up, which does not connect to "robot 110"; with only
        // the IP left as a clue, people compare by eye. That is why an install binds to a robot or
        // equipment and why the view carries the serial number and equipment name.
        "robot_serial_number",
        "equipment_name",
    ],
};

/// Where a row came from: `Manual` (registered by a person) or `Discovered` (approved from a
/// discovery candidate).
const SOURCES: [&str; 2] = ["Manual", "Discovered"];

/// Remotely observed state. The default is `Unknown`: a row registered by hand has not been
/// observed by any agent yet, and nothing unobserved is recorded as `Running`.
const STATES: [&str; 6] = [
    "Unknown",
    "Running",
    "Stopped",
    "Unresponsive",
    "Unreachable",
    "CrashLoop",
];

/// What this host is. A different axis from the package's `target_device_type`: that one says
/// where the software is meant to run, this one says what the machine is, hence the different
/// words (`charger_fw` is charger firmware; `Equipment` is the machine).
pub(crate) const HOST_KINDS: [&str; 3] = ["Server", "Robot", "Equipment"];

/// List row; one-to-one with the columns of the `sw_instances_list` view.
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SwInstance {
    pub id: Uuid,
    /// The OS build actually installed. Release, OS and family below derive from it.
    pub artifact_id: Uuid,
    /// Owner organization, effective value (ADR-030). An inheriting row has its own column empty
    /// and this value comes from its supervisor row. Filters use this column, so software owned by
    /// an organization includes the inherited installs.
    pub organization_id: Option<Uuid>,
    /// Whether the value above comes from the supervisor row; the screen shows it read-only.
    pub organization_inherited: bool,
    /// The `probe-agent` row of the same host (ADR-030). Empty on the agent row itself, and on
    /// manual rows from sites without discovery; those carry their organization directly.
    pub agent_instance_id: Option<Uuid>,
    pub host_name: String,
    pub host_address: Option<String>,
    /// What this host is: `Server`, `Robot` or `Equipment`. Set by a person at approval. A
    /// different axis from the package's `target_device_type`.
    pub host_kind: Option<String>,
    /// Which agent this row is. The key that keeps discovery and approval from registering the
    /// same machine twice: people edit the name and DHCP changes the address, but this does not
    /// change. Present only on agent rows.
    pub agent_id: Option<String>,
    pub source: String,
    pub state: String,
    pub installed_at: Option<DateTime<Utc>>,
    pub last_seen_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// The version the build belongs to.
    pub release_id: Uuid,
    /// Host OS; strictly, the OS of the installed build.
    pub os: String,
    /// SHA-256 of the build, for asking whether what runs is the bytes the ledger names.
    pub package_hash: String,
    /// The family.
    pub package_id: Uuid,
    pub package_name: String,
    pub release_version: String,
    /// Deployment target label of the family. It does not gate installation.
    pub target_device_type: String,
    /// Supplier of the family; a different axis from the owner of this install.
    pub package_manufacturer_id: Option<Uuid>,
    /// Owner organization name, when set. For inherited rows, the supervisor's organization.
    pub organization_name: Option<String>,
    /// The robot this install belongs to. When both this and `equipment_id` are empty, the host is
    /// not a machine at all, as with the fleet server or the order simulator (ADR-048).
    pub robot_instance_id: Option<Uuid>,
    /// The equipment this install belongs to.
    pub equipment_id: Option<Uuid>,
    /// People pick a robot by serial number, not by UUID.
    pub robot_serial_number: Option<String>,
    /// Equipment name.
    pub equipment_name: Option<String>,
    /// What the host agent does when it dies on its own: `off`, `on_failure` or
    /// `on_failure_rollback`.
    pub restart_policy: String,
    /// Where this install's service is reached (`http://` or `https://`) when the host
    /// address and the default port are not it. `None` = derived. See ADR-082.
    pub service_url: Option<String>,
    /// Where a browser reaches this install's console when the host address and
    /// the default port are not it: a fleet's socket (`ws://` or `wss://`), an
    /// order simulator's surface (`http://` or `https://`). `None` = derived.
    pub console_url: Option<String>,
    /// What the host agent gets as start options: each override where set, the package value
    /// otherwise. `None` where no agent starts this install — the agent row itself, or a row
    /// with no agent.
    #[schema(value_type = Option<crate::entities::sw_autostart::AutostartValues>)]
    pub autostart: Option<SqlxJson<crate::entities::sw_autostart::AutostartValues>>,
    /// The start-option fields this install overrides, by their API names (`enabled`,
    /// `start_delay_secs`, `start_order`, `after_agent_restart`).
    pub autostart_overridden: Vec<String>,
}

/// Base table row, returned by writes: the view is read-only, so `RETURNING *` cannot give the
/// derived columns. The alternative, a second read after every write, costs a round trip, so
/// writes answer in this narrower shape than list and detail.
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SwInstanceRow {
    pub id: Uuid,
    pub artifact_id: Uuid,
    /// The row's own column: unlike the view's effective value, it is empty on inheriting rows.
    pub organization_id: Option<Uuid>,
    pub agent_instance_id: Option<Uuid>,
    pub host_name: String,
    pub host_address: Option<String>,
    /// What this host is: `Server`, `Robot` or `Equipment`. Set by a person at approval. A
    /// different axis from the package's `target_device_type`.
    pub host_kind: Option<String>,
    /// Which agent this row is. The key that keeps discovery and approval from registering the
    /// same machine twice: people edit the name and DHCP changes the address, but this does not
    /// change. Present only on agent rows.
    pub agent_id: Option<String>,
    pub source: String,
    pub state: String,
    pub installed_at: Option<DateTime<Utc>>,
    pub last_seen_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub robot_instance_id: Option<Uuid>,
    pub equipment_id: Option<Uuid>,
    /// What the host agent does when it dies on its own.
    pub restart_policy: String,
    /// Service address override (`http://` or `https://`); `None` = derived.
    pub service_url: Option<String>,
    /// Console address override (a fleet's `ws://` or `wss://`, an order
    /// simulator's `http://` or `https://`); `None` = derived.
    pub console_url: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertSwInstance {
    /// The installed build (family x version x OS). An artifact rather than a release, because
    /// what a host holds is one OS build.
    pub artifact_id: Uuid,
    pub host_name: String,
    pub host_address: Option<String>,
    /// What this host is: `Server`, `Robot` or `Equipment`. Set at approval. Each row stores its
    /// own value; unlike the organization, it is not inherited from the agent row.
    pub host_kind: Option<String>,
    /// Owner organization; `null` clears it. Rejected together with `agent_instance_id`: an
    /// inheriting row that carried its own organization would hold one fact in two places, and once
    /// they differ nothing can tell which is true (ADR-030).
    pub organization_id: Option<Uuid>,
    /// The supervisor row of the same host. Installs happen through the agent, so the creator
    /// already knows it. The organization is inherited from it.
    pub agent_instance_id: Option<Uuid>,
    #[serde(default = "default_source")]
    pub source: String,
    #[serde(default = "default_state")]
    pub state: String,
    pub installed_at: Option<DateTime<Utc>>,
    pub last_seen_at: Option<DateTime<Utc>>,
    /// The robot this install belongs to. Given at install time; at approval it is not yet known
    /// what will be installed.
    pub robot_instance_id: Option<Uuid>,
    /// The equipment this install belongs to. Cannot be set together with the robot.
    pub equipment_id: Option<Uuid>,
    /// Service address override, `http://` or `https://` (422 otherwise). Absent =
    /// keep; `null` or empty = clear, so the address is derived from the host. Absent
    /// keeps rather than clears so a client that does not know the field leaves it
    /// alone. See ADR-082.
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    pub service_url: Option<Option<String>>,
    /// Console address override, a fleet's `ws://` or `wss://` or an order
    /// simulator's `http://` or `https://`; same rules.
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    pub console_url: Option<Option<String>>,
}

/// Tells an explicit `null` (`Some(None)`) from an absent key (`None`, via `default`).
// The three states (absent, null, value) are the contract; serde has no other shape
// for them.
#[allow(clippy::option_option)]
fn present<'de, D>(deserializer: D) -> Result<Option<Option<String>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Option::<String>::deserialize(deserializer).map(Some)
}

/// An address override as stored: trimmed, empty = none. Refuses one without an
/// allowed scheme and a host after it.
fn address(field: &str, value: Option<&str>, schemes: &[&str]) -> ApiResult<Option<String>> {
    let Some(value) = value.map(str::trim).filter(|v| !v.is_empty()) else {
        return Ok(None);
    };
    let lower = value.to_ascii_lowercase();
    if schemes
        .iter()
        .any(|scheme| lower.starts_with(scheme) && lower.len() > scheme.len())
    {
        Ok(Some(value.to_owned()))
    } else {
        let code = if field == "service_url" {
            codes::SW_INSTANCE_SERVICE_URL_SCHEME
        } else {
            codes::SW_INSTANCE_CONSOLE_URL_SCHEME
        };
        Err(ApiError::coded(
            StatusCode::UNPROCESSABLE_ENTITY,
            code,
            [],
            format!("{field} must start with {}", schemes.join(" or ")),
        ))
    }
}

/// The two address overrides of `body`, validated: `None` = absent (keep).
type Addresses = (Option<Option<String>>, Option<Option<String>>);

fn addresses(body: &UpsertSwInstance) -> ApiResult<Addresses> {
    let service = body
        .service_url
        .as_ref()
        .map(|v| address("service_url", v.as_deref(), &["http://", "https://"]))
        .transpose()?;
    let console = body
        .console_url
        .as_ref()
        .map(|v| {
            address(
                "console_url",
                v.as_deref(),
                &["ws://", "wss://", "http://", "https://"],
            )
        })
        .transpose()?;
    Ok((service, console))
}

fn default_source() -> String {
    "Manual".to_owned()
}

fn default_state() -> String {
    "Unknown".to_owned()
}

/// Checks a value against its vocabulary before the CHECK constraint does, so the caller sees
/// the allowed values instead of a constraint name.
fn validate_vocab(value: &str, allowed: &[&str], field: &str) -> ApiResult<()> {
    if allowed.contains(&value) {
        Ok(())
    } else {
        Err(ApiError::Validation(format!(
            "{field} must be one of {}",
            allowed.join(" / ")
        )))
    }
}

fn validate(body: &UpsertSwInstance) -> ApiResult<()> {
    if body.host_name.trim().is_empty() {
        return Err(ApiError::Validation("host_name must not be empty".into()));
    }
    // The address reaches other hosts' time settings and connection strings; a space or a
    // line break there would smuggle in words of the caller's choosing.
    if body
        .host_address
        .as_deref()
        .is_some_and(|a| a.chars().any(|c| c.is_whitespace() || c.is_control()))
    {
        return Err(ApiError::coded(
            StatusCode::UNPROCESSABLE_ENTITY,
            codes::SW_INSTANCE_HOST_ADDRESS_SPACES,
            [],
            "host_address must be a host and port with no spaces or line breaks",
        ));
    }
    // An install binds to at most one machine. The CHECK constraint is the last line, but
    // rejecting here tells the caller what is wrong instead of a constraint name.
    if body.robot_instance_id.is_some() && body.equipment_id.is_some() {
        return Err(ApiError::Validation(
            "a software instance binds to at most one machine — set robot_instance_id or \
             equipment_id, not both"
                .into(),
        ));
    }
    // An inheriting row carries no organization of its own (ADR-030). The CHECK constraint is the
    // last line, but rejecting here tells the caller which field to clear.
    if body.agent_instance_id.is_some() && body.organization_id.is_some() {
        return Err(ApiError::Validation(
            "an instance that inherits from its host agent carries no organization of its own — \
             clear organization_id or clear agent_instance_id"
                .into(),
        ));
    }
    if let Some(kind) = &body.host_kind {
        validate_vocab(kind, &HOST_KINDS, "host_kind")?;
    }
    // A binding follows the kind. If they disagree one of them is false, and there is no way to
    // tell which. The reverse is not enforced: kind `Robot` with no robot chosen yet is normal.
    let kind = body.host_kind.as_deref();
    if body.robot_instance_id.is_some() && kind != Some("Robot") {
        return Err(ApiError::Validation(
            "robot_instance_id requires host_kind = Robot".into(),
        ));
    }
    if body.equipment_id.is_some() && kind != Some("Equipment") {
        return Err(ApiError::Validation(
            "equipment_id requires host_kind = Equipment".into(),
        ));
    }
    validate_vocab(&body.source, &SOURCES, "source")?;
    validate_vocab(&body.state, &STATES, "state")
}

/// `/sw-instances` CRUD routes.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/sw-instances", get(list).post(create))
        .route(
            "/sw-instances/{id}",
            get(get_one).put(update).delete(delete),
        )
}

async fn list(
    State(state): State<AppState>,
    Query(raw): Query<HashMap<String, String>>,
) -> ApiResult<Json<Paged<SwInstance>>> {
    let params = PageParams::from_query(&raw)?;
    Ok(Json(fetch_page(&state.pool, &SPEC, &params, None).await?))
}

async fn get_one(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Response> {
    let row = sqlx::query_as::<_, SwInstance>("SELECT * FROM sw_instances_list WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok(json_with_etag(row.updated_at, row))
}

async fn create(
    State(state): State<AppState>,
    user: crate::auth::AuthUser,
    Json(body): Json<UpsertSwInstance>,
) -> ApiResult<(StatusCode, Json<SwInstanceRow>)> {
    crate::auth::require_sw_install(&user)?;
    validate(&body)?;
    let (service_url, console_url) = addresses(&body)?;
    let row = sqlx::query_as::<_, SwInstanceRow>(
        "INSERT INTO sw_instances
            (artifact_id, organization_id, host_name, host_address, host_kind,
             source, state, installed_at, last_seen_at,
             robot_instance_id, equipment_id, agent_instance_id, service_url, console_url)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)
         RETURNING *",
    )
    .bind(body.artifact_id)
    .bind(body.organization_id)
    .bind(body.host_name.trim())
    .bind(&body.host_address)
    .bind(&body.host_kind)
    .bind(&body.source)
    .bind(&body.state)
    .bind(body.installed_at)
    .bind(body.last_seen_at)
    .bind(body.robot_instance_id)
    .bind(body.equipment_id)
    .bind(body.agent_instance_id)
    .bind(service_url.flatten())
    .bind(console_url.flatten())
    .fetch_one(&state.pool)
    .await?;
    Ok((StatusCode::CREATED, Json(row)))
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    user: crate::auth::AuthUser,
    headers: HeaderMap,
    Json(body): Json<UpsertSwInstance>,
) -> ApiResult<Response> {
    crate::auth::require_sw_install(&user)?;
    validate(&body)?;
    let (service_url, console_url) = addresses(&body)?;
    let expected = expected_updated_at(&headers)?;
    let row = sqlx::query_as::<_, SwInstanceRow>(
        "UPDATE sw_instances SET
            artifact_id = $2, organization_id = $3, host_name = $4, host_address = $5,
            host_kind = $6, source = $7, state = $8, installed_at = $9, last_seen_at = $10,
            robot_instance_id = $11, equipment_id = $12, agent_instance_id = $14,
            service_url = CASE WHEN $15 THEN $16 ELSE service_url END,
            console_url = CASE WHEN $17 THEN $18 ELSE console_url END,
            updated_at = now()
         WHERE id = $1 AND ($13::timestamptz IS NULL OR updated_at = $13)
         RETURNING *",
    )
    .bind(id)
    .bind(body.artifact_id)
    .bind(body.organization_id)
    .bind(body.host_name.trim())
    .bind(&body.host_address)
    .bind(&body.host_kind)
    .bind(&body.source)
    .bind(&body.state)
    .bind(body.installed_at)
    .bind(body.last_seen_at)
    .bind(body.robot_instance_id)
    .bind(body.equipment_id)
    .bind(expected)
    .bind(body.agent_instance_id)
    .bind(service_url.is_some())
    .bind(service_url.flatten())
    .bind(console_url.is_some())
    .bind(console_url.flatten())
    .fetch_optional(&state.pool)
    .await?;
    match row {
        Some(row) => Ok(json_with_etag(row.updated_at, row)),
        None => Err(stale_or_missing(&state.pool, "sw_instances", id).await),
    }
}

/// `agent_id`, `host_address` and `enrolled_at` of a deleted row.
type Deleted = (
    Option<String>,
    Option<String>,
    Option<DateTime<Utc>>,
    Option<String>,
);

async fn delete(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    user: crate::auth::AuthUser,
    headers: HeaderMap,
) -> ApiResult<StatusCode> {
    // Removing an install needs the same role as installing: deleting what runs from the ledger
    // is the riskier of the two.
    crate::auth::require_sw_install(&user)?;
    let expected = expected_updated_at(&headers)?;
    let deleted: Option<Deleted> = sqlx::query_as(
        "DELETE FROM sw_instances
         WHERE id = $1 AND ($2::timestamptz IS NULL OR updated_at = $2)
         RETURNING agent_id, host_address, enrolled_at, agent_owner_token",
    )
    .bind(id)
    .bind(expected)
    .fetch_optional(&state.pool)
    .await
    .map_err(|err| {
        const BY_SOLUTION: &str = "a solution names this install — take it off the solution first";
        const IN_PAIR: &str = "this install is in a fleet pair — remove the pair first";
        let by_solution = codes::SW_INSTANCE_USED_BY_SOLUTION;
        let in_pair = codes::SW_INSTANCE_IN_FLEET_PAIR;
        still_held(
            err,
            &[
                (
                    "solutions_fleet_sw_instance_id_fkey",
                    by_solution,
                    BY_SOLUTION,
                ),
                (
                    "solutions_fleet_backup_sw_instance_id_fkey",
                    by_solution,
                    BY_SOLUTION,
                ),
                (
                    "solutions_sim_order_sw_instance_id_fkey",
                    by_solution,
                    BY_SOLUTION,
                ),
                (
                    "solutions_sim_robot_sw_instance_id_fkey",
                    by_solution,
                    BY_SOLUTION,
                ),
                ("fleet_pairs_main_install_id_fkey", in_pair, IN_PAIR),
                ("fleet_pairs_backup_install_id_fkey", in_pair, IN_PAIR),
                (
                    "sw_instances_agent_instance_id_fkey",
                    codes::SW_INSTANCE_HOSTS_INSTALLS,
                    "installs are served by this host agent — delete them first",
                ),
            ],
        )
    })?;
    let Some((agent_id, address, enrolled_at, token)) = deleted else {
        return Err(stale_or_missing(&state.pool, "sw_instances", id).await);
    };
    // An enrolled agent's row going means this server lets the host go, so another server can
    // take it without a take-over. Best effort and off the response: the row is already gone.
    if let (Some(_), Some(address), Some(_)) = (agent_id, address, enrolled_at) {
        let (server_id, _) = crate::entities::settings::server_identity(&state.pool).await?;
        tokio::spawn(async move {
            crate::enrollment::leave(&address, &server_id, token.as_deref()).await;
        });
    }
    Ok(StatusCode::NO_CONTENT)
}
