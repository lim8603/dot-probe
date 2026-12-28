//! How the host agent starts a managed program on its own: a value per package, overridden per
//! install.
//!
//! The package-wide value is set once and reaches every host that runs the package; an install
//! may override any of its four fields, and clearing an override goes back to the package value.
//! The agent gets the effective value with `Configure` and keeps it in its ledger, so its start
//! sequence runs while Solution is out of reach. An agent that misses a change gets it once its
//! next report shows the old value ([`crate::agent_reporting`]). Nothing recorded starts
//! nothing: the package defaults are all off. See ADR-048.
//!
//! - `GET` / `PUT /sw-packages/{id}/autostart` — the package-wide value. A write is sent at once
//!   to every reachable host that runs the package.
//! - `GET` / `PUT /sw-instances/{id}/autostart` — one install's overrides and what follows.
//!
//! Reads are open to every authenticated role; writes take `require_sw_install`, as the restart
//! option does.

use axum::extract::{Path, State};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use futures_util::StreamExt as _;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::{AuthUser, ClientIp, require_sw_install};
use crate::entities::audit;
use crate::error::{ApiError, ApiResult};

/// Longest start delay, in seconds.
pub const MAX_DELAY_SECS: u32 = 3600;
/// Highest start order.
pub const MAX_ORDER: u32 = 9999;

/// The four start options of a managed program.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct AutostartValues {
    /// Start the program once after each host boot.
    pub enabled: bool,
    /// Seconds to wait, once the program's turn has come, before starting it. 0 to 3600.
    pub start_delay_secs: u32,
    /// Ascending; the same number starts together. 0 to 9999.
    pub start_order: u32,
    /// After the agent restarts within one boot, start the program when it is not running.
    pub after_agent_restart: bool,
}

/// One install's overrides; an absent or null field follows the package value.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct AutostartOverride {
    /// Overrides [`AutostartValues::enabled`].
    pub enabled: Option<bool>,
    /// Overrides [`AutostartValues::start_delay_secs`].
    pub start_delay_secs: Option<u32>,
    /// Overrides [`AutostartValues::start_order`].
    pub start_order: Option<u32>,
    /// Overrides [`AutostartValues::after_agent_restart`].
    pub after_agent_restart: Option<bool>,
}

/// One install's start options as the screen shows them: where they come from and what the
/// agent gets.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct InstallAutostart {
    /// The package-wide value.
    pub package: AutostartValues,
    /// This install's overrides.
    pub overrides: AutostartOverride,
    /// What the host agent gets: each override where set, the package value otherwise.
    pub effective: AutostartValues,
}

/// The value the agent gets: each override where set, the package value otherwise.
#[must_use]
pub fn effective(package: AutostartValues, overrides: AutostartOverride) -> AutostartValues {
    AutostartValues {
        enabled: overrides.enabled.unwrap_or(package.enabled),
        start_delay_secs: overrides
            .start_delay_secs
            .unwrap_or(package.start_delay_secs),
        start_order: overrides.start_order.unwrap_or(package.start_order),
        after_agent_restart: overrides
            .after_agent_restart
            .unwrap_or(package.after_agent_restart),
    }
}

/// What the ledger owns about an install and sends to its host agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InstallOptions {
    /// `off`, `on_failure` or `on_failure_rollback`.
    pub(crate) restart_policy: String,
    /// The effective start options.
    pub(crate) autostart: AutostartValues,
    /// The agent leaves the start after a boot to this server.
    pub(crate) ask_first: bool,
}

fn check_range(delay: Option<u32>, order: Option<u32>) -> ApiResult<()> {
    if delay.is_some_and(|d| d > MAX_DELAY_SECS) {
        return Err(ApiError::Validation(format!(
            "start_delay_secs must be 0 to {MAX_DELAY_SECS}"
        )));
    }
    if order.is_some_and(|o| o > MAX_ORDER) {
        return Err(ApiError::Validation(format!(
            "start_order must be 0 to {MAX_ORDER}"
        )));
    }
    Ok(())
}

/// Ledger integers are bounded by the migration's checks, so a value out of `u32` is a broken
/// row read as 0 rather than a panic.
fn unsigned(v: i32) -> u32 {
    u32::try_from(v).unwrap_or(0)
}

fn signed(v: u32) -> i32 {
    i32::try_from(v).unwrap_or(i32::MAX)
}

#[derive(sqlx::FromRow)]
struct InstallRow {
    restart_policy: String,
    ask_first: bool,
    p_enabled: bool,
    p_delay: i32,
    p_order: i32,
    p_after: bool,
    i_enabled: Option<bool>,
    i_delay: Option<i32>,
    i_order: Option<i32>,
    i_after: Option<bool>,
}

impl InstallRow {
    fn package(&self) -> AutostartValues {
        AutostartValues {
            enabled: self.p_enabled,
            start_delay_secs: unsigned(self.p_delay),
            start_order: unsigned(self.p_order),
            after_agent_restart: self.p_after,
        }
    }

    fn overrides(&self) -> AutostartOverride {
        AutostartOverride {
            enabled: self.i_enabled,
            start_delay_secs: self.i_delay.map(unsigned),
            start_order: self.i_order.map(unsigned),
            after_agent_restart: self.i_after,
        }
    }
}

/// The package value and overrides of install `id`, through its release to its family.
const INSTALL_SQL: &str = "SELECT si.restart_policy, fleet_knows_a_pair(si.id) AS ask_first,
        p.autostart_enabled  AS p_enabled,  p.autostart_delay_secs AS p_delay,
        p.autostart_order    AS p_order,    p.autostart_after_agent_restart AS p_after,
        si.autostart_enabled AS i_enabled,  si.autostart_delay_secs AS i_delay,
        si.autostart_order   AS i_order,    si.autostart_after_agent_restart AS i_after
   FROM sw_instances si
   JOIN sw_release_artifacts a ON a.id = si.artifact_id
   JOIN sw_releases r ON r.id = a.release_id
   JOIN sw_packages p ON p.id = r.package_id
  WHERE si.id = $1";

async fn install_row(pool: &sqlx::PgPool, id: Uuid) -> Result<Option<InstallRow>, sqlx::Error> {
    sqlx::query_as(INSTALL_SQL)
        .bind(id)
        .fetch_optional(pool)
        .await
}

/// What install `id` sends to its host agent, or `None` when there is no such install.
///
/// # Errors
///
/// Any database error.
pub(crate) async fn install_options(
    pool: &sqlx::PgPool,
    id: Uuid,
) -> Result<Option<InstallOptions>, sqlx::Error> {
    Ok(install_row(pool, id).await?.map(|row| InstallOptions {
        autostart: effective(row.package(), row.overrides()),
        ask_first: row.ask_first,
        restart_policy: row.restart_policy,
    }))
}

/// Sends install `id`'s options to its host agent; false when it could not be reached. An agent
/// that is not reached gets them from its next report.
pub(crate) async fn push_install(pool: &sqlx::PgPool, id: Uuid) -> bool {
    let Ok(target) = crate::agent_client::resolve(pool, id).await else {
        return false;
    };
    let Ok(Some(options)) = install_options(pool, id).await else {
        return false;
    };
    crate::entities::sw_operations::send_options(&target, &options).await
}

/// Hosts sent to at once when a package value goes out.
const PUSH_AT_ONCE: usize = 16;

/// Sends the new value to every host that runs package `id`, off the request and several hosts at
/// a time: one host that does not answer must hold neither the screen nor the hosts after it, and
/// every host not reached gets it from its next report.
fn push_package(pool: &sqlx::PgPool, id: Uuid) {
    let pool = pool.clone();
    tokio::spawn(async move {
        let installs: Vec<Uuid> = match sqlx::query_scalar(
            "SELECT si.id
               FROM sw_instances si
               JOIN sw_release_artifacts a ON a.id = si.artifact_id
               JOIN sw_releases r ON r.id = a.release_id
              WHERE r.package_id = $1 AND si.agent_instance_id IS NOT NULL",
        )
        .bind(id)
        .fetch_all(&pool)
        .await
        {
            Ok(ids) => ids,
            Err(e) => {
                tracing::warn!(package = %id, error = %e, "start options not sent out");
                return;
            }
        };
        let reached = futures_util::stream::iter(installs.iter().copied())
            .map(|install| push_install(&pool, install))
            .buffer_unordered(PUSH_AT_ONCE)
            .filter(|reached| std::future::ready(*reached))
            .count()
            .await;
        tracing::info!(
            package = %id,
            installs = installs.len(),
            reached,
            "start options sent; the hosts not reached get them on their next report"
        );
    });
}

/// `GET /sw-packages/{id}/autostart`.
#[utoipa::path(
    get, path = "/api/v1/sw-packages/{id}/autostart",
    params(("id" = Uuid, Path, description = "Package id")),
    responses(
        (status = 200, body = AutostartValues),
        (status = 404, description = "No such package"),
    ),
    tag = "sw-packages"
)]
async fn get_package(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    _user: AuthUser,
) -> ApiResult<Json<AutostartValues>> {
    package_values(&state.pool, id).await.map(Json)
}

async fn package_values(pool: &sqlx::PgPool, id: Uuid) -> ApiResult<AutostartValues> {
    let row: Option<(bool, i32, i32, bool)> = sqlx::query_as(
        "SELECT autostart_enabled, autostart_delay_secs, autostart_order,
                autostart_after_agent_restart
           FROM sw_packages WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    let (enabled, delay, order, after) = row.ok_or(ApiError::NotFound)?;
    Ok(AutostartValues {
        enabled,
        start_delay_secs: unsigned(delay),
        start_order: unsigned(order),
        after_agent_restart: after,
    })
}

/// `PUT /sw-packages/{id}/autostart`: the package-wide value, sent at once to every host that
/// runs the package.
#[utoipa::path(
    put, path = "/api/v1/sw-packages/{id}/autostart",
    params(("id" = Uuid, Path, description = "Package id")),
    request_body = AutostartValues,
    responses(
        (status = 200, body = AutostartValues),
        (status = 404, description = "No such package"),
        (status = 422, description = "A delay or an order out of range"),
    ),
    tag = "sw-packages"
)]
async fn put_package(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    user: AuthUser,
    ip: ClientIp,
    Json(body): Json<AutostartValues>,
) -> ApiResult<Json<AutostartValues>> {
    require_sw_install(&user)?;
    check_range(Some(body.start_delay_secs), Some(body.start_order))?;
    let mut tx = state.pool.begin().await?;
    let updated = sqlx::query(
        "UPDATE sw_packages
            SET autostart_enabled = $2, autostart_delay_secs = $3, autostart_order = $4,
                autostart_after_agent_restart = $5, updated_at = now()
          WHERE id = $1",
    )
    .bind(id)
    .bind(body.enabled)
    .bind(signed(body.start_delay_secs))
    .bind(signed(body.start_order))
    .bind(body.after_agent_restart)
    .execute(&mut *tx)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(ApiError::NotFound);
    }
    audit::record(
        &mut *tx,
        user.user_id,
        "sw_package.autostart_set",
        "sw_package",
        id,
        serde_json::to_value(body).unwrap_or_default(),
        ip.0.as_deref(),
    )
    .await?;
    tx.commit().await?;
    push_package(&state.pool, id);
    Ok(Json(body))
}

/// `GET /sw-instances/{id}/autostart`.
#[utoipa::path(
    get, path = "/api/v1/sw-instances/{id}/autostart",
    params(("id" = Uuid, Path, description = "Install id")),
    responses(
        (status = 200, body = InstallAutostart),
        (status = 404, description = "No such install"),
    ),
    tag = "sw-instances"
)]
async fn get_install(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    _user: AuthUser,
) -> ApiResult<Json<InstallAutostart>> {
    install_view(&state.pool, id).await.map(Json)
}

async fn install_view(pool: &sqlx::PgPool, id: Uuid) -> ApiResult<InstallAutostart> {
    let row = install_row(pool, id).await?.ok_or(ApiError::NotFound)?;
    let (package, overrides) = (row.package(), row.overrides());
    Ok(InstallAutostart {
        package,
        overrides,
        effective: effective(package, overrides),
    })
}

/// `PUT /sw-instances/{id}/autostart`: this install's overrides, all four at once — a null field
/// follows the package value. Saved first and sent at once; an agent that does not answer now
/// gets it when its next report shows the old value.
#[utoipa::path(
    put, path = "/api/v1/sw-instances/{id}/autostart",
    params(("id" = Uuid, Path, description = "Install id")),
    request_body = AutostartOverride,
    responses(
        (status = 200, body = InstallAutostart),
        (status = 404, description = "No such install"),
        (status = 422, description = "A delay or an order out of range"),
    ),
    tag = "sw-instances"
)]
async fn put_install(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    user: AuthUser,
    ip: ClientIp,
    Json(body): Json<AutostartOverride>,
) -> Result<Response, ApiError> {
    require_sw_install(&user)?;
    check_range(body.start_delay_secs, body.start_order)?;
    let mut tx = state.pool.begin().await?;
    let updated = sqlx::query(
        "UPDATE sw_instances
            SET autostart_enabled = $2, autostart_delay_secs = $3, autostart_order = $4,
                autostart_after_agent_restart = $5, updated_at = now()
          WHERE id = $1",
    )
    .bind(id)
    .bind(body.enabled)
    .bind(body.start_delay_secs.map(signed))
    .bind(body.start_order.map(signed))
    .bind(body.after_agent_restart)
    .execute(&mut *tx)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(ApiError::NotFound);
    }
    audit::record(
        &mut *tx,
        user.user_id,
        "sw_instance.autostart_set",
        "sw_instance",
        id,
        serde_json::to_value(body).unwrap_or_default(),
        ip.0.as_deref(),
    )
    .await?;
    tx.commit().await?;
    if !push_install(&state.pool, id).await {
        tracing::info!(instance = %id, "start options saved; the host agent gets them on its next report");
    }
    Ok(Json(install_view(&state.pool, id).await?).into_response())
}

/// The four endpoints.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/sw-packages/{id}/autostart",
            get(get_package).put(put_package),
        )
        .route(
            "/sw-instances/{id}/autostart",
            get(get_install).put(put_install),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_override_wins_where_set_and_the_package_value_stands_elsewhere() {
        let package = AutostartValues {
            enabled: true,
            start_delay_secs: 5,
            start_order: 10,
            after_agent_restart: false,
        };
        assert_eq!(effective(package, AutostartOverride::default()), package);
        let overrides = AutostartOverride {
            start_delay_secs: Some(30),
            after_agent_restart: Some(true),
            ..AutostartOverride::default()
        };
        assert_eq!(
            effective(package, overrides),
            AutostartValues {
                start_delay_secs: 30,
                after_agent_restart: true,
                ..package
            }
        );
        let off = AutostartOverride {
            enabled: Some(false),
            ..AutostartOverride::default()
        };
        assert!(!effective(package, off).enabled);
    }

    #[test]
    fn a_delay_or_an_order_out_of_range_is_refused() {
        assert!(check_range(Some(MAX_DELAY_SECS), Some(MAX_ORDER)).is_ok());
        assert!(check_range(None, None).is_ok());
        assert!(check_range(Some(MAX_DELAY_SECS + 1), None).is_err());
        assert!(check_range(None, Some(MAX_ORDER + 1)).is_err());
    }
}
