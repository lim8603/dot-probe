//! `/sw-update-signals`: the software updates the Fleet handed over, and a person's
//! two ways out of a failed one.
//!
//! Each row is one update: the Fleet parked and holds a robot, signalled it ready,
//! and [`crate::sw_update_installer`] installs and tells the Fleet how it ended.
//! When the install fails the Fleet keeps the robot held with an alarm, and the
//! person who answers it acts here:
//!
//! - **Install again** puts a `failed` row back to `pending`; the worker picks it
//!   up as if the Fleet had just signalled. An install whose end the worker did
//!   not hear (a restart, a lost link) stays `installing` while the host agent is
//!   at it. Unless the agent then runs the release, it is the same failed row and
//!   takes the same action.
//! - **Cancel** closes a `failed` or `pending` row as `cancelled`; the worker
//!   tells the Fleet, which cancels the update order and returns the robot.
//!   A cancellation is final: doing the update after all is a new update order.
//!
//! An `installing` row takes neither: an install in progress is not interrupted
//! from the console. Both actions are host installs, so they take
//! `require_sw_install`. Reads stay open to every authenticated role.

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::prelude::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::{AuthUser, ClientIp, require_sw_install};
use crate::entities::audit;
use crate::error::{ApiError, ApiResult};
use crate::message_codes as codes;
use crate::page::{ExactKind, ListSpec, PageParams, Paged, fetch_page};

/// The list reads the view, which adds the package and version the release names.
const SPEC: ListSpec = ListSpec {
    table: "sw_update_signals_list",
    sortable: &[
        "robot_serial",
        "package_name",
        "release_version",
        "status",
        "signaled_at",
        "attempted_at",
        "completed_at",
        "fleet_reported_at",
    ],
    filter_exact: &[
        ("status", ExactKind::Text),
        ("robot_instance_id", ExactKind::Uuid),
        ("release_id", ExactKind::Text),
    ],
    filter_like: &["robot_serial", "package_name"],
};

/// One software update the Fleet handed over; one-to-one with the columns of the
/// `sw_update_signals_list` view.
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SwUpdateSignal {
    pub id: Uuid,
    /// The serial the robot went by when the signal was recorded.
    pub robot_serial: String,
    pub robot_instance_id: Uuid,
    /// The release the Fleet asked the robot to run, as the Fleet sent it.
    pub release_id: String,
    /// The release's package; `null` when the release id names no release.
    pub package_name: Option<String>,
    /// The release's version; `null` when the release id names no release.
    pub release_version: Option<String>,
    /// `pending`, `installing`, `installed`, `failed` or `cancelled`.
    pub status: String,
    /// Why the install failed; set only while `failed`.
    pub failure_reason: Option<String>,
    /// When the Fleet signalled the robot ready.
    pub signaled_at: DateTime<Utc>,
    /// When an install last started.
    pub attempted_at: Option<DateTime<Utc>>,
    /// When the update settled as `installed`, `failed` or `cancelled`.
    pub completed_at: Option<DateTime<Utc>>,
    /// When the Fleet answered for the outcome; `null` while it is still owed and
    /// the worker keeps sending it.
    pub fleet_reported_at: Option<DateTime<Utc>>,
}

/// `/sw-update-signals` routes.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/sw-update-signals", get(list))
        .route("/sw-update-signals/{id}/retry", post(retry))
        .route("/sw-update-signals/{id}/cancel", post(cancel))
}

/// `GET /sw-update-signals`: the update history, newest signal first unless
/// `sort` says otherwise.
async fn list(
    State(state): State<AppState>,
    Query(raw): Query<HashMap<String, String>>,
) -> ApiResult<Json<Paged<SwUpdateSignal>>> {
    let mut params = PageParams::from_query(&raw)?;
    if params.sort.is_none() {
        params.sort = Some(("signaled_at".to_owned(), false));
    }
    Ok(Json(fetch_page(&state.pool, &SPEC, &params, None).await?))
}

/// `POST /sw-update-signals/{id}/retry`: installs a failed update again. 409 for
/// any other state. Administrator and above.
async fn retry(
    State(state): State<AppState>,
    user: AuthUser,
    ip: ClientIp,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<SwUpdateSignal>> {
    require_sw_install(&user)?;
    settle(
        &state,
        &user,
        &ip,
        id,
        "UPDATE sw_update_signals
            SET status = 'pending', failure_reason = NULL, completed_at = NULL,
                fleet_reported_at = NULL
          WHERE id = $1 AND status = 'failed'
        RETURNING id",
        "sw_update_signal.retry",
        (
            codes::SW_UPDATE_RETRY_NOT_FAILED,
            "only a failed update can be installed again",
        ),
    )
    .await
}

/// `POST /sw-update-signals/{id}/cancel`: cancels a failed or waiting update,
/// so the Fleet returns the robot without it. 409 while installing or once
/// settled otherwise. Administrator and above.
async fn cancel(
    State(state): State<AppState>,
    user: AuthUser,
    ip: ClientIp,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<SwUpdateSignal>> {
    require_sw_install(&user)?;
    settle(
        &state,
        &user,
        &ip,
        id,
        "UPDATE sw_update_signals
            SET status = 'cancelled', completed_at = now(), fleet_reported_at = NULL
          WHERE id = $1 AND status IN ('failed', 'pending')
        RETURNING id",
        "sw_update_signal.cancel",
        (
            codes::SW_UPDATE_CANCEL_NOT_ALLOWED,
            "only a failed or waiting update can be cancelled — an install in progress is not \
             interrupted",
        ),
    )
    .await
}

/// Runs one guarded state change with its audit row and answers the row after it.
///
/// `change` must update only when the row is in a state the action allows and
/// return its id. No row back means the id is unknown (404) or the row is in
/// another state (409, naming the state it is in).
async fn settle(
    state: &AppState,
    user: &AuthUser,
    ip: &ClientIp,
    id: Uuid,
    change: &'static str,
    action: &str,
    (code, refusal): (&str, &str),
) -> ApiResult<Json<SwUpdateSignal>> {
    let mut tx = state.pool.begin().await?;
    let changed: Option<Uuid> = sqlx::query_scalar(change)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
    if changed.is_none() {
        let status: Option<String> =
            sqlx::query_scalar("SELECT status FROM sw_update_signals WHERE id = $1")
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?;
        return Err(match status {
            None => ApiError::NotFound,
            Some(status) => ApiError::coded(
                axum::http::StatusCode::CONFLICT,
                code,
                [],
                format!("{refusal} (this one is {status})"),
            ),
        });
    }
    audit::record(
        &mut *tx,
        user.user_id,
        action,
        "sw_update_signal",
        id,
        serde_json::json!({}),
        ip.0.as_deref(),
    )
    .await?;
    tx.commit().await?;
    let row =
        sqlx::query_as::<_, SwUpdateSignal>("SELECT * FROM sw_update_signals_list WHERE id = $1")
            .bind(id)
            .fetch_one(&state.pool)
            .await?;
    Ok(Json(row))
}
