//! `/fleet-pairs`: redundant fleet pairs this server witnesses (TASK-193 R10b · ADR-081 D9).
//!
//! A pair names its two hosts; [`crate::fleet_witness`] refuses a lease to any
//! other host. Reads are open like the other master data; creating and removing
//! a pair is Administrator and above, as for putting software on a host. A pair
//! whose lease is held cannot be removed: its active fleet would lose the lease
//! and stop.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{delete, get};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::prelude::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::{AuthUser, require_sw_install};
use crate::error::{ApiError, ApiResult};

/// A redundant fleet pair and where its lease stands.
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct FleetPair {
    pub id: Uuid,
    pub name: String,
    /// The two hosts, as each fleet names its own (`COMPUTERNAME` / `HOSTNAME`).
    pub host_a: String,
    pub host_b: String,
    /// Whether a fleet of the pair holds the lease now.
    pub held: bool,
    /// The host holding it now or, when nobody does, the one that held it last.
    pub holder_host: Option<String>,
    /// How many times the lease has changed hands.
    pub generation: i64,
    /// How the holder last reported the other host's database: `unknown`,
    /// `synchronous` or `behind`. Only a synchronous standby takes over on its own.
    pub standby_db: String,
    pub updated_at: DateTime<Utc>,
}

/// Body of a new pair.
#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateFleetPair {
    pub name: String,
    pub host_a: String,
    pub host_b: String,
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/fleet-pairs", get(list).post(create))
        .route("/fleet-pairs/{id}", delete(remove))
}

const COLUMNS: &str = "id, name, host_a, host_b, holder_epoch IS NOT NULL AS held, holder_host, \
                       generation, standby_db, updated_at";

async fn list(State(state): State<AppState>) -> ApiResult<Json<Vec<FleetPair>>> {
    let pairs =
        sqlx::query_as::<_, FleetPair>(&format!("SELECT {COLUMNS} FROM fleet_pairs ORDER BY name"))
            .fetch_all(&state.pool)
            .await?;
    Ok(Json(pairs))
}

async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<CreateFleetPair>,
) -> ApiResult<(StatusCode, Json<FleetPair>)> {
    require_sw_install(&user)?;
    let (name, host_a, host_b) = (body.name.trim(), body.host_a.trim(), body.host_b.trim());
    if name.is_empty() || host_a.is_empty() || host_b.is_empty() {
        return Err(ApiError::Validation(
            "name, host_a and host_b are required".to_owned(),
        ));
    }
    if host_a == host_b {
        return Err(ApiError::Validation(
            "a pair needs two different hosts".to_owned(),
        ));
    }
    let pair = sqlx::query_as::<_, FleetPair>(&format!(
        "INSERT INTO fleet_pairs (name, host_a, host_b) VALUES ($1, $2, $3) RETURNING {COLUMNS}"
    ))
    .bind(name)
    .bind(host_a)
    .bind(host_b)
    .fetch_one(&state.pool)
    .await?;
    Ok((StatusCode::CREATED, Json(pair)))
}

async fn remove(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    require_sw_install(&user)?;
    let held: Option<bool> =
        sqlx::query_scalar("SELECT holder_epoch IS NOT NULL FROM fleet_pairs WHERE id = $1")
            .bind(id)
            .fetch_optional(&state.pool)
            .await?;
    match held {
        None => Err(ApiError::NotFound),
        Some(true) => Err(ApiError::Conflict(
            "a fleet of this pair holds the lease — stop the pair first".to_owned(),
        )),
        Some(false) => {
            sqlx::query("DELETE FROM fleet_pairs WHERE id = $1 AND holder_epoch IS NULL")
                .bind(id)
                .execute(&state.pool)
                .await?;
            Ok(StatusCode::NO_CONTENT)
        }
    }
}
