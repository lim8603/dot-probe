//! `GET /host-clocks`: how far each agent host's clock is from this server's (TASK-194).
//!
//! The rows come from [`crate::clock_watch`]; this only reads them. Open to every
//! authenticated role, like the other master-data reads.

use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::prelude::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::app::AppState;
use crate::entities::settings::clock_tolerance;
use crate::error::ApiResult;

/// The latest reading of one agent host.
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
    /// Host minus server, milliseconds; positive when the host is ahead.
    pub offset_ms: f64,
    /// Round trip on the wire, milliseconds. The offset is off by at most half of it.
    pub rtt_ms: f64,
    /// `ok`, `warn` or `error` against the tolerance when it was measured.
    pub level: String,
    pub level_since: DateTime<Utc>,
    /// When this reading was taken. A host that stopped answering keeps its last one.
    pub measured_at: DateTime<Utc>,
}

/// Every host's reading with the tolerance they are judged by.
#[derive(Debug, Serialize, ToSchema)]
pub struct HostClocks {
    /// `clock.warn_ms`.
    pub warn_ms: u64,
    /// `clock.error_ms`.
    pub error_ms: u64,
    /// Worst first, then by host name.
    pub hosts: Vec<HostClock>,
}

pub fn routes() -> Router<AppState> {
    Router::new().route("/host-clocks", get(list))
}

async fn list(State(state): State<AppState>) -> ApiResult<Json<HostClocks>> {
    let (warn_ms, error_ms) = clock_tolerance(&state.pool).await?;
    let hosts = sqlx::query_as::<_, HostClock>(
        "SELECT c.instance_id, si.host_name, si.host_kind, ri.serial_number AS robot_serial,
                si.solution_host,
                c.offset_ms, c.rtt_ms, c.level, c.level_since, c.measured_at
           FROM host_clock_readings c
           JOIN sw_instances si ON si.id = c.instance_id
           LEFT JOIN robot_instances ri ON ri.id = si.robot_instance_id
          ORDER BY CASE c.level WHEN 'error' THEN 0 WHEN 'warn' THEN 1 ELSE 2 END,
                   si.host_name",
    )
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(HostClocks {
        warn_ms,
        error_ms,
        hosts,
    }))
}
