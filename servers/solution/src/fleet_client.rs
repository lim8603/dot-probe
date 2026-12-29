//! Solution → Fleet gRPC — keeping a running fleet's robots in step with
//! master data (ADR-038 for what a declaration means, ADR-039 for when it
//! travels).
//!
//! `InitFleet` starts the fleet with the first snapshot aboard; `SyncFleet`
//! carries every snapshot after it. Without the second, changing a capability
//! would mean stopping and starting the solution — a line stoppage for what the
//! field treats as routine (swapping a broken robot, adding a line).
//!
//! What is declared is **ownership**, not the roster that will work (ADR-039):
//! `solutions.robot_assignments` says which units are this solution's, and which
//! of them can be commanded right now is the fleet's to know, moment by moment.
//! The two are not the same set — a unit lent from another floor works here
//! without ever appearing here, and a unit powered off for repair stays here
//! without working.
//!
//! So only the solution's own units go. Pushing the whole site would let one
//! stranger's bad capability refuse a start it had no part in.

use futures_util::StreamExt as _;
use probe_proto::fleet::fleet_service_client::FleetServiceClient;
use probe_proto::fleet::{
    Actor, ApplyMode, InitFleetRequest, JobTemplateConfig, JobTemplateSet, ObjectOverride,
    OpenSessionRequest, OverrideSet, RobotConfig, RobotRoster, ShutdownFleetRequest,
    SoftwareUpdateInstalledRequest, SoftwareUpdateOutcome, SoftwareUpdateSettledRequest, StopMode,
    SyncFleetRequest, sync_fleet_request::Snapshot,
};
use probe_proto::order::{OrderStep, StepKind};
use serde_json::Value;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use std::time::Duration;
use uuid::Uuid;

/// Where the fleet's gRPC lives; unset means no fleet to commission.
const FLEET_GRPC_URL: &str = "FLEET_GRPC_URL";

/// Master data is saved through an HTTP request that then pushes to the fleet.
/// An unreachable fleet must not hold that request open — the save already
/// committed, and the retry path is explicit (`POST /solutions/{id}/sync-fleet`).
const FLEET_CONNECT_TIMEOUT: Duration = Duration::from_secs(3);

/// One robot as master data declares it.
#[derive(Debug, sqlx::FromRow)]
struct RobotRow {
    id: Uuid,
    model_id: Uuid,
    serial_number: String,
    manufacturer: Option<String>,
    model_capabilities: Value,
    capabilities_override: Option<Value>,
    model_params: Value,
    capability_params_override: Option<Value>,
    width_mm: Option<i32>,
    depth_mm: Option<i32>,
    path_deviation_mm: Option<i32>,
    heading_deviation_deg: Option<i32>,
    field_side_margin_mm: i32,
    field_front_margin_mm: Option<i32>,
}

impl RobotRow {
    /// Override replaces rather than merges — that is what the column name
    /// promises, and a merge would make "this unit cannot do X" unsayable.
    fn declared_capabilities(&self) -> Vec<String> {
        let source = self
            .capabilities_override
            .as_ref()
            .unwrap_or(&self.model_capabilities);
        source
            .as_array()
            .map(|entries| {
                entries
                    .iter()
                    .filter_map(|e| e.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The parameters of the capabilities the unit declares, as the roster
    /// carries them; the unit's own replace its model's, as its capabilities do.
    ///
    /// One of a capability it does not declare is left out: a unit that lost a
    /// capability its model has keeps the model's row. So is one the contract
    /// does not read, which a row saved before it was checked may hold: the
    /// fleet refuses a whole roster for it.
    fn declared_params(&self) -> std::collections::HashMap<String, String> {
        let declared = self.declared_capabilities();
        let source = self
            .capability_params_override
            .as_ref()
            .unwrap_or(&self.model_params);
        let Some(params) = source.as_object() else {
            return std::collections::HashMap::new();
        };
        params
            .iter()
            .filter(|(id, _)| declared.contains(id))
            .filter(
                |(id, param)| match probe_fleet_interface::Capabilities::check_param(param) {
                    Ok(()) => true,
                    Err(why) => {
                        tracing::warn!(
                            robot = %self.serial_number,
                            capability = %id,
                            why,
                            "capability parameter left out of the roster"
                        );
                        false
                    }
                },
            )
            .map(|(id, param)| (id.clone(), param.to_string()))
            .collect()
    }
}

/// Robot instances a solution assigns to itself (ADR-073).
///
/// `instances` holds instance **ids** — what validation, the placement views
/// and the model swap use. A value that is not an id names nothing rather than
/// being guessed at. `model_id` only groups the row for the operator.
fn assigned_instances(assignments: &Value) -> Vec<Uuid> {
    let Some(rows) = assignments.as_array() else {
        return Vec::new();
    };
    let mut ids: Vec<Uuid> = Vec::new();
    for row in rows {
        let Some(instances) = row.get("instances").and_then(Value::as_array) else {
            continue;
        };
        for id in instances
            .iter()
            .filter_map(Value::as_str)
            .filter_map(|s| Uuid::parse_str(s).ok())
        {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    ids
}

/// Content hash of a roster — what lets the fleet answer "same as before" and
/// makes re-sending free (ADR-039).
///
/// Covers the robot id, the serial, the capability ids and their parameters, the footprint, the
/// deviation limits, the drive facts, the model and what it sets, in a fixed order. Position
/// must not matter: two rosters
/// that declare the same thing have to hash the same, or the no-op never fires
/// and every save re-applies. The drive facts come in query order (slots as the
/// deck lists them, pair overrides by payload name), so their text is stable.
fn roster_hash(configs: &[RobotConfig]) -> String {
    let mut lines: Vec<String> = configs
        .iter()
        .map(|c| {
            let mut caps: Vec<&str> = c.capabilities.iter().map(String::as_str).collect();
            caps.sort_unstable();
            let mut params: Vec<_> = c.capability_params.iter().collect();
            params.sort_unstable();
            // Nothing for a model that sets nothing, as before there was any to set.
            let settings = c
                .settings
                .as_ref()
                .map(|settings| format!("\u{1f}{settings:?}"))
                .unwrap_or_default();
            format!(
                "{}\u{1f}{}\u{1f}{}\u{1f}{params:?}\u{1f}{}x{}\u{1f}{}/{}\u{1f}{:?}\u{1f}{:?}\u{1f}{:?}\u{1f}{:?}\u{1f}{}\u{1f}{:?}\u{1f}{:?}{settings}",
                c.robot_id,
                c.serial_number,
                caps.join("\u{1e}"),
                c.width_mm,
                c.depth_mm,
                c.path_deviation_mm,
                c.heading_deviation_deg,
                c.max_payload_kg,
                c.slots,
                c.drive,
                c.pair_limits,
                c.model_id,
                c.field_side_margin_mm,
                c.field_front_margin_mm
            )
        })
        .collect();
    lines.sort_unstable();

    let mut hasher = Sha256::new();
    for line in lines {
        hasher.update(line.as_bytes());
        hasher.update([b'\n']);
    }
    hex::encode(hasher.finalize())
}

/// The robots master data says this solution owns, as the fleet wants them.
///
/// `None` when the solution assigns no units. That is said out loud rather than
/// quietly substituting the whole site, which would declare robots this solution
/// does not own.
///
/// Public so an integration test can check the join against a real database.
///
/// # Errors
/// The database's message.
pub async fn own_roster(
    pool: &PgPool,
    solution_id: Uuid,
) -> Result<Option<Vec<RobotConfig>>, String> {
    let assignments: Value =
        sqlx::query_scalar("SELECT robot_assignments FROM solutions WHERE id = $1")
            .bind(solution_id)
            .fetch_one(pool)
            .await
            .map_err(|e| format!("could not read the solution's robot assignments: {e}"))?;
    let ids = assigned_instances(&assignments);
    if ids.is_empty() {
        return Ok(None);
    }

    let rows = sqlx::query_as::<_, RobotRow>(
        // The manufacturer is the **organization's name** (ADR-030): the reference is
        // a uuid, so a rename does not break it, and the string sent in the VDA5050
        // header follows the current name.
        "SELECT i.id, i.model_id, i.serial_number, mo.name AS manufacturer,
                m.capabilities AS model_capabilities, i.capabilities_override,
                m.capability_params AS model_params, i.capability_params_override,
                m.width_mm, m.depth_mm, m.path_deviation_mm, m.heading_deviation_deg,
                m.field_side_margin_mm, m.field_front_margin_mm
         FROM robot_instances i
         JOIN robot_models m ON m.id = i.model_id
         LEFT JOIN organizations mo ON mo.id = m.manufacturer_id
         WHERE i.id = ANY($1)
         ORDER BY i.serial_number",
    )
    .bind(&ids)
    .fetch_all(pool)
    .await
    .map_err(|e| format!("could not read robot master data: {e}"))?;

    // An assignment naming a unit that master data does not have is the
    // operator's to fix, but it is not a reason to keep the fleet uninformed
    // about the units that do exist.
    for id in &ids {
        if !rows.iter().any(|row| &row.id == id) {
            tracing::warn!(
                solution = %solution_id,
                instance = %id,
                "assigned robot is not in master data — not declared"
            );
        }
    }

    let mut models: Vec<Uuid> = rows.iter().map(|row| row.model_id).collect();
    models.sort_unstable();
    models.dedup();
    let mut drives = crate::fleet_drive::model_drives(pool, &models).await?;
    let settings = crate::entities::robot_settings::of_models(pool, &models).await?;

    Ok(Some(
        rows.iter()
            .map(|row| {
                // Robots of one model share its facts; each config gets a copy.
                let drive = drives.get_mut(&row.model_id).map_or_else(
                    crate::fleet_drive::ModelDrive::default,
                    |d| crate::fleet_drive::ModelDrive {
                        max_payload_kg: d.max_payload_kg,
                        slots: d.slots.clone(),
                        drive: d.drive,
                        pair_limits: d.pair_limits.clone(),
                    },
                );
                RobotConfig {
                    robot_id: row.id.to_string(),
                    serial_number: row.serial_number.clone(),
                    manufacturer: row.manufacturer.clone().unwrap_or_default(),
                    capabilities: row.declared_capabilities(),
                    capability_params: row.declared_params(),
                    width_mm: footprint_mm(row.width_mm),
                    depth_mm: footprint_mm(row.depth_mm),
                    path_deviation_mm: footprint_mm(row.path_deviation_mm),
                    heading_deviation_deg: footprint_mm(row.heading_deviation_deg),
                    max_payload_kg: drive.max_payload_kg,
                    slots: drive.slots,
                    drive: drive.drive,
                    pair_limits: drive.pair_limits,
                    model_id: row.model_id.to_string(),
                    field_side_margin_mm: u32::try_from(row.field_side_margin_mm).ok(),
                    field_front_margin_mm: row
                        .field_front_margin_mm
                        .and_then(|mm| u32::try_from(mm).ok()),
                    settings: settings
                        .get(&row.model_id)
                        .and_then(crate::fleet_robot_settings::to_pb),
                }
            })
            .collect(),
    ))
}

/// The fleet address the server has configured (`FLEET_GRPC_URL`), if any.
#[must_use]
pub fn server_fleet_url() -> Option<String> {
    std::env::var(FLEET_GRPC_URL).ok()
}

/// Fleet gRPC port an install is reached on unless its `service_url` says otherwise.
pub(crate) const DEFAULT_FLEET_GRPC_PORT: u16 = 21061;

/// Where solution `solution_id`'s fleet is reached: its fleet installs, main first
/// (with redundancy only the active one answers), or the server's fleet address
/// (`FLEET_GRPC_URL`) for a solution that chose none. `Ok(None)` when neither
/// exists: nothing to reach. See ADR-082.
///
/// # Errors
/// The database's message, the TLS material's, or an install with no address.
pub async fn fleet_addresses(pool: &PgPool, solution_id: Uuid) -> Result<Option<String>, String> {
    let installs: Vec<(Uuid, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT i.id, i.host_address, i.service_url
           FROM solutions s
           JOIN sw_instances i ON i.id IN (s.fleet_sw_instance_id, s.fleet_backup_sw_instance_id)
          WHERE s.id = $1
          ORDER BY i.id = s.fleet_sw_instance_id DESC",
    )
    .bind(solution_id)
    .fetch_all(pool)
    .await
    .map_err(|e| format!("could not read the solution's fleet installs: {e}"))?;
    if installs.is_empty() {
        return Ok(std::env::var(FLEET_GRPC_URL).ok());
    }
    let tls = probe_tls::client_material()
        .map_err(|e| format!("TLS material: {e:#}"))?
        .is_some();
    let urls = installs
        .into_iter()
        .map(|(id, host, service)| {
            install_url(
                host.as_deref(),
                service.as_deref(),
                tls,
                DEFAULT_FLEET_GRPC_PORT,
            )
            .ok_or_else(|| format!("fleet install {id} has no host address or service_url"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Some(urls.join(",")))
}

/// Fleet console port (WebSocket at `/ws`) an install is reached on unless its
/// `console_url` says otherwise.
const DEFAULT_FLEET_CONSOLE_PORT: u16 = 8081;

/// Where the console reaches solution `solution_id`'s fleet: each install's
/// `console_url`, else its host at the console port, main first (with redundancy
/// only the active one answers). `wss` when this server has TLS client material:
/// a fleet runs its console and its gRPC over TLS together. Empty for a solution
/// that chose no install — the console's own fleet address. See ADR-082.
///
/// # Errors
/// The database's message, the TLS material's, or an install with no address.
pub async fn console_addresses(pool: &PgPool, solution_id: Uuid) -> Result<Vec<String>, String> {
    let installs: Vec<(Uuid, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT i.id, i.host_address, i.console_url
           FROM solutions s
           JOIN sw_instances i ON i.id IN (s.fleet_sw_instance_id, s.fleet_backup_sw_instance_id)
          WHERE s.id = $1
          ORDER BY i.id = s.fleet_sw_instance_id DESC",
    )
    .bind(solution_id)
    .fetch_all(pool)
    .await
    .map_err(|e| format!("could not read the solution's fleet installs: {e}"))?;
    if installs.is_empty() {
        return Ok(Vec::new());
    }
    let tls = probe_tls::client_material()
        .map_err(|e| format!("TLS material: {e:#}"))?
        .is_some();
    installs
        .into_iter()
        .map(|(id, host, console)| {
            if let Some(page) = console
                .as_deref()
                .map(str::trim)
                .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
            {
                return Err(format!(
                    "fleet install {id} has console_url {page}, a page address; \
                     a fleet's console is a socket, ws:// or wss://"
                ));
            }
            console_url(host.as_deref(), console.as_deref(), tls)
                .ok_or_else(|| format!("fleet install {id} has no host address or console_url"))
        })
        .collect()
}

/// An install's console URL: its `console_url`, else `ws(s)://` its host at the
/// console port, `/ws`.
fn console_url(host_address: Option<&str>, console_url: Option<&str>, tls: bool) -> Option<String> {
    if let Some(url) = console_url.map(str::trim).filter(|u| !u.is_empty()) {
        return Some(url.to_owned());
    }
    let base = install_url(host_address, None, tls, DEFAULT_FLEET_CONSOLE_PORT)?;
    let rest = base
        .strip_prefix("https://")
        .map(|r| format!("wss://{r}"))
        .or_else(|| base.strip_prefix("http://").map(|r| format!("ws://{r}")))?;
    Some(format!("{rest}/ws"))
}

/// An install's gRPC URL: its `service_url`, else its host at `port`, `https`
/// when this server has TLS client material.
pub(crate) fn install_url(
    host_address: Option<&str>,
    service_url: Option<&str>,
    tls: bool,
    port: u16,
) -> Option<String> {
    if let Some(url) = service_url.map(str::trim).filter(|u| !u.is_empty()) {
        return Some(url.to_owned());
    }
    let host = crate::time_roles::address_only(host_address?.trim());
    if host.is_empty() {
        return None;
    }
    let scheme = if tls { "https" } else { "http" };
    let host = if host.contains(':') {
        format!("[{host}]")
    } else {
        host.to_owned()
    };
    Some(format!("{scheme}://{host}:{port}"))
}

/// Where a fleet's stop for a solution stands (PROP-003 D5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StopProgress {
    /// The fleet has let the solution go.
    pub released: bool,
    /// Missions under way that the stop waits for.
    pub blocking_missions: usize,
    /// The solution's `version` when the stop was sent: it names that stop,
    /// and a release settles that stop only (see
    /// [`crate::solution_stop::mark_released`]).
    pub stop_version: i32,
}

/// Ask the fleet to stop for `solution_id`: take nothing new and end the work
/// the solution started, or with `immediate` stop at once in the fastest safe
/// state. Asking again is safe and reports where the stop stands.
///
/// `by` is the person who asked, whom the fleet records an immediate stop with; `None` where
/// the Solution asks again of itself.
///
/// `Ok(None)` when there is nothing to stop: the solution has no fleet to
/// reach, or it is no longer stopping.
///
/// # Errors
/// The fleet could not be reached, refused the request or did not answer
/// within [`SYNC_DEADLINE`].
pub async fn shutdown_fleet(
    pool: &PgPool,
    solution_id: Uuid,
    immediate: bool,
    by: Option<Actor>,
) -> Result<Option<StopProgress>, String> {
    let Some(endpoint) = fleet_addresses(pool, solution_id).await? else {
        return Ok(None);
    };
    let mode = if immediate {
        StopMode::Immediate
    } else {
        StopMode::Graceful
    };
    // The session is read with the state: a stop asked before the solution
    // stopped and started again must not stop the new run. A solution with no
    // session is held by no fleet: there is nothing to stop.
    let Some((Some(session), stop_version)) = crate::fleet_session::stopping(pool, solution_id)
        .await
        .map_err(|e| format!("could not read the fleet session: {e}"))?
    else {
        return Ok(None);
    };
    let call = async {
        let mut client = connect(&endpoint).await?;
        Ok::<_, String>(
            client
                .shutdown_fleet(ShutdownFleetRequest {
                    envelope: Some(session_envelope(session)),
                    fleet_id: solution_id.to_string(),
                    mode: mode as i32,
                    requested_by: by,
                })
                .await,
        )
    };
    let response = match within_deadline(call).await {
        Some(Ok(Ok(response))) => response.into_inner(),
        Some(Ok(Err(e))) => {
            if is_stale(&e) {
                crate::fleet_session::end(pool, solution_id, session).await;
            }
            return Err(format!("fleet refused ShutdownFleet: {}", e.message()));
        }
        Some(Err(unreachable)) => return Err(unreachable),
        None => {
            return Err(format!(
                "the fleet did not answer ShutdownFleet within {SYNC_DEADLINE:?}"
            ));
        }
    };
    if response.released {
        crate::fleet_session::released(pool, solution_id, session)
            .await
            .map_err(|e| format!("could not end the fleet session: {e}"))?;
    }
    Ok(Some(StopProgress {
        released: response.released,
        blocking_missions: response.blocking_missions.len(),
        stop_version,
    }))
}

/// A positive model number as the wire carries it (a footprint side, a deviation
/// limit): 0 when not entered (or not positive).
fn footprint_mm(side: Option<i32>) -> u32 {
    side.and_then(|mm| u32::try_from(mm).ok()).unwrap_or(0)
}

/// Dial the fleet, with a bounded wait per address.
///
/// `addresses` is one address, or a redundant pair's two separated by commas
/// ([`fleet_addresses`]). Only the active fleet listens, so the first address
/// that takes the connection is the fleet.
async fn connect(addresses: &str) -> Result<FleetServiceClient<tonic::transport::Channel>, String> {
    // `probe_tls::grpc` decides TLS from the environment, so the Solution and
    // order-sim clients cannot drift into speaking differently to the same fleet
    // (ADR-041). With mTLS configured, this is where the Solution presents the
    // service identity the fleet checks.
    let channel = probe_tls::grpc::connect_first(addresses, FLEET_CONNECT_TIMEOUT)
        .await
        .map_err(|e| format!("fleet at {addresses} is unreachable: {e:#}"))?;
    // Sized as the fleet serves: a full page of counters rows outgrows the 4 MiB default.
    Ok(FleetServiceClient::new(channel)
        .max_decoding_message_size(probe_proto::fleet::MAX_MESSAGE_BYTES))
}

/// An envelope for a request outside any session (opening one; the counters),
/// with a fresh message id.
fn envelope() -> probe_proto::common::MessageEnvelope {
    probe_proto::common::MessageEnvelope {
        message_id: Uuid::new_v4().to_string(),
        producer: "solution".to_owned(),
        ..Default::default()
    }
}

/// An envelope for a request in `session` (ADR-084), with a fresh message id.
fn session_envelope(session: Uuid) -> probe_proto::common::MessageEnvelope {
    probe_proto::common::MessageEnvelope {
        session_id: session.to_string(),
        ..envelope()
    }
}

/// The fleet's refusal token for a request outside its current session.
const STALE_SESSION: &str = "stale_session";

/// How long the fleet may take over a start's `OpenSession` or `InitFleet`.
/// The call holds the solution's commissioning turn, which the next start or
/// hand-over waits for.
const COMMISSION_DEADLINE: Duration = Duration::from_secs(30);

/// Whether the fleet refused a request because its session is over.
fn is_stale(status: &tonic::Status) -> bool {
    status.code() == tonic::Code::FailedPrecondition && status.message().contains(STALE_SESSION)
}

/// Open a service session with the fleet and record it, not ready yet
/// (ADR-084).
async fn open_session(
    client: &mut FleetServiceClient<tonic::transport::Channel>,
    pool: &PgPool,
    solution_id: Uuid,
) -> Result<Uuid, String> {
    let opened = tokio::time::timeout(
        COMMISSION_DEADLINE,
        client.open_session(OpenSessionRequest {
            envelope: Some(envelope()),
            solution_id: solution_id.to_string(),
        }),
    )
    .await
    .map_err(|_| format!("the fleet did not answer OpenSession within {COMMISSION_DEADLINE:?}"))?;
    let session = match opened {
        Ok(response) => Uuid::parse_str(&response.into_inner().session_id)
            .map_err(|e| format!("the fleet's session id is not a UUID: {e}"))?,
        Err(e) => return Err(format!("fleet refused OpenSession: {}", e.message())),
    };
    crate::fleet_session::open(pool, solution_id, session)
        .await
        .map_err(|e| format!("could not record the fleet session: {e}"))?;
    Ok(session)
}

/// Where a running solution's syncs go.
enum SyncTarget {
    /// No fleet is configured.
    NoFleet,
    /// The solution is not running, or its start has not finished: the start
    /// carries the data.
    NotReady,
    /// The fleet, and the session to send in.
    Ready { endpoint: String, session: Uuid },
}

async fn sync_target(pool: &PgPool, solution_id: Uuid) -> Result<SyncTarget, String> {
    let Some(endpoint) = fleet_addresses(pool, solution_id).await? else {
        return Ok(SyncTarget::NoFleet);
    };
    let ready = crate::fleet_session::ready(pool, solution_id)
        .await
        .map_err(|e| format!("could not read the fleet session: {e}"))?;
    if let Some(session) = ready {
        return Ok(SyncTarget::Ready { endpoint, session });
    }
    tracing::debug!(solution = %solution_id, "the fleet's start has not finished: the sync is left to it");
    Ok(SyncTarget::NotReady)
}

/// Whether the solution's fleet takes its operating changes now (ADR-084 D2):
/// it runs, and its start has finished. A running solution with no fleet
/// configured takes them too: there is nowhere to send, and the next start
/// carries them.
///
/// # Errors
/// The database's message, or the fleet configuration's.
pub async fn fleet_ready(pool: &PgPool, solution_id: Uuid) -> Result<bool, String> {
    let (running, ready): (bool, bool) = sqlx::query_as(
        "SELECT s.state LIKE 'Running%', f.ready_at IS NOT NULL AND f.session_id IS NOT NULL
           FROM solutions s
           LEFT JOIN fleet_sessions f ON f.solution_id = s.id
          WHERE s.id = $1",
    )
    .bind(solution_id)
    .fetch_optional(pool)
    .await
    .map_err(|e| format!("could not read the solution's fleet session: {e}"))?
    .unwrap_or((false, false));
    if !running {
        return Ok(false);
    }
    if ready {
        return Ok(true);
    }
    Ok(fleet_addresses(pool, solution_id).await?.is_none())
}

/// Read this solution's live `enabled` overrides (ADR-068).
///
/// The rows *are* the layer: an object with no row runs on its design value, so
/// an empty list is a meaningful answer (the site is running entirely as
/// designed) rather than a missing one.
///
/// # Errors
/// The database's message. The caller propagates it, because a fleet told
/// "nothing is switched off" while a repair is in progress would send robots to
/// an object that is out of service.
async fn own_overrides(pool: &PgPool, solution_id: Uuid) -> Result<Vec<ObjectOverride>, String> {
    let rows: Vec<(String, String, bool)> = sqlx::query_as(
        "SELECT kind, object_id, enabled FROM solution_overrides
         WHERE solution_id = $1 ORDER BY kind, object_id",
    )
    .bind(solution_id)
    .fetch_all(pool)
    .await
    .map_err(|e| format!("could not read the solution's overrides: {e}"))?;

    Ok(rows
        .into_iter()
        .map(|(kind, object_id, enabled)| ObjectOverride {
            kind,
            object_id,
            enabled,
        })
        .collect())
}

/// Commission this solution's own robots as the fleet starts (ADR-039).
///
/// `Ok(None)` when no fleet is configured — the solution still starts, and the
/// log says the declarations went nowhere. `Ok(Some(0))` when the solution
/// assigns no units.
///
/// An empty roster does not refuse the start. The fleet then runs on whatever
/// its adapters report — a gap to fill, not a reason to keep a running solution
/// down.
///
/// # Errors
/// The fleet's message if it is unreachable or refuses a declaration. A start
/// that reported success while the fleet never learned its robots would be a
/// lie, so the caller propagates this.
pub async fn commission_robots(pool: &PgPool, solution_id: Uuid) -> Result<Option<usize>, String> {
    use sqlx::Connection as _;

    // A start and a boot hand-over may commission one solution at once; they
    // take turns, from reading what goes to the fleet to recording it ready.
    // The turn is held on a connection of its own, outside the pool: the
    // commissioning draws from the pool, and a turn held on a pooled
    // connection would leave it one short, or with none at all in a pool of
    // one, and a waiter would hold one more.
    let taken = |e: sqlx::Error| format!("could not take the commissioning turn: {e}");
    // Bounded like an acquire from the pool: a database that takes the
    // connection and never answers the handshake would hold the start.
    let wait = pool.options().get_acquire_timeout();
    let mut own = tokio::time::timeout(
        wait,
        sqlx::PgConnection::connect_with(&pool.connect_options()),
    )
    .await
    .map_err(|_| format!("could not take the commissioning turn: no connection within {wait:?}"))?
    .map_err(taken)?;
    let mut turn = own.begin().await.map_err(taken)?;
    crate::fleet_session::lock(&mut turn, solution_id)
        .await
        .map_err(taken)?;
    let commissioned = commission_in_turn(pool, solution_id).await;
    // Ending the transaction gives the turn back; so does closing the
    // connection, or losing it, whatever the commit did.
    let _ = turn.commit().await;
    let _ = own.close().await;
    commissioned
}

/// [`commission_robots`] with the solution's commissioning turn held.
async fn commission_in_turn(pool: &PgPool, solution_id: Uuid) -> Result<Option<usize>, String> {
    let Some(endpoint) = fleet_addresses(pool, solution_id).await? else {
        tracing::warn!(
            "the solution chose no fleet install and {FLEET_GRPC_URL} is unset — started \
             without commissioning robots"
        );
        return Ok(None);
    };

    // An empty roster still goes: the start is what gives the fleet its world,
    // job templates and live layer, and puts it in service.
    let robot_configs = own_roster(pool, solution_id).await?.unwrap_or_else(|| {
        tracing::warn!(
            solution = %solution_id,
            "solution assigns no robot instances — the fleet starts with none declared"
        );
        Vec::new()
    });
    let declared = robot_configs.len();
    // Job templates travel in the same handoff as the roster — no new direction.
    let job_templates = job_template_configs(pool, solution_id).await?;
    // The declared payloads, with their exposure limits and the facts the robots
    // drive by, travel in the same handoff too.
    let payload_catalog = crate::fleet_drive::payload_catalog(pool, solution_id).await?;
    // The live override layer travels in the same handoff (ADR-068). Bundling it
    // here is **restart recovery**: after the fleet restarts, equipment under
    // repair must still come up as under repair. Its generation is read first,
    // so the rows hold every change it counts.
    let overrides_generation = crate::override_delivery::generation(pool, solution_id)
        .await
        .map_err(|e| format!("could not read the live layer's generation: {e}"))?;
    let overrides = own_overrides(pool, solution_id).await?;
    let switched = overrides.len();
    // The world the solution was promoted with (ADR-039 Amendment 4). A draft has
    // none, and the fleet keeps the world it runs on.
    let (world_pack, world_pack_hash) = match promoted_world(pool, solution_id).await? {
        Some(hash) => {
            let pack = crate::entities::world_packs::pack_for(pool, &hash)
                .await
                .map_err(|e| e.to_string())?;
            let bytes = serde_json::to_vec(&pack)
                .map_err(|e| format!("could not encode world pack {hash}: {e}"))?;
            (bytes, hash)
        }
        None => (Vec::new(), String::new()),
    };
    // The site's policy: the fleet reads the options it acts on and refuses a
    // hand-over whose known option holds a value outside its vocabulary.
    let policy_json = own_policy(pool, solution_id).await?;

    let mut request = InitFleetRequest {
        envelope: None,
        solution_id: solution_id.to_string(),
        world_pack,
        world_pack_hash,
        policy_json,
        profile: 0,
        robot_configs,
        job_templates,
        overrides,
        overrides_generation: u64::try_from(overrides_generation).unwrap_or(0),
        payload_catalog: Some(payload_catalog),
    };
    fits_the_fleet(&request, probe_proto::fleet::MAX_MESSAGE_BYTES)?;
    // A session first (ADR-084): the start, and every sync after it, work in
    // it, and the fleet refuses whatever an earlier session still sends.
    let mut client = connect(&endpoint).await?;
    let session = open_session(&mut client, pool, solution_id).await?;
    request.envelope = Some(session_envelope(session));
    match tokio::time::timeout(COMMISSION_DEADLINE, client.init_fleet(request)).await {
        Ok(Ok(_)) => {}
        Ok(Err(e)) => {
            if is_stale(&e) {
                crate::fleet_session::end(pool, solution_id, session).await;
            }
            return Err(format!("fleet refused InitFleet: {}", e.message()));
        }
        Err(_) => {
            return Err(format!(
                "the fleet did not answer InitFleet within {COMMISSION_DEADLINE:?}"
            ));
        }
    }
    crate::fleet_session::mark_ready(pool, solution_id, session)
        .await
        .map_err(|e| format!("could not record the fleet session ready: {e}"))?;
    crate::override_delivery::record_delivered(pool, solution_id, overrides_generation).await;

    if switched > 0 {
        tracing::info!(
            solution = %solution_id,
            overrides = switched,
            "restored the live enabled layer with the fleet"
        );
    }
    Ok(Some(declared))
}

/// The hash of the world pack this solution was promoted with, if any.
async fn promoted_world(pool: &PgPool, solution_id: Uuid) -> Result<Option<String>, String> {
    sqlx::query_scalar::<_, Option<String>>("SELECT world_pack_hash FROM solutions WHERE id = $1")
        .bind(solution_id)
        .fetch_optional(pool)
        .await
        .map(Option::flatten)
        .map_err(|e| format!("could not read the solution's world pack: {e}"))
}

/// This solution's policy document as text; empty when it has none.
async fn own_policy(pool: &PgPool, solution_id: Uuid) -> Result<String, String> {
    sqlx::query_scalar::<_, Option<serde_json::Value>>(
        "SELECT policy_json FROM solutions WHERE id = $1",
    )
    .bind(solution_id)
    .fetch_optional(pool)
    .await
    .map(|policy| policy.flatten().map_or_else(String::new, |p| p.to_string()))
    .map_err(|e| format!("could not read the solution's policy: {e}"))
}

/// Refuse an `InitFleet` the fleet would refuse for its size, naming the parts
/// that grow with the site, so the operator learns what made it big instead of
/// reading a bare `RESOURCE_EXHAUSTED` (ADR-039 Amendment 4).
fn fits_the_fleet(request: &InitFleetRequest, limit: usize) -> Result<(), String> {
    use prost::Message as _;
    let total = request.encoded_len();
    if total <= limit {
        return Ok(());
    }
    let sum = |lens: &mut dyn Iterator<Item = usize>| lens.sum::<usize>();
    Err(format!(
        "InitFleet is {total} bytes, over the fleet's {limit}-byte limit: world {}, live \
         layer {}, job templates {}, roster {}, payloads {}",
        request.world_pack.len(),
        sum(&mut request.overrides.iter().map(prost::Message::encoded_len)),
        sum(&mut request
            .job_templates
            .iter()
            .map(prost::Message::encoded_len)),
        sum(&mut request
            .robot_configs
            .iter()
            .map(prost::Message::encoded_len)),
        request
            .payload_catalog
            .as_ref()
            .map_or(0, prost::Message::encoded_len),
    ))
}

/// How a software update ended, as the Solution tells the fleet that holds the
/// robot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateOutcome<'a> {
    /// The install succeeded: the fleet releases the hold.
    Installed,
    /// The install failed, for this reason: the fleet keeps the robot held and
    /// raises an alarm for a person.
    Failed(&'a str),
    /// A person cancelled the update: the fleet cancels the update order and
    /// returns the robot.
    Cancelled,
}

/// Sends a software update's outcome to every fleet at work for a solution, a
/// stopping one included: its stop waits for the holds the outcomes end.
///
/// `ticket` is the fleet's hold the outcome ends, carried in the envelope's
/// `correlation_id` so the fleet settles that hold and no other of the same robot
/// and release. See ADR-084.
///
/// Only the fleet that holds the robot has anything to settle; the others answer
/// that nothing was held. So the outcome counts as heard once one fleet takes it
/// in, or once every fleet answered at all; while a fleet that might hold the
/// robot is out of reach, it is not. A fleet that has not answered within
/// [`SYNC_DEADLINE`] counts as out of reach, so it holds up neither the other
/// fleets nor the next outcome or install.
///
/// `Ok(Some(true))` = a fleet took the outcome in; `Ok(Some(false))` = every
/// fleet answered and none held the pair; `Ok(None)` = no solution running or
/// stopping has a fleet, so nobody heard it.
///
/// # Errors
/// The fleets' messages when none took the outcome in and at least one was
/// unreachable or refused the call.
pub async fn deliver_update_outcome(
    pool: &PgPool,
    robot_id: Uuid,
    release_id: &str,
    ticket: Uuid,
    outcome: UpdateOutcome<'_>,
) -> Result<Option<bool>, String> {
    let (fleets, mut failures) = fleets_at_work(pool).await?;
    if fleets.is_empty() && failures.is_empty() {
        tracing::debug!(
            robot = %robot_id,
            ?outcome,
            "no solution at work has a fleet to reach — a software update's outcome waits for one"
        );
        return Ok(None);
    }
    // All at once: a fleet that does not answer costs one deadline, not one per
    // fleet queued behind it.
    let answers = futures_util::future::join_all(
        fleets
            .iter()
            .map(|endpoint| send_outcome(endpoint, robot_id, release_id, ticket, outcome)),
    )
    .await;
    let mut taken = false;
    for answer in answers {
        match answer {
            Ok(took) => taken |= took,
            Err(e) => failures.push(e),
        }
    }
    if !taken && !failures.is_empty() {
        return Err(failures.join("; "));
    }
    Ok(Some(taken))
}

/// One fleet's answer to a software update's outcome: whether it took it in.
/// One that has not answered within [`SYNC_DEADLINE`] is an error.
async fn send_outcome(
    endpoint: &str,
    robot_id: Uuid,
    release_id: &str,
    ticket: Uuid,
    outcome: UpdateOutcome<'_>,
) -> Result<bool, String> {
    within_deadline(async {
        let mut client = connect(endpoint).await?;
        match outcome {
            UpdateOutcome::Installed => client
                .software_update_installed(SoftwareUpdateInstalledRequest {
                    envelope: Some(ticket_envelope(ticket)),
                    robot_id: robot_id.to_string(),
                    release_id: release_id.to_owned(),
                })
                .await
                .map(|r| r.into_inner().released),
            UpdateOutcome::Failed(_) | UpdateOutcome::Cancelled => {
                let (code, reason) = match outcome {
                    UpdateOutcome::Failed(reason) => (SoftwareUpdateOutcome::Failed, reason),
                    _ => (SoftwareUpdateOutcome::Cancelled, ""),
                };
                client
                    .software_update_settled(SoftwareUpdateSettledRequest {
                        envelope: Some(ticket_envelope(ticket)),
                        robot_id: robot_id.to_string(),
                        release_id: release_id.to_owned(),
                        outcome: code.into(),
                        reason: reason.to_owned(),
                    })
                    .await
                    .map(|r| r.into_inner().settled)
            }
        }
        .map_err(|e| format!("fleet refused the software-update outcome: {}", e.message()))
    })
    .await
    .unwrap_or_else(|| {
        Err(format!(
            "fleet at {endpoint} did not answer the software-update outcome within {SYNC_DEADLINE:?}"
        ))
    })
}

/// An envelope naming `ticket`'s hold, with a fresh message id per send.
fn ticket_envelope(ticket: Uuid) -> probe_proto::common::MessageEnvelope {
    probe_proto::common::MessageEnvelope {
        correlation_id: ticket.to_string(),
        ..envelope()
    }
}

/// The robot instances solution `solution_id` assigns to itself that master data
/// still has. An assignment naming a deleted unit is left out.
///
/// # Errors
/// The database's message.
pub async fn own_robot_ids(pool: &PgPool, solution_id: Uuid) -> Result<Vec<Uuid>, String> {
    let assignments: Option<Value> =
        sqlx::query_scalar("SELECT robot_assignments FROM solutions WHERE id = $1")
            .bind(solution_id)
            .fetch_optional(pool)
            .await
            .map_err(|e| format!("could not read the solution's robot assignments: {e}"))?;
    let ids = assigned_instances(&assignments.unwrap_or(Value::Null));
    if ids.is_empty() {
        return Ok(ids);
    }
    sqlx::query_scalar("SELECT id FROM robot_instances WHERE id = ANY($1) ORDER BY id")
        .bind(&ids)
        .fetch_all(pool)
        .await
        .map_err(|e| format!("could not read robot master data: {e}"))
}

/// The controller a counters write is meant for, by its chain identity and
/// hardware value, as it announced itself when the write was first recorded.
/// Any other controller refuses the write. See ADR-091.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CountersTarget {
    pub chain_id: String,
    pub host_id: String,
}

impl CountersTarget {
    fn to_pb(&self) -> probe_proto::fleet::RobotCountersTarget {
        probe_proto::fleet::RobotCountersTarget {
            chain_id: self.chain_id.clone(),
            host_id: self.host_id.clone(),
        }
    }
}

/// A write on a robot's counters chain that people record.
#[derive(Debug, Clone, PartialEq)]
pub enum CountersWrite {
    /// The part fitted under `part` was replaced, by one of `serial` when known.
    ReplacePart {
        part: String,
        serial: Option<String>,
        target: CountersTarget,
    },
    /// The robot's values now become its factory baseline.
    Baseline { target: CountersTarget },
    /// The robot's new controller goes on from `head`, the newest row held of
    /// the chain before it. `first_hash` is that chain's first row's hash and
    /// `copy_chain_id` its identity, when known: the robot refuses a copy of
    /// its own chain's line by them. The restored row and the rows after it
    /// carry `continue_chain_id`, fresh for each restore request.
    Restore {
        head: probe_proto::fleet::RobotCountersRow,
        first_hash: Option<Vec<u8>>,
        copy_chain_id: Option<String>,
        continue_chain_id: String,
        target: CountersTarget,
    },
}

impl CountersWrite {
    /// The controller the write is meant for.
    #[must_use]
    pub fn target(&self) -> &CountersTarget {
        match self {
            Self::ReplacePart { target, .. }
            | Self::Baseline { target }
            | Self::Restore { target, .. } => target,
        }
    }
}

/// Asks the fleet at `addresses` to have `robot` carry `write` out under
/// `request_id`, the same id on every retry of it so the robot writes once.
/// The fleet relays the robot's answer. See ADR-091.
///
/// # Errors
/// The fleet is unreachable, does not answer within [`SYNC_DEADLINE`], or
/// refuses the call (`UNIMPLEMENTED` from a fleet older than it). A robot that
/// cannot carry it out is an answer, not an error: see its outcome.
pub async fn robot_counters_write(
    addresses: &str,
    robot: Uuid,
    request_id: Uuid,
    write: &CountersWrite,
) -> Result<probe_proto::fleet::RobotCountersWriteResponse, String> {
    let call = async {
        let mut client = connect(addresses).await?;
        let answer = match write {
            CountersWrite::ReplacePart {
                part,
                serial,
                target,
            } => {
                client
                    .replace_robot_part(probe_proto::fleet::ReplaceRobotPartRequest {
                        envelope: Some(envelope()),
                        robot_id: robot.to_string(),
                        request_id: request_id.to_string(),
                        part: part.clone(),
                        serial: serial.clone(),
                        target: Some(target.to_pb()),
                    })
                    .await
            }
            CountersWrite::Baseline { target } => {
                client
                    .set_robot_baseline(probe_proto::fleet::SetRobotBaselineRequest {
                        envelope: Some(envelope()),
                        robot_id: robot.to_string(),
                        request_id: request_id.to_string(),
                        target: Some(target.to_pb()),
                    })
                    .await
            }
            CountersWrite::Restore {
                head,
                first_hash,
                copy_chain_id,
                continue_chain_id,
                target,
            } => {
                client
                    .restore_robot_counters(probe_proto::fleet::RestoreRobotCountersRequest {
                        envelope: Some(envelope()),
                        robot_id: robot.to_string(),
                        request_id: request_id.to_string(),
                        head: Some(head.clone()),
                        first_hash: first_hash.clone(),
                        continue_chain_id: continue_chain_id.clone(),
                        target: Some(target.to_pb()),
                        copy_chain_id: copy_chain_id.clone().unwrap_or_default(),
                    })
                    .await
            }
        };
        answer.map(tonic::Response::into_inner).map_err(|status| {
            format!(
                "fleet at {addresses} did not relay the counters write: {:?} {}",
                status.code(),
                status.message()
            )
        })
    };
    within_deadline(call)
        .await
        .unwrap_or_else(|| Err(format!("fleet at {addresses} did not answer in time")))
}

/// Asks the fleet at `addresses` for `robot`'s counters chain rows after
/// `after_seq`, as many as the robot gives in one reply. The fleet asks the
/// robot and relays its answer. See ADR-091.
///
/// # Errors
/// The fleet is unreachable, does not answer within [`SYNC_DEADLINE`], or
/// refuses the call (`UNIMPLEMENTED` from a fleet older than it). A robot that
/// cannot be asked is an answer, not an error: see its outcome.
pub async fn robot_counters_after(
    addresses: &str,
    robot: Uuid,
    after_seq: u64,
) -> Result<probe_proto::fleet::RobotCountersAfterResponse, String> {
    let request = probe_proto::fleet::RobotCountersAfterRequest {
        envelope: Some(envelope()),
        robot_id: robot.to_string(),
        after_seq,
        limit: 0,
    };
    let call = async {
        let mut client = connect(addresses).await?;
        client
            .robot_counters_after(request)
            .await
            .map(tonic::Response::into_inner)
            .map_err(|status| {
                format!(
                    "fleet at {addresses} did not ask the robot for its counters: {:?} {}",
                    status.code(),
                    status.message()
                )
            })
    };
    within_deadline(call)
        .await
        .unwrap_or_else(|| Err(format!("fleet at {addresses} did not answer in time")))
}

/// The fleet at `addresses`' rows of the counters of `robots` not yet taken,
/// and the controller each is connected with now. `taken` names the rows kept
/// from an earlier answer, which the fleet lets go. A `more` answer is asked
/// again naming the rows kept from it. See ADR-091.
///
/// # Errors
/// The fleet is unreachable, does not answer within [`SYNC_DEADLINE`], or
/// refuses the call: `UNIMPLEMENTED` from a fleet older than the call, and
/// `UNAVAILABLE` from one that has no ledger yet.
pub async fn list_robot_counters(
    addresses: &str,
    robots: &[Uuid],
    taken: &[probe_proto::fleet::RobotCountersTaken],
) -> Result<probe_proto::fleet::ListRobotCountersResponse, String> {
    let request = probe_proto::fleet::ListRobotCountersRequest {
        envelope: Some(envelope()),
        robot_ids: robots.iter().map(Uuid::to_string).collect(),
        taken: taken.to_vec(),
    };
    let call = async {
        let mut client = connect(addresses).await?;
        client
            .list_robot_counters(request)
            .await
            .map(tonic::Response::into_inner)
            .map_err(|status| {
                format!(
                    "fleet at {addresses} did not list robot counters: {:?} {}",
                    status.code(),
                    status.message()
                )
            })
    };
    within_deadline(call)
        .await
        .unwrap_or_else(|| Err(format!("fleet at {addresses} did not answer in time")))
}

/// Asks the fleet at `addresses` for the lines about payload instances it holds,
/// telling it which it may let go: `taken`, the ids of the lines kept from an
/// earlier answer. One answer may carry a part of them (`more`). See ADR-115.
///
/// # Errors
/// As [`list_robot_counters`].
pub async fn list_payload_moves(
    addresses: &str,
    taken: &[String],
) -> Result<probe_proto::fleet::ListPayloadMovesResponse, String> {
    let request = probe_proto::fleet::ListPayloadMovesRequest {
        envelope: Some(envelope()),
        taken: taken.to_vec(),
    };
    let call = async {
        let mut client = connect(addresses).await?;
        client
            .list_payload_moves(request)
            .await
            .map(tonic::Response::into_inner)
            .map_err(|status| {
                format!(
                    "fleet at {addresses} did not list payload moves: {:?} {}",
                    status.code(),
                    status.message()
                )
            })
    };
    within_deadline(call)
        .await
        .unwrap_or_else(|| Err(format!("fleet at {addresses} did not answer in time")))
}

/// The distinct fleets of the solutions running or stopping, and why any other
/// of those solutions' fleets has no address to reach it at.
async fn fleets_at_work(pool: &PgPool) -> Result<(Vec<String>, Vec<String>), String> {
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM solutions WHERE state LIKE 'Running%' OR state = 'Stopping'",
    )
    .fetch_all(pool)
    .await
    .map_err(|e| format!("could not list the solutions at work: {e}"))?;
    let (mut fleets, mut unreachable) = (Vec::new(), Vec::new());
    for id in ids {
        match fleet_addresses(pool, id).await {
            Ok(Some(addresses)) if !fleets.contains(&addresses) => fleets.push(addresses),
            Ok(_) => {}
            Err(e) => unreachable.push(e),
        }
    }
    Ok((fleets, unreachable))
}

/// The job templates the fleet expands a `JobTemplate` order into, delivered
/// with the roster at `InitFleet`: the ones this solution runs (a draft's
/// declared heads, a live solution's pinned versions —
/// `job_templates::runtime_templates`).
///
/// `mission_skeleton` steps map to order steps: a `Primitive` by its VDA5050
/// action (the same words `ordersim_client` reads), a `PackRef` to a
/// work-instruction step. Each step's `target` — a node id, a port or a
/// `{placeholder}` the order fills — rides through trimmed; the Fleet
/// substitutes the order's bindings.
///
/// ⚠ A row saved before the `job_templates` entity checked actions and targets
/// can still hold a step the fleet cannot run; the promotion gate counts such a
/// template, and the fleet does not install it.
///
/// A template whose payload type is gone is left out, and the fleet refuses its orders:
/// handed over without the type, they would go to robots nobody judged for it.
async fn job_template_configs(
    pool: &PgPool,
    solution_id: Uuid,
) -> Result<Vec<JobTemplateConfig>, String> {
    let (lifecycle, declared, pins): (String, Value, Value) = sqlx::query_as(
        "SELECT lifecycle, job_template_ids, job_template_pins FROM solutions WHERE id = $1",
    )
    .bind(solution_id)
    .fetch_one(pool)
    .await
    .map_err(|e| format!("could not read the solution's job templates: {e}"))?;
    let rows =
        crate::entities::job_templates::runtime_templates(pool, &lifecycle, &declared, &pins)
            .await
            .map_err(|e| format!("could not read job templates: {e}"))?;
    Ok(rows
        .into_iter()
        .filter(|template| {
            let gone = template.payload_id.is_some() && template.payload_name.is_none();
            if gone {
                tracing::warn!(
                    template_id = %template.id,
                    "job template names a payload type that is gone; not handed to the fleet"
                );
            }
            !gone
        })
        .map(|template| JobTemplateConfig {
            template_id: template.id.to_string(),
            steps: skeleton_steps(&template.mission_skeleton),
            payload_type: template.payload_name.unwrap_or_default(),
        })
        .collect())
}

/// Map one `mission_skeleton` JSONB array to order steps. A step whose `kind`
/// we cannot read is skipped, not delivered as a silent `Move`; a `Primitive`
/// whose action the fleet does not run goes as an unspecified step, which the
/// fleet refuses the template over rather than drive somewhere. Action and
/// target are trimmed, the way the save compared them.
pub(crate) fn skeleton_steps(skeleton: &Value) -> Vec<OrderStep> {
    let Some(steps) = skeleton.as_array() else {
        return Vec::new();
    };
    steps
        .iter()
        .filter_map(|step| {
            let obj = step.as_object()?;
            let kind = match obj.get("kind").and_then(Value::as_str)? {
                // A pack reference is executed as a work instruction at its target.
                "PackRef" => StepKind::StepWorkInstruction,
                "Primitive" => match obj.get("action").and_then(Value::as_str).map(str::trim) {
                    Some("pick") => StepKind::StepPick,
                    Some("drop") => StepKind::StepDrop,
                    Some("work_instruction") => StepKind::StepWorkInstruction,
                    Some("move" | "navigate") => StepKind::StepMove,
                    _ => StepKind::Unspecified,
                },
                _ => return None,
            };
            let target = obj
                .get("target")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_owned();
            Some(OrderStep {
                kind: kind as i32,
                target,
            })
        })
        .collect()
}

/// What one `SyncFleet` did, for the operator who asked for it.
#[derive(Debug, Clone, Copy)]
pub struct SyncOutcome {
    /// `false` = the fleet already had this exact roster.
    pub applied: bool,
    pub added: u32,
    pub updated: u32,
    pub removed: u32,
    /// Work still running under the roster this one replaced.
    pub deferred: u32,
}

/// Push this solution's current roster to its running fleet (ADR-039).
///
/// Whole snapshot, every time: a delta that goes missing is wrong forever and
/// nobody finds out. The hash is what keeps that affordable — an unchanged
/// roster costs one round trip and no work.
///
/// A solution assigning no units still syncs, with an empty roster. Saying
/// nothing would leave withdrawn declarations alive in the fleet.
///
/// `Ok(None)` when no fleet is configured, or the solution's start has not
/// finished (the start carries the roster).
///
/// # Errors
/// The fleet's message if it is unreachable or refuses the roster.
pub async fn sync_robots(pool: &PgPool, solution_id: Uuid) -> Result<Option<SyncOutcome>, String> {
    let SyncTarget::Ready { endpoint, session } = sync_target(pool, solution_id).await? else {
        return Ok(None);
    };

    let order = next_sync_order(pool).await?;
    let robots = own_roster(pool, solution_id).await?.unwrap_or_default();
    let snapshot_hash = roster_hash(&robots);

    sync_call(
        pool,
        &endpoint,
        solution_id,
        session,
        (snapshot_hash, order),
        Snapshot::Robots(RobotRoster { robots }),
    )
    .await
    .map(Some)
    .map_err(|(_, e)| e)
}

/// Push this solution's live `enabled` layer to its running fleet (ADR-068).
///
/// Whole snapshot, the same discipline the roster follows: the list that arrives
/// *is* the state, because merging would make "this override was removed"
/// unsayable, and removing one is exactly how an object returns to its design
/// value.
///
/// No content hash. The set is small enough that the fleet comparing it is the
/// cheap check, and it answers `applied = false` when nothing moved.
///
/// Every send records its result in
/// [`override_delivery`](crate::override_delivery): an answer marks the
/// generation it carried as delivered, a failure says why, and the worker
/// re-sends while the fleet is behind.
///
/// Only a running solution whose start has finished is sent to: before that,
/// the start carries the layer. A send the fleet refuses as stale ends the
/// session and is recorded as refused, never as delivered.
///
/// `Ok(None)` when no fleet is configured or the start has not finished.
///
/// # Errors
/// The database's message, or the fleet's if it is unreachable or refuses the
/// snapshot.
pub async fn sync_overrides(
    pool: &PgPool,
    solution_id: Uuid,
) -> Result<Option<SyncOutcome>, String> {
    use crate::override_delivery::{self as delivery, Failure};

    // The generation before the rows: the rows then hold every change up to it.
    let generation = delivery::generation(pool, solution_id)
        .await
        .map_err(|e| format!("could not read the live layer's generation: {e}"))?;
    let (endpoint, session) = match sync_target(pool, solution_id).await? {
        SyncTarget::NoFleet => {
            delivery::record_failure(pool, solution_id, Failure::NoFleet).await;
            return Ok(None);
        }
        SyncTarget::NotReady => return Ok(None),
        SyncTarget::Ready { endpoint, session } => (endpoint, session),
    };
    let overrides = own_overrides(pool, solution_id).await?;
    match sync_call(
        pool,
        &endpoint,
        solution_id,
        session,
        (String::new(), 0),
        Snapshot::Overrides(OverrideSet {
            overrides,
            generation: u64::try_from(generation).unwrap_or(0),
        }),
    )
    .await
    {
        Ok(outcome) => {
            delivery::record_delivered(pool, solution_id, generation).await;
            Ok(Some(outcome))
        }
        Err((failure, e)) => {
            delivery::record_failure(pool, solution_id, failure).await;
            Err(e)
        }
    }
}

/// Master data a running fleet holds besides its roster (ADR-039 scopes).
#[derive(Debug, Clone, Copy)]
pub enum Scope {
    /// `solutions.robot_assignments` and the robots they name.
    Robots,
    /// The job templates the solution runs: a draft's declared heads, a live
    /// solution's pinned versions.
    JobTemplates,
    /// The payload catalog: the solution's declared types with their exposure
    /// limits and the facts the robots drive by, their tags written out.
    Payloads,
}

/// The next `SyncFleetRequest.snapshot_order`. Taken **before** the rows a send
/// reads: every save syncs after it commits, so the send that carries a change
/// holds a larger order than any send read before it.
///
/// # Errors
/// The database's.
async fn next_sync_order(pool: &PgPool) -> Result<u64, String> {
    let order: i64 = sqlx::query_scalar("SELECT nextval('fleet_sync_order')")
        .fetch_one(pool)
        .await
        .map_err(|e| format!("fleet sync order: {e}"))?;
    positive_order(order)
}

/// `order` as a snapshot order: the fleet refuses 0, and a sequence never goes
/// below 1.
fn positive_order(order: i64) -> Result<u64, String> {
    u64::try_from(order)
        .ok()
        .filter(|order| *order > 0)
        .ok_or_else(|| format!("fleet sync order {order} is not positive"))
}

/// Push one scope of this solution's master data to its running fleet.
///
/// Job templates (the solution's own) and payloads are sent whole like the live
/// layer: the fleet compares and answers `applied = false` when nothing moved —
/// a live solution's pinned templates never move on a save. An order it already
/// admitted keeps what it was admitted with.
///
/// `Ok(None)` when no fleet is configured, or the solution's start has not
/// finished (the start carries the set).
///
/// # Errors
/// The database's message, or the fleet's if it is unreachable or refuses the set.
pub async fn sync_scope(
    pool: &PgPool,
    solution_id: Uuid,
    scope: Scope,
) -> Result<Option<SyncOutcome>, String> {
    // Each order is taken before the rows its snapshot reads.
    let (order, snapshot) = match scope {
        Scope::Robots => return sync_robots(pool, solution_id).await,
        Scope::JobTemplates => (
            next_sync_order(pool).await?,
            Snapshot::JobTemplates(JobTemplateSet {
                templates: job_template_configs(pool, solution_id).await?,
            }),
        ),
        Scope::Payloads => (
            next_sync_order(pool).await?,
            Snapshot::PayloadCatalog(crate::fleet_drive::payload_catalog(pool, solution_id).await?),
        ),
    };
    let SyncTarget::Ready { endpoint, session } = sync_target(pool, solution_id).await? else {
        return Ok(None);
    };
    let sent = sync_call(
        pool,
        &endpoint,
        solution_id,
        session,
        (String::new(), order),
        snapshot,
    )
    .await
    .map_err(|(_, e)| e)?;
    Ok(Some(sent))
}

/// One `SyncFleet` call in `session`, that also says whether the fleet was out
/// of reach or refused. An empty `snapshot_hash` leaves the comparing to the
/// fleet.
///
/// A call the transport gave up on (`Unavailable`, `DeadlineExceeded`) never
/// reached the fleet's judgement, so it counts as unreachable; so does one that
/// took longer than [`SYNC_DEADLINE`].
async fn sync_call(
    pool: &PgPool,
    endpoint: &str,
    solution_id: Uuid,
    session: Uuid,
    (snapshot_hash, snapshot_order): (String, u64),
    snapshot: Snapshot,
) -> Result<SyncOutcome, (crate::override_delivery::Failure, String)> {
    use crate::override_delivery::Failure;

    within_deadline(sync_call_unbounded(
        pool,
        endpoint,
        solution_id,
        session,
        (snapshot_hash, snapshot_order),
        snapshot,
    ))
    .await
    .unwrap_or_else(|| {
        Err((
            Failure::Unreachable,
            format!("fleet did not answer SyncFleet within {SYNC_DEADLINE:?}"),
        ))
    })
}

/// How long one call to a fleet may take, connecting included: a `SyncFleet`,
/// or a software update's outcome to one fleet.
pub const SYNC_DEADLINE: std::time::Duration = std::time::Duration::from_secs(10);

/// `call`, one call to a fleet with its connecting, or `None` once it has taken
/// longer than [`SYNC_DEADLINE`].
///
/// The channel bounds only the connecting. A fleet that takes the call but never
/// answers would otherwise hold the caller, and whatever worker round it is part
/// of, for good.
async fn within_deadline<T>(call: impl std::future::Future<Output = T>) -> Option<T> {
    tokio::time::timeout(SYNC_DEADLINE, call).await.ok()
}

/// One `SyncFleet` call in `session`, unbounded. A refusal as stale ends the
/// session: the next start or hand-over opens another.
async fn sync_call_unbounded(
    pool: &PgPool,
    endpoint: &str,
    solution_id: Uuid,
    session: Uuid,
    (snapshot_hash, snapshot_order): (String, u64),
    snapshot: Snapshot,
) -> Result<SyncOutcome, (crate::override_delivery::Failure, String)> {
    use crate::override_delivery::Failure;

    let mut client = connect(endpoint)
        .await
        .map_err(|e| (Failure::Unreachable, e))?;
    let response = match client
        .sync_fleet(SyncFleetRequest {
            envelope: Some(session_envelope(session)),
            fleet_id: solution_id.to_string(),
            snapshot_hash,
            apply_mode: ApplyMode::ApplyDrain as i32,
            snapshot: Some(snapshot),
            snapshot_order,
        })
        .await
    {
        Ok(response) => response.into_inner(),
        Err(e) => {
            if is_stale(&e) {
                crate::fleet_session::end(pool, solution_id, session).await;
            }
            let failure = match e.code() {
                tonic::Code::Unavailable | tonic::Code::DeadlineExceeded => Failure::Unreachable,
                _ => Failure::Refused,
            };
            return Err((failure, format!("fleet refused SyncFleet: {}", e.message())));
        }
    };

    Ok(SyncOutcome {
        applied: response.applied,
        added: response.added,
        updated: response.updated,
        removed: response.removed,
        deferred: response.deferred,
    })
}

/// Tell the running fleet the live layer changed, after an override was written
/// or cleared (ADR-068).
///
/// **Best-effort by design, and logged loudly when it fails.** The write already
/// committed and the row is the record; a 500 on a saved change would be a lie.
/// A failure here means robots still use an object the console shows as off,
/// so it is a warning with the reason in it, the console marks the layer as not
/// yet with the fleet, and the delivery worker sends it again until the fleet
/// answers.
pub async fn notify_overrides_changed(pool: &PgPool, solution_id: Uuid) {
    match sync_overrides(pool, solution_id).await {
        Ok(Some(outcome)) if outcome.applied => tracing::info!(
            solution = %solution_id,
            added = outcome.added,
            updated = outcome.updated,
            removed = outcome.removed,
            "the fleet applied the live enabled layer"
        ),
        Ok(_) => {}
        Err(e) => tracing::warn!(
            solution = %solution_id,
            error = %e,
            "the override is saved but the fleet was not told — \
             it is still routing on the previous layer"
        ),
    }
}

/// Fleets one master-data save re-syncs at once. Building a snapshot holds a
/// pool connection only for its reads, never across the call to the fleet.
pub const RESYNC_AT_ONCE: usize = 8;

/// Re-sync every running solution after a master-data write (ADR-039: master
/// data reconciles at save time, because swapping a broken robot or editing a
/// job template is not something the field stops a line for).
///
/// Deliberately coarse: it does not work out which solutions a given row
/// touched, because the hash no-op makes an unnecessary sync nearly free, and
/// getting the impact analysis subtly wrong would strand exactly the row it
/// missed.
///
/// Failures are logged, never propagated — the write already committed, and a
/// 500 on a successful save would be a lie. Recovery is the explicit
/// `POST /solutions/{id}/sync-fleet`, which re-sends without stopping the
/// solution.
///
/// The fleets are sent to together, up to [`RESYNC_AT_ONCE`]: the save answers
/// after the slowest fleet, not after the sum of them, so one fleet that is gone
/// or slow does not hold the others. Each running solution has a fleet of its own
/// (ADR-082), so no two of these sends go to the same place.
pub async fn resync_running_solutions(pool: &PgPool, scope: Scope) {
    let ids: Vec<Uuid> = match sqlx::query_scalar(
        "SELECT id FROM solutions WHERE state LIKE 'Running%' ORDER BY updated_at",
    )
    .fetch_all(pool)
    .await
    {
        Ok(ids) => ids,
        Err(e) => {
            tracing::warn!(error = %e, "could not list running solutions to re-sync");
            return;
        }
    };

    let mut sends = futures_util::stream::iter(ids)
        .map(|id| async move { (id, sync_scope(pool, id, scope).await) })
        .buffer_unordered(RESYNC_AT_ONCE);
    while let Some((id, sent)) = sends.next().await {
        match sent {
            Ok(Some(outcome)) if outcome.applied => tracing::info!(
                solution = %id,
                ?scope,
                added = outcome.added,
                updated = outcome.updated,
                removed = outcome.removed,
                "re-synced the fleet"
            ),
            Ok(_) => {}
            Err(e) => tracing::warn!(
                solution = %id,
                ?scope,
                error = %e,
                "the fleet is now behind master data — retry with POST /solutions/{{id}}/sync-fleet"
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sync_order_is_positive() {
        assert_eq!(positive_order(1), Ok(1));
        assert!(positive_order(0).is_err());
        assert!(positive_order(-3).is_err());
    }

    #[test]
    fn a_console_url_is_the_installs_own_else_its_host_at_the_console_port() {
        assert_eq!(
            console_url(Some("10.0.0.5"), None, false).as_deref(),
            Some("ws://10.0.0.5:8081/ws")
        );
        assert_eq!(
            console_url(Some("10.0.0.5"), None, true).as_deref(),
            Some("wss://10.0.0.5:8081/ws")
        );
        assert_eq!(
            console_url(Some("fe80::1"), None, false).as_deref(),
            Some("ws://[fe80::1]:8081/ws")
        );
        assert_eq!(
            console_url(Some("10.0.0.5"), Some(" wss://floor1.local/ws "), false).as_deref(),
            Some("wss://floor1.local/ws"),
            "the install's own address wins"
        );
        assert_eq!(console_url(None, None, false), None);
    }

    fn init(world: usize, robots: usize) -> InitFleetRequest {
        InitFleetRequest {
            envelope: None,
            solution_id: "sol".to_owned(),
            world_pack: vec![b'x'; world],
            world_pack_hash: "h".to_owned(),
            policy_json: String::new(),
            profile: 0,
            robot_configs: (0..robots)
                .map(|i| RobotConfig {
                    robot_id: format!("R-{i}"),
                    ..Default::default()
                })
                .collect(),
            job_templates: Vec::new(),
            overrides: Vec::new(),
            overrides_generation: 0,
            payload_catalog: None,
        }
    }

    /// Over the limit is refused here, naming what made it big, rather than
    /// surfacing as the fleet's bare `RESOURCE_EXHAUSTED`.
    #[test]
    fn an_init_fleet_over_the_limit_names_its_parts() {
        assert!(fits_the_fleet(&init(900, 3), 1_000).is_ok());
        let err = fits_the_fleet(&init(1_200, 3), 1_000).expect_err("over");
        assert!(err.contains("over the fleet's 1000-byte limit"), "{err}");
        assert!(err.contains("world 1200"), "{err}");
        assert!(err.contains("roster"), "{err}");
    }

    fn row(model: Value, over: Option<Value>) -> RobotRow {
        RobotRow {
            id: Uuid::new_v4(),
            model_id: Uuid::new_v4(),
            serial_number: "SIM-01".into(),
            manufacturer: None,
            model_capabilities: model,
            capabilities_override: over,
            model_params: serde_json::json!({}),
            capability_params_override: None,
            width_mm: None,
            depth_mm: None,
            path_deviation_mm: None,
            heading_deviation_deg: None,
            field_side_margin_mm: 300,
            field_front_margin_mm: None,
        }
    }

    /// The unit's parameters replace its model's, and what the fleet would refuse
    /// a whole roster for is left out: a parameter of a capability the unit does
    /// not declare, and one saved in a shape the contract does not read.
    #[test]
    fn only_readable_parameters_of_declared_capabilities_go_to_the_fleet() {
        let mut r = row(serde_json::json!(["manipulation", "docking"]), None);
        r.model_params = serde_json::json!({
            "manipulation": {"max_reach_mm": 900},
            "docking": 3,
            "navigation": {"max_slope_pct": 5},
        });
        let sent = r.declared_params();
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert_eq!(sent["manipulation"], r#"{"max_reach_mm":900}"#);

        r.capability_params_override = Some(serde_json::json!({}));
        assert!(r.declared_params().is_empty());
    }

    #[test]
    fn the_instance_override_replaces_the_model_list() {
        let r = row(
            serde_json::json!(["navigation", "load_handling"]),
            Some(serde_json::json!(["navigation"])),
        );
        assert_eq!(r.declared_capabilities(), ["navigation"]);
    }

    #[test]
    fn without_an_override_the_model_list_is_used() {
        let r = row(serde_json::json!(["navigation", "docking"]), None);
        assert_eq!(r.declared_capabilities(), ["navigation", "docking"]);
    }

    /// Structured entries predate the catalogue and are not capability ids.
    #[test]
    fn non_string_entries_are_skipped() {
        let r = row(serde_json::json!(["navigation", {"id": "legacy"}]), None);
        assert_eq!(r.declared_capabilities(), ["navigation"]);
    }

    const SIM_01: &str = "0b6c1a52-0000-4000-8000-000000000001";
    const SIM_02: &str = "0b6c1a52-0000-4000-8000-000000000002";
    const TUG_9: &str = "0b6c1a52-0000-4000-8000-000000000009";

    fn ids(values: &[&str]) -> Vec<Uuid> {
        values.iter().map(|v| Uuid::parse_str(v).unwrap()).collect()
    }

    /// A solution names its units, and those are the ones declared — the rest
    /// of the site is somebody else's.
    #[test]
    fn only_the_named_instances_are_assigned() {
        let a = serde_json::json!([
            { "model_id": "m-1", "instances": [SIM_01, SIM_02] },
            { "model_id": "m-2", "instances": [TUG_9] },
        ]);
        assert_eq!(assigned_instances(&a), ids(&[SIM_01, SIM_02, TUG_9]));
    }

    /// The retired count form names no unit, so it contributes nothing.
    #[test]
    fn a_count_row_names_no_unit() {
        let a = serde_json::json!([{ "model_id": "m-1", "count": 3 }]);
        assert!(assigned_instances(&a).is_empty());
    }

    /// A serial where an id belongs is not guessed at: stored references are ids,
    /// so a serial here names nobody. See ADR-073.
    #[test]
    fn a_serial_is_not_an_instance_id() {
        let a = serde_json::json!([{ "model_id": "m-1", "instances": ["SIM-01", SIM_02] }]);
        assert_eq!(assigned_instances(&a), ids(&[SIM_02]));
    }

    /// A `mission_skeleton` maps to order steps: a `Primitive` by its VDA5050
    /// action, a `PackRef` to a work instruction, each at its target. The
    /// `{placeholder}` targets ride through — the Fleet fills them.
    #[test]
    fn a_skeleton_maps_to_order_steps() {
        let skeleton = serde_json::json!([
            { "kind": "Primitive", "action": "move", "target": "{station}" },
            { "kind": "Primitive", "action": "pick", "target": "{station}" },
            { "kind": "PackRef", "pack_id": "8d6f…", "target": "N-DOCK" },
        ]);
        let steps = skeleton_steps(&skeleton);
        assert_eq!(steps.len(), 3);
        assert_eq!(steps[0].kind, StepKind::StepMove as i32);
        assert_eq!(steps[0].target, "{station}");
        assert_eq!(steps[1].kind, StepKind::StepPick as i32);
        assert_eq!(steps[2].kind, StepKind::StepWorkInstruction as i32);
        assert_eq!(steps[2].target, "N-DOCK");
    }

    /// A step whose kind we cannot read is skipped, never delivered as a silent
    /// `Move` that would drive a robot somewhere the template never named.
    #[test]
    fn an_unreadable_skeleton_step_is_skipped() {
        let skeleton = serde_json::json!([
            { "kind": "Primitive", "action": "move", "target": "A" },
            { "kind": "Mystery" },
            "not even an object",
        ]);
        let steps = skeleton_steps(&skeleton);
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].target, "A");
    }

    /// An action the fleet does not run is not turned into a drive: it goes as
    /// an unspecified step, which the fleet refuses the template over.
    #[test]
    fn an_unknown_action_is_not_sent_as_a_move() {
        let skeleton = serde_json::json!([
            { "kind": "Primitive", "action": "navigate", "target": "A" },
            { "kind": "Primitive", "action": "place", "target": "B" },
        ]);
        let steps = skeleton_steps(&skeleton);
        assert_eq!(steps[0].kind, StepKind::StepMove as i32);
        assert_eq!(steps[1].kind, StepKind::Unspecified as i32);
    }

    /// The same unit assigned twice is one declaration, not two.
    #[test]
    fn a_unit_named_twice_is_listed_once() {
        let a = serde_json::json!([
            { "model_id": "m-1", "instances": [SIM_01] },
            { "model_id": "m-2", "instances": [SIM_01] },
        ]);
        assert_eq!(assigned_instances(&a), ids(&[SIM_01]));
    }

    /// Assignments have been `[]` in the field. That is "this solution owns
    /// nothing yet", which must not quietly become "so send the whole site".
    #[test]
    fn an_empty_or_malformed_assignment_names_nothing() {
        assert!(assigned_instances(&serde_json::json!([])).is_empty());
        assert!(assigned_instances(&serde_json::Value::Null).is_empty());
        assert!(assigned_instances(&serde_json::json!([{ "model_id": "m-1" }])).is_empty());
    }

    fn config(serial: &str, caps: &[&str]) -> RobotConfig {
        RobotConfig {
            robot_id: String::new(),
            serial_number: serial.to_owned(),
            manufacturer: String::new(),
            capabilities: caps.iter().map(|c| (*c).to_owned()).collect(),
            capability_params: std::collections::HashMap::new(),
            width_mm: 0,
            depth_mm: 0,
            path_deviation_mm: 0,
            heading_deviation_deg: 0,
            ..RobotConfig::default()
        }
    }

    /// Row order comes from a query and capability order from a JSON column;
    /// neither is a declaration. If either moved the hash, the no-op would
    /// never fire and every save would re-apply the same roster.
    #[test]
    fn the_hash_ignores_the_order_of_robots_and_of_capabilities() {
        let a = [
            config("SIM-01", &["navigation", "load_handling"]),
            config("SIM-02", &["navigation"]),
        ];
        let b = [
            config("SIM-02", &["navigation"]),
            config("SIM-01", &["load_handling", "navigation"]),
        ];
        assert_eq!(roster_hash(&a), roster_hash(&b));
    }

    /// The fleet keeps what a robot declares under its id, so another unit of
    /// the same name is another roster.
    #[test]
    fn changing_the_robot_id_changes_the_hash() {
        let mut before = config("SIM-01", &["navigation"]);
        before.robot_id = "00000000-0000-0000-0000-000000000001".to_owned();
        let mut swapped = before.clone();
        swapped.robot_id = "00000000-0000-0000-0000-000000000002".to_owned();
        assert_ne!(
            roster_hash(std::slice::from_ref(&before)),
            roster_hash(&[swapped])
        );
    }

    #[test]
    fn changing_one_capability_changes_the_hash() {
        let before = [config("SIM-01", &["navigation", "load_handling"])];
        let after = [config("SIM-01", &["navigation"])];
        assert_ne!(roster_hash(&before), roster_hash(&after));
    }

    /// Resizing a model reaches the fleet: its off-graph tolerance follows it.
    #[test]
    fn changing_the_footprint_changes_the_hash() {
        let before = [config("SIM-01", &["navigation"])];
        let mut resized = config("SIM-01", &["navigation"]);
        resized.width_mm = 600;
        resized.depth_mm = 900;
        assert_ne!(roster_hash(&before), roster_hash(&[resized]));
    }

    /// A model's deviation limits reach running robots through the roster, so
    /// changing either one must change the hash, or the fleet keeps the old.
    #[test]
    fn changing_a_deviation_limit_changes_the_hash() {
        let mut before = config("SIM-01", &["navigation"]);
        before.path_deviation_mm = 500;
        before.heading_deviation_deg = 45;
        let mut farther = before.clone();
        farther.path_deviation_mm = 600;
        let mut wider = before.clone();
        wider.heading_deviation_deg = 50;
        let hash = roster_hash(std::slice::from_ref(&before));
        assert_ne!(hash, roster_hash(&[farther]));
        assert_ne!(hash, roster_hash(&[wider]));
    }

    /// Where a robot may wait follows its model, so moving a unit to another
    /// model must reach the fleet.
    #[test]
    fn changing_the_model_changes_the_hash() {
        let mut before = config("SIM-01", &["navigation"]);
        before.model_id = "00000000-0000-0000-0000-000000000001".to_owned();
        let mut swapped = before.clone();
        swapped.model_id = "00000000-0000-0000-0000-000000000002".to_owned();
        assert_ne!(
            roster_hash(std::slice::from_ref(&before)),
            roster_hash(&[swapped])
        );
    }

    /// A robot whose model sets nothing hashes as it did before a model could set
    /// anything, so an upgrade alone sends no fleet its roster again; what a model sets
    /// is a new roster, and so is taking it back.
    #[test]
    fn what_a_model_sets_changes_the_hash_and_setting_nothing_does_not() {
        let mut bare = config("SIM-01", &["navigation"]);
        bare.path_deviation_mm = 500;
        bare.heading_deviation_deg = 45;
        assert_eq!(
            roster_hash(std::slice::from_ref(&bare)),
            "d71b467a31be8be4a7177cfde6e39c19a72a147da2cc9af97f36814c56cfd4dc"
        );
        let with = |json| {
            let settings = serde_json::from_value(json).unwrap();
            roster_hash(&[RobotConfig {
                settings: crate::fleet_robot_settings::to_pb(&settings),
                ..bare.clone()
            }])
        };
        let longer = with(serde_json::json!({ "start_warning": { "warning_ms": 3_000 } }));
        let shorter = with(serde_json::json!({ "start_warning": { "warning_ms": 2_000 } }));
        let none = with(serde_json::json!({}));
        assert_ne!(longer, none);
        assert_ne!(longer, shorter);
        assert_eq!(none, roster_hash(&[bare]));
    }

    /// Withdrawing the last robot must not hash like "nothing changed" — an
    /// empty roster is a statement, and it is the one that recalls (ADR-039).
    #[test]
    fn an_empty_roster_hashes_unlike_a_populated_one() {
        assert_ne!(roster_hash(&[]), roster_hash(&[config("SIM-01", &[])]));
    }

    /// A parameter changed or taken away is a new roster, or the fleet would keep
    /// the old one; the order the parameters are listed in is not.
    #[test]
    fn a_changed_capability_parameter_changes_the_hash() {
        let with = |params: &[(&str, &str)]| {
            let mut c = config("SIM-01", &["docking", "manipulation"]);
            c.capability_params = params
                .iter()
                .map(|(id, param)| ((*id).to_owned(), (*param).to_owned()))
                .collect();
            roster_hash(&[c])
        };
        let reach = ("manipulation", r#"{"max_reach_mm":900}"#);
        let dock = ("docking", "{}");
        assert_ne!(
            with(&[reach]),
            with(&[("manipulation", r#"{"max_reach_mm":700}"#)])
        );
        assert_ne!(with(&[reach]), with(&[]));
        assert_eq!(with(&[reach, dock]), with(&[dock, reach]));
    }

    /// Capability ids are separated, so `["ab","c"]` and `["a","bc"]` cannot
    /// collide into the same digest.
    #[test]
    fn capability_ids_do_not_run_together() {
        let a = [config("SIM-01", &["ab", "c"])];
        let b = [config("SIM-01", &["a", "bc"])];
        assert_ne!(roster_hash(&a), roster_hash(&b));
    }

    /// The commissioning turn's own connection, made outside the pool, keeps
    /// the pool's acquire timeout: a database that takes the connection and
    /// never answers the handshake does not hold the start.
    #[tokio::test]
    async fn a_database_that_never_answers_does_not_hold_the_commissioning_turn() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let silent = tokio::spawn(async move {
            let mut held = Vec::new();
            while let Ok((socket, _)) = listener.accept().await {
                held.push(socket);
            }
        });
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .acquire_timeout(Duration::from_millis(50))
            .connect_lazy_with(
                sqlx::postgres::PgConnectOptions::new()
                    .host("127.0.0.1")
                    .port(port)
                    .ssl_mode(sqlx::postgres::PgSslMode::Disable),
            );

        let bounded = tokio::time::timeout(
            Duration::from_secs(5),
            commission_robots(&pool, Uuid::new_v4()),
        )
        .await;
        silent.abort();

        let Ok(Err(e)) = bounded else {
            panic!("the turn must end within its connection budget: {bounded:?}");
        };
        assert!(e.contains("no connection within"), "{e}");
    }
}
