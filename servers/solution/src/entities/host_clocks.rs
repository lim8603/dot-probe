//! `GET /host-clocks`: how far each agent host's clock is from this server's (TASK-194).
//!
//! The readings come from [`crate::clock_watch`]; this reads them, open to every
//! authenticated role like the other master-data reads. Who keeps a host's clock
//! (`solution` or the site's IT) is set here by an Administrator (ADR-080).

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::prelude::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::{AuthUser, require_sw_install};
use crate::entities::settings::clock_tolerance;
use crate::error::{ApiError, ApiResult};

/// One agent host the server keeps and its latest reading. A host never
/// measured yet, as one that has not answered since it was approved, comes
/// with the reading fields `null` and `stale` set, so its time role fault shows.
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct HostClock {
    /// The agent's `sw_instances` row.
    pub instance_id: Uuid,
    pub host_name: String,
    /// `Server`, `Robot` or `Equipment`; `null` when nobody said.
    pub host_kind: Option<String>,
    /// The robot this host is, when it is one.
    pub robot_serial: Option<String>,
    /// This server runs on this host; it serves time to the others (ADR-080).
    pub solution_host: bool,
    /// `solution`: the server keeps this clock; `site_it`: the site's IT does, it is only measured.
    pub clock_management: String,
    /// The host's time service says it is synchronised; `null` until first read.
    pub time_synced: Option<bool>,
    /// What the time service follows, in its own words.
    pub time_source: Option<String>,
    /// Why the host has not taken its time role, when it has not, in the server's
    /// or the agent's words.
    pub time_role_error: Option<String>,
    /// The same, as one of `server_host_unknown`, `server_host_loopback`,
    /// `agent_unreachable`, `agent_owned_elsewhere`, `agent_call_failed` or
    /// `agent_refused`, for a screen to word. `null` with a `time_role_error`
    /// only until the server next tries the host, within a measuring round.
    pub time_role_error_code: Option<String>,
    /// Host minus server, milliseconds; positive when the host is ahead. `null`
    /// until first measured.
    pub offset_ms: Option<f64>,
    /// Round trip on the wire, milliseconds. The offset is off by at most half of it.
    pub rtt_ms: Option<f64>,
    /// `ok`, `warn` or `error` against the tolerance when it was measured.
    pub level: Option<String>,
    pub level_since: Option<DateTime<Utc>>,
    /// When this reading was taken. A host that stopped answering keeps its last one.
    pub measured_at: Option<DateTime<Utc>>,
    /// The reading is older than `stale_after_ms` by the server's clock, or
    /// there is none: the host is not answering, and `offset_ms` and `level`
    /// are its last if any. Judged here, since the screen's own clock is one
    /// of the clocks being compared.
    pub stale: bool,
}

/// Every host's reading with the tolerance they are judged by and how the server keeps time.
#[derive(Debug, Serialize, ToSchema)]
pub struct HostClocks {
    /// `clock.source`: `ntp` or `self`.
    pub source: String,
    /// `clock.ntp_servers`, followed when the source is `ntp`.
    pub ntp_servers: Vec<String>,
    /// `clock.warn_ms`.
    pub warn_ms: u64,
    /// `clock.error_ms`.
    pub error_ms: u64,
    /// How old a reading is when it counts as `stale`: three measuring rounds.
    pub stale_after_ms: u64,
    /// Worst first, then by host name.
    pub hosts: Vec<HostClock>,
}

/// Body of the management change.
#[derive(Debug, Deserialize, ToSchema)]
pub struct SetClockManagement {
    /// `solution` or `site_it`.
    pub mode: String,
}

/// The values `clock_management` takes.
pub const CLOCK_MANAGEMENT: [&str; 2] = ["solution", "site_it"];

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/host-clocks", get(list))
        .route("/host-clocks/{instance_id}/management", put(set_management))
        .route("/host-clocks/sync", post(sync_all))
        .route("/host-clocks/sync/latest", get(latest_sync))
}

/// Sends every host the server keeps (or the ones named) its time role again and resyncs it
/// now, the server's own host first. Administrator and above. Answers when every host has
/// answered.
async fn sync_all(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<SyncHosts>,
) -> ApiResult<Json<crate::time_roles::SyncRun>> {
    require_sw_install(&user)?;
    let only = if body.instance_ids.is_empty() {
        None
    } else {
        let known: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM sw_instances WHERE id = ANY($1) AND agent_id IS NOT NULL",
        )
        .bind(&body.instance_ids)
        .fetch_one(&state.pool)
        .await?;
        if usize::try_from(known).ok() != Some(body.instance_ids.len()) {
            return Err(ApiError::NotFound);
        }
        Some(body.instance_ids.as_slice())
    };
    Ok(Json(
        crate::time_roles::sync_all(&state.pool, Some(user.user_id), only).await?,
    ))
}

/// Which hosts a sync covers.
#[derive(Debug, Deserialize, ToSchema)]
pub struct SyncHosts {
    /// Agent rows to sync; empty = every host the server keeps. An id that is not an agent
    /// row refuses the whole request with 404.
    #[serde(default)]
    pub instance_ids: Vec<Uuid>,
}

/// The most recent sync-all; 404 before the first.
async fn latest_sync(State(state): State<AppState>) -> ApiResult<Json<crate::time_roles::SyncRun>> {
    crate::time_roles::latest_run(&state.pool)
        .await?
        .map(Json)
        .ok_or(ApiError::NotFound)
}

/// Sets who keeps one agent host's clock. Administrator and above, as for approving hosts.
async fn set_management(
    State(state): State<AppState>,
    user: AuthUser,
    Path(instance_id): Path<Uuid>,
    Json(body): Json<SetClockManagement>,
) -> ApiResult<StatusCode> {
    require_sw_install(&user)?;
    if !CLOCK_MANAGEMENT.contains(&body.mode.as_str()) {
        return Err(ApiError::Validation(format!(
            "mode must be one of {}",
            CLOCK_MANAGEMENT.join(" / ")
        )));
    }
    // A clock handed to the site's IT has no time role, so no fault in taking one.
    let updated = sqlx::query(
        "UPDATE sw_instances
            SET clock_management = $2, updated_at = now(),
                time_role_error = CASE WHEN $2 = 'site_it' THEN NULL ELSE time_role_error END,
                time_role_error_code =
                    CASE WHEN $2 = 'site_it' THEN NULL ELSE time_role_error_code END
          WHERE id = $1 AND agent_id IS NOT NULL",
    )
    .bind(instance_id)
    .bind(&body.mode)
    .execute(&state.pool)
    .await?
    .rows_affected();
    if updated == 0 {
        return Err(ApiError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}

/// How old a reading is when it counts as stale: three measuring rounds, so one
/// late or missed round does not flag a host that still answers.
const STALE_AFTER: std::time::Duration = crate::clock_watch::MEASURE_INTERVAL.saturating_mul(3);

async fn list(State(state): State<AppState>) -> ApiResult<Json<HostClocks>> {
    let (warn_ms, error_ms) = clock_tolerance(&state.pool).await?;
    let (source, ntp_servers) = crate::entities::settings::clock_source(&state.pool).await?;
    let stale_after_ms = u64::try_from(STALE_AFTER.as_millis()).unwrap_or(u64::MAX);
    // `measured_at` is stamped by the database's `now()`, so staleness is judged
    // by the same clock.
    // Every host with an agent, measured or not; one never measured sorts with the errors.
    let hosts = sqlx::query_as::<_, HostClock>(
        "SELECT si.id AS instance_id, si.host_name, si.host_kind, ri.serial_number AS robot_serial,
                si.solution_host, si.clock_management,
                si.time_synced, si.time_source, si.time_role_error, si.time_role_error_code,
                c.offset_ms, c.rtt_ms, c.level, c.level_since, c.measured_at,
                COALESCE(c.measured_at < now() - $1 * interval '1 millisecond', true) AS stale
           FROM sw_instances si
           LEFT JOIN host_clock_readings c ON c.instance_id = si.id
           LEFT JOIN robot_instances ri ON ri.id = si.robot_instance_id
          WHERE si.agent_id IS NOT NULL OR c.instance_id IS NOT NULL
          ORDER BY CASE c.level WHEN 'error' THEN 0 WHEN 'warn' THEN 2 WHEN 'ok' THEN 3 ELSE 1 END,
                   si.host_name",
    )
    .bind(i64::try_from(stale_after_ms).unwrap_or(i64::MAX))
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(HostClocks {
        source,
        ntp_servers,
        warn_ms,
        error_ms,
        stale_after_ms,
        hosts,
    }))
}
