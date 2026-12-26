//! `simulation_jobs` and `simulation_reservations`: the simulation job domain. See
//! ADR-043.
//!
//! The order simulator's reservations (publication rules) and run settings are
//! first-class data in the Solution database, keyed by solution. A solution has any
//! number of jobs (scenarios), at most one of them active. The push
//! (`SyncSimulation`) sends only the active job, so editing an inactive scenario does
//! not reach the simulator.
//!
//! A reservation row maps the order simulator's `Schedule` field for field.
//! `position` is the display order and **part of publication determinism**: the
//! simulator's seeded RNG is consumed in reservation order, so reordering makes the
//! same seed publish differently.
//!
//! Every method, reads included, needs Administrator or above: the simulation
//! surface has one grade for reading and control. That is why these routes are
//! mounted outside the `require_master_write` group, whose reads are open.
//!
//! Only a draft's scenarios change. A live solution runs real robots and carries no
//! simulation settings, and a retired one is read-only, so their scenarios refuse
//! every change (`simulation_not_draft`) and stay on record: a clone takes them to
//! the next draft (`copy_to`). See ADR-082.
//!
//! Every mutation calls `resync_simulation_solutions` after commit. The hash no-op
//! stands in for an impact analysis, so editing an inactive scenario costs one cheap
//! round trip, and live solutions are excluded by that function's
//! `Running(Simulation)` filter. See ADR-039.

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::prelude::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use super::{audit, empty_array};
use crate::app::AppState;
use crate::auth::{AuthUser, ClientIp};
use crate::error::{ApiError, ApiResult};
use crate::page::{
    ExactKind, ListSpec, PageParams, Paged, expected_version, fetch_page, json_with_version_etag,
    stale_or_missing,
};

const SPEC: ListSpec = ListSpec {
    table: "simulation_jobs",
    sortable: &["name", "created_at", "updated_at"],
    filter_exact: &[("solution_id", ExactKind::Uuid)],
    filter_like: &["name"],
};

/// Step kinds a reservation may dictate (ADR-037). The order simulator's mapping
/// to proto folds *unknown* kinds into `move` silently; this closed list at the
/// editing surface keeps a typo from becoming a surprise `move`.
const STEP_KINDS: [&str; 4] = ["move", "pick", "drop", "work_instruction"];

/// The longest place name a scenario stores, as its column holds.
const MAX_PLACE_CHARS: usize = 200;

/// When a scenario's reservations publish first after a start or a reset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum FirstFiring {
    /// Each one period out: the run warms up over its longest period.
    OnePeriodOut,
    /// Each at a moment drawn evenly over its first period: the run starts as a site
    /// already at work, and a reservation slower than the run still publishes in it.
    Spread,
}

impl FirstFiring {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::OnePeriodOut => "one_period_out",
            Self::Spread => "spread",
        }
    }
}

/// A simulation job (scenario) of one solution.
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SimulationJob {
    pub id: Uuid,
    pub solution_id: Uuid,
    pub name: String,
    /// At most one job per solution is active: the one the push sends.
    pub active: bool,
    /// Speed multiplier; `10` runs a 10-minute cycle in 1 minute.
    pub rate: f64,
    /// RNG seed. The seed plus the reservation snapshot reproduces a run.
    pub seed: i64,
    /// Share of publications withdrawn on purpose, `0..=1`.
    pub cancel_rate: f64,
    /// Where a payload goes when the fleet refuses to withdraw its order, since a robot
    /// has it: named as a reservation's `destination` is. `null` = back to the order's
    /// own origin. See ADR-035.
    pub cancel_destination: Option<String>,
    /// When the reservations publish first after a start or a reset. `null` = as the
    /// order simulator itself is set up (`ORDER_SIM_START`, one period out unless set).
    #[schema(value_type = Option<FirstFiring>)]
    pub first_firing: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub version: i32,
}

/// Body of `POST /simulation-jobs`. `rate` defaults to 1.0, `seed` to 1 and
/// `cancel_rate` to 0; a new job starts inactive. `cancel_destination` and
/// `first_firing` left out are `null`: see [`SimulationJob`].
#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateSimulationJob {
    pub solution_id: Uuid,
    pub name: String,
    #[serde(default = "default_rate")]
    pub rate: f64,
    #[serde(default = "default_seed")]
    pub seed: i64,
    #[serde(default)]
    pub cancel_rate: f64,
    #[serde(default)]
    pub cancel_destination: Option<String>,
    #[serde(default)]
    pub first_firing: Option<FirstFiring>,
}

/// Body of `PUT /simulation-jobs/{id}`. It replaces the whole row: `cancel_destination`
/// and `first_firing` left out are `null`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateSimulationJob {
    pub name: String,
    pub rate: f64,
    pub seed: i64,
    pub cancel_rate: f64,
    /// Not empty, and at most 200 characters.
    #[serde(default)]
    pub cancel_destination: Option<String>,
    #[serde(default)]
    pub first_firing: Option<FirstFiring>,
}

fn default_rate() -> f64 {
    1.0
}

fn default_seed() -> i64 {
    1
}

/// One publication rule of a simulation job.
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct SimulationReservation {
    pub id: Uuid,
    pub job_id: Uuid,
    /// Operator-facing name (usually the source station).
    pub name: String,
    pub origin: String,
    pub destination: String,
    pub payload_type: String,
    /// The source station's work cycle, in seconds.
    pub period_secs: i64,
    pub jitter_secs: i64,
    /// How urgent its orders are: `0` low, `1` normal, `2` high, `3` urgent.
    pub priority: i32,
    /// Stop after this many publications; `null` runs forever.
    #[serde(rename = "limit")]
    pub limit_count: Option<i64>,
    pub paused: bool,
    /// Extra data the station sends with every order: an object or `null`. See
    /// ADR-036.
    pub extra_json: Option<Value>,
    /// Dictated step sequence (ADR-037); `[]` = the fleet plans the move from origin
    /// to destination itself.
    pub steps: Value,
    /// Display order **and** publication determinism (see module doc).
    pub position: i32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub version: i32,
}

/// The priority of a reservation that names none.
fn normal_priority() -> i32 {
    i32::from(probe_proto::order::OrderPriority::Normal)
}

/// Body of `POST /simulation-jobs/{id}/reservations` and of
/// `PUT /simulation-reservations/{id}`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertSimulationReservation {
    pub name: String,
    pub origin: String,
    pub destination: String,
    pub payload_type: String,
    pub period_secs: i64,
    #[serde(default)]
    pub jitter_secs: i64,
    /// How urgent its orders are: `0` low, `1` normal, `2` high, `3` urgent. Not
    /// given = normal.
    #[serde(default = "normal_priority")]
    pub priority: i32,
    #[serde(default, rename = "limit")]
    pub limit_count: Option<i64>,
    #[serde(default)]
    pub paused: bool,
    #[serde(default)]
    pub extra_json: Option<Value>,
    #[serde(default = "empty_array")]
    pub steps: Value,
    /// `null` = append on create, keep current on update.
    #[serde(default)]
    pub position: Option<i32>,
}

/// Run-setting checks: the order simulator's env parser rules (positive `rate`,
/// `cancel_rate` in `0..=1`) plus a non-negative seed and a `cancel_destination` that
/// names a place, applied when saved. The DB CHECK is the last belt; this gives the 422
/// message.
fn validate_job(
    name: &str,
    rate: f64,
    seed: i64,
    cancel_rate: f64,
    cancel_destination: Option<&str>,
) -> ApiResult<()> {
    if name.trim().is_empty() {
        return Err(ApiError::Validation("name must not be empty".to_owned()));
    }
    if !(rate.is_finite() && rate > 0.0) {
        return Err(ApiError::Validation(
            "rate must be a positive number".to_owned(),
        ));
    }
    if seed < 0 {
        return Err(ApiError::Validation("seed must not be negative".to_owned()));
    }
    if !(cancel_rate.is_finite() && (0.0..=1.0).contains(&cancel_rate)) {
        return Err(ApiError::Validation(
            "cancel_rate must be between 0.0 and 1.0".to_owned(),
        ));
    }
    if cancel_destination
        .is_some_and(|place| place.trim().is_empty() || place.chars().count() > MAX_PLACE_CHARS)
    {
        return Err(ApiError::Validation(format!(
            "cancel_destination must name a place in 1 to {MAX_PLACE_CHARS} characters, or be null"
        )));
    }
    Ok(())
}

/// Reservation checks: the order simulator's `ScheduleError` cases (incomplete
/// rule, zero period), the closed step-kind vocabulary, and `extra_json` as an object
/// (the editing-surface side of the rule by which Fleet refuses a non-object; see
/// ADR-036).
fn validate_reservation(body: &UpsertSimulationReservation) -> ApiResult<()> {
    for (field, value) in [
        ("name", &body.name),
        ("origin", &body.origin),
        ("destination", &body.destination),
        ("payload_type", &body.payload_type),
    ] {
        if value.trim().is_empty() {
            return Err(ApiError::Validation(format!("{field} must not be empty")));
        }
    }
    if body.period_secs <= 0 {
        return Err(ApiError::Validation(
            "period_secs must be positive — a rule that never waits is a busy loop".to_owned(),
        ));
    }
    if body.jitter_secs < 0 {
        return Err(ApiError::Validation(
            "jitter_secs must not be negative".to_owned(),
        ));
    }
    if probe_proto::order::OrderPriority::try_from(body.priority).is_err() {
        return Err(ApiError::Validation(
            "priority must be 0 (low), 1 (normal), 2 (high) or 3 (urgent)".to_owned(),
        ));
    }
    if body.limit_count.is_some_and(|n| n < 0) {
        return Err(ApiError::Validation(
            "limit must not be negative".to_owned(),
        ));
    }
    if body.extra_json.as_ref().is_some_and(|e| !e.is_object()) {
        return Err(ApiError::Validation(
            "extra_json must be a JSON object".to_owned(),
        ));
    }
    let steps = body
        .steps
        .as_array()
        .ok_or_else(|| ApiError::Validation("steps must be an array".to_owned()))?;
    for (i, step) in steps.iter().enumerate() {
        let obj = step
            .as_object()
            .ok_or_else(|| ApiError::Validation(format!("steps[{i}] must be an object")))?;
        let kind = obj.get("kind").and_then(Value::as_str).unwrap_or("");
        if !STEP_KINDS.contains(&kind) {
            return Err(ApiError::Validation(format!(
                "steps[{i}].kind must be one of move | pick | drop | work_instruction"
            )));
        }
        let target = obj.get("target").and_then(Value::as_str).unwrap_or("");
        if target.trim().is_empty() {
            return Err(ApiError::Validation(format!(
                "steps[{i}].target must not be empty"
            )));
        }
    }
    Ok(())
}

/// What a scenario change names, to find the solution it belongs to.
#[derive(Clone, Copy)]
enum Owner {
    Solution(Uuid),
    Job(Uuid),
    Reservation(Uuid),
}

/// Refuses a change to the scenarios of a solution that is not a draft (409
/// `simulation_not_draft`). An owner that does not exist passes: the change then
/// answers 404 as it did.
async fn require_draft(pool: &sqlx::PgPool, owner: Owner) -> ApiResult<()> {
    let (sql, id) = match owner {
        Owner::Solution(id) => ("SELECT lifecycle, name FROM solutions WHERE id = $1", id),
        Owner::Job(id) => (
            "SELECT s.lifecycle, s.name FROM simulation_jobs j
               JOIN solutions s ON s.id = j.solution_id WHERE j.id = $1",
            id,
        ),
        Owner::Reservation(id) => (
            "SELECT s.lifecycle, s.name FROM simulation_reservations r
               JOIN simulation_jobs j ON j.id = r.job_id
               JOIN solutions s ON s.id = j.solution_id WHERE r.id = $1",
            id,
        ),
    };
    let solution: Option<(String, String)> =
        sqlx::query_as(sql).bind(id).fetch_optional(pool).await?;
    match solution {
        Some((lifecycle, name)) if lifecycle != "draft" => {
            let message = format!(
                "solution {name} is {lifecycle} — its simulation scenarios are kept as they \
                 are; clone it to change them in the next draft"
            );
            Err(ApiError::coded(
                axum::http::StatusCode::CONFLICT,
                crate::message_codes::SIMULATION_NOT_DRAFT,
                [("solution", name)],
                message,
            ))
        }
        _ => Ok(()),
    }
}

/// Copies solution `from`'s scenarios — each job with its active flag and run
/// settings, and its reservations in order — to solution `to`, in the caller's
/// transaction. Returns how many jobs were copied.
///
/// # Errors
///
/// A database error.
pub(crate) async fn copy_to(
    conn: &mut sqlx::PgConnection,
    from: Uuid,
    to: Uuid,
) -> ApiResult<usize> {
    let jobs: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM simulation_jobs WHERE solution_id = $1")
            .bind(from)
            .fetch_all(&mut *conn)
            .await?;
    for job in &jobs {
        let copy: Uuid = sqlx::query_scalar(
            "INSERT INTO simulation_jobs
                (solution_id, name, active, rate, seed, cancel_rate, cancel_destination, first_firing)
             SELECT $2, name, active, rate, seed, cancel_rate, cancel_destination, first_firing
               FROM simulation_jobs WHERE id = $1
             RETURNING id",
        )
        .bind(job)
        .bind(to)
        .fetch_one(&mut *conn)
        .await?;
        sqlx::query(
            "INSERT INTO simulation_reservations
                (job_id, name, origin, destination, payload_type, period_secs, jitter_secs,
                 priority, limit_count, paused, extra_json, steps, position)
             SELECT $2, name, origin, destination, payload_type, period_secs, jitter_secs,
                    priority, limit_count, paused, extra_json, steps, position
               FROM simulation_reservations WHERE job_id = $1",
        )
        .bind(job)
        .bind(copy)
        .execute(&mut *conn)
        .await?;
    }
    Ok(jobs.len())
}

/// `/simulation-jobs` and `/simulation-reservations` routes.
///
/// Mounted **outside** the `require_master_write` group: that middleware lets GET
/// through, and this domain gates reads too (see the module docs).
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/simulation-jobs", get(list).post(create))
        .route(
            "/simulation-jobs/{id}",
            get(get_one).put(update).delete(delete),
        )
        .route("/simulation-jobs/{id}/activate", post(activate))
        .route("/simulation-jobs/{id}/deactivate", post(deactivate))
        .route(
            "/simulation-jobs/{id}/reservations",
            get(list_reservations).post(create_reservation),
        )
        .route(
            "/simulation-reservations/{id}",
            axum::routing::put(update_reservation).delete(delete_reservation),
        )
}

async fn list(
    State(state): State<AppState>,
    Query(raw): Query<HashMap<String, String>>,
) -> ApiResult<Json<Paged<SimulationJob>>> {
    let params = PageParams::from_query(&raw)?;
    Ok(Json(fetch_page(&state.pool, &SPEC, &params, None).await?))
}

async fn get_one(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Response> {
    let row = fetch_job(&state, id).await?;
    Ok(json_with_version_etag(row.version, row))
}

async fn fetch_job(state: &AppState, id: Uuid) -> ApiResult<SimulationJob> {
    sqlx::query_as::<_, SimulationJob>("SELECT * FROM simulation_jobs WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or(ApiError::NotFound)
}

async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    ip: ClientIp,
    Json(body): Json<CreateSimulationJob>,
) -> ApiResult<(StatusCode, Json<SimulationJob>)> {
    validate_job(
        &body.name,
        body.rate,
        body.seed,
        body.cancel_rate,
        body.cancel_destination.as_deref(),
    )?;
    require_draft(&state.pool, Owner::Solution(body.solution_id)).await?;
    let mut tx = state.pool.begin().await?;
    let row = sqlx::query_as::<_, SimulationJob>(
        "INSERT INTO simulation_jobs
            (solution_id, name, rate, seed, cancel_rate, cancel_destination, first_firing)
         VALUES ($1, $2, $3, $4, $5, $6, $7)
         RETURNING *",
    )
    .bind(body.solution_id)
    .bind(&body.name)
    .bind(body.rate)
    .bind(body.seed)
    .bind(body.cancel_rate)
    .bind(&body.cancel_destination)
    .bind(body.first_firing.map(FirstFiring::as_str))
    .fetch_one(&mut *tx)
    .await?;
    audit::record(
        &mut *tx,
        user.user_id,
        "simulation_job.create",
        "simulation_job",
        row.id,
        serde_json::json!({ "solution_id": row.solution_id, "name": row.name }),
        ip.0.as_deref(),
    )
    .await?;
    tx.commit().await?;
    crate::ordersim_client::resync_simulation_solutions(&state.pool).await;
    Ok((StatusCode::CREATED, Json(row)))
}

async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    ip: ClientIp,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(body): Json<UpdateSimulationJob>,
) -> ApiResult<Response> {
    validate_job(
        &body.name,
        body.rate,
        body.seed,
        body.cancel_rate,
        body.cancel_destination.as_deref(),
    )?;
    let expected = expected_version(&headers)?;
    require_draft(&state.pool, Owner::Job(id)).await?;
    let mut tx = state.pool.begin().await?;
    let row = sqlx::query_as::<_, SimulationJob>(
        "UPDATE simulation_jobs SET
            name = $2, rate = $3, seed = $4, cancel_rate = $5,
            cancel_destination = $7, first_firing = $8,
            version = version + 1, updated_at = now()
         WHERE id = $1 AND ($6::integer IS NULL OR version = $6)
         RETURNING *",
    )
    .bind(id)
    .bind(&body.name)
    .bind(body.rate)
    .bind(body.seed)
    .bind(body.cancel_rate)
    .bind(expected)
    .bind(&body.cancel_destination)
    .bind(body.first_firing.map(FirstFiring::as_str))
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else {
        tx.rollback().await?;
        return Err(stale_or_missing(&state.pool, SPEC.table, id).await);
    };
    audit::record(
        &mut *tx,
        user.user_id,
        "simulation_job.update",
        "simulation_job",
        id,
        serde_json::json!({ "name": row.name }),
        ip.0.as_deref(),
    )
    .await?;
    tx.commit().await?;
    crate::ordersim_client::resync_simulation_solutions(&state.pool).await;
    Ok(json_with_version_etag(row.version, row))
}

async fn delete(
    State(state): State<AppState>,
    user: AuthUser,
    ip: ClientIp,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> ApiResult<StatusCode> {
    let expected = expected_version(&headers)?;
    require_draft(&state.pool, Owner::Job(id)).await?;
    let mut tx = state.pool.begin().await?;
    let row = sqlx::query_as::<_, SimulationJob>(
        "DELETE FROM simulation_jobs
         WHERE id = $1 AND ($2::integer IS NULL OR version = $2)
         RETURNING *",
    )
    .bind(id)
    .bind(expected)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else {
        tx.rollback().await?;
        return Err(stale_or_missing(&state.pool, SPEC.table, id).await);
    };
    audit::record(
        &mut *tx,
        user.user_id,
        "simulation_job.delete",
        "simulation_job",
        id,
        serde_json::json!({ "solution_id": row.solution_id, "name": row.name }),
        ip.0.as_deref(),
    )
    .await?;
    tx.commit().await?;
    crate::ordersim_client::resync_simulation_solutions(&state.pool).await;
    Ok(StatusCode::NO_CONTENT)
}

/// Make this job the solution's active scenario, demoting any sibling in the
/// same transaction — the one-active invariant never has a two-writer window
/// (the partial unique index is the last line, and only a racer hits it).
///
/// Activating an already-active job is a no-op that returns the row unchanged.
async fn activate(
    State(state): State<AppState>,
    user: AuthUser,
    ip: ClientIp,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let expected = expected_version(&headers)?;
    require_draft(&state.pool, Owner::Job(id)).await?;
    let current = fetch_job(&state, id).await?;
    if current.active {
        return Ok(json_with_version_etag(current.version, current));
    }
    let mut tx = state.pool.begin().await?;
    let demoted: Vec<Uuid> = sqlx::query_scalar(
        "UPDATE simulation_jobs SET active = false, version = version + 1, updated_at = now()
         WHERE solution_id = $1 AND active
         RETURNING id",
    )
    .bind(current.solution_id)
    .fetch_all(&mut *tx)
    .await?;
    let row = sqlx::query_as::<_, SimulationJob>(
        "UPDATE simulation_jobs SET active = true, version = version + 1, updated_at = now()
         WHERE id = $1 AND ($2::integer IS NULL OR version = $2)
         RETURNING *",
    )
    .bind(id)
    .bind(expected)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else {
        tx.rollback().await?;
        return Err(stale_or_missing(&state.pool, SPEC.table, id).await);
    };
    audit::record(
        &mut *tx,
        user.user_id,
        "simulation_job.activate",
        "simulation_job",
        id,
        serde_json::json!({ "solution_id": row.solution_id, "demoted": demoted }),
        ip.0.as_deref(),
    )
    .await?;
    tx.commit().await?;
    crate::ordersim_client::resync_simulation_solutions(&state.pool).await;
    Ok(json_with_version_etag(row.version, row))
}

/// Leave the solution with no active scenario (no push target). Deactivating an
/// inactive job is a no-op.
async fn deactivate(
    State(state): State<AppState>,
    user: AuthUser,
    ip: ClientIp,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let expected = expected_version(&headers)?;
    require_draft(&state.pool, Owner::Job(id)).await?;
    let current = fetch_job(&state, id).await?;
    if !current.active {
        return Ok(json_with_version_etag(current.version, current));
    }
    let mut tx = state.pool.begin().await?;
    let row = sqlx::query_as::<_, SimulationJob>(
        "UPDATE simulation_jobs SET active = false, version = version + 1, updated_at = now()
         WHERE id = $1 AND ($2::integer IS NULL OR version = $2)
         RETURNING *",
    )
    .bind(id)
    .bind(expected)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else {
        tx.rollback().await?;
        return Err(stale_or_missing(&state.pool, SPEC.table, id).await);
    };
    audit::record(
        &mut *tx,
        user.user_id,
        "simulation_job.deactivate",
        "simulation_job",
        id,
        serde_json::json!({ "solution_id": row.solution_id }),
        ip.0.as_deref(),
    )
    .await?;
    tx.commit().await?;
    crate::ordersim_client::resync_simulation_solutions(&state.pool).await;
    Ok(json_with_version_etag(row.version, row))
}

/// The whole ordered set, not a page: the edit surface reads and the snapshot push
/// sends a job's reservations as one unit, and the set is bounded by the number of
/// publishing stations, not by robot count.
async fn list_reservations(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<SimulationReservation>>> {
    fetch_job(&state, id).await?;
    let rows = sqlx::query_as::<_, SimulationReservation>(
        "SELECT * FROM simulation_reservations WHERE job_id = $1
         ORDER BY position, created_at, id",
    )
    .bind(id)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

async fn create_reservation(
    State(state): State<AppState>,
    user: AuthUser,
    ip: ClientIp,
    Path(job_id): Path<Uuid>,
    Json(body): Json<UpsertSimulationReservation>,
) -> ApiResult<(StatusCode, Json<SimulationReservation>)> {
    validate_reservation(&body)?;
    require_draft(&state.pool, Owner::Job(job_id)).await?;
    fetch_job(&state, job_id).await?;
    let mut tx = state.pool.begin().await?;
    let row = sqlx::query_as::<_, SimulationReservation>(
        "INSERT INTO simulation_reservations
            (job_id, name, origin, destination, payload_type, period_secs, jitter_secs,
             priority, limit_count, paused, extra_json, steps, position)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12,
            COALESCE($13, (SELECT COALESCE(MAX(position) + 1, 0)
                           FROM simulation_reservations WHERE job_id = $1)))
         RETURNING *",
    )
    .bind(job_id)
    .bind(&body.name)
    .bind(&body.origin)
    .bind(&body.destination)
    .bind(&body.payload_type)
    .bind(body.period_secs)
    .bind(body.jitter_secs)
    .bind(body.priority)
    .bind(body.limit_count)
    .bind(body.paused)
    .bind(&body.extra_json)
    .bind(&body.steps)
    .bind(body.position)
    .fetch_one(&mut *tx)
    .await?;
    audit::record(
        &mut *tx,
        user.user_id,
        "simulation_reservation.create",
        "simulation_reservation",
        row.id,
        serde_json::json!({ "job_id": job_id, "name": row.name }),
        ip.0.as_deref(),
    )
    .await?;
    tx.commit().await?;
    crate::ordersim_client::resync_simulation_solutions(&state.pool).await;
    Ok((StatusCode::CREATED, Json(row)))
}

async fn update_reservation(
    State(state): State<AppState>,
    user: AuthUser,
    ip: ClientIp,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(body): Json<UpsertSimulationReservation>,
) -> ApiResult<Response> {
    validate_reservation(&body)?;
    let expected = expected_version(&headers)?;
    require_draft(&state.pool, Owner::Reservation(id)).await?;
    let mut tx = state.pool.begin().await?;
    let row = sqlx::query_as::<_, SimulationReservation>(
        "UPDATE simulation_reservations SET
            name = $2, origin = $3, destination = $4, payload_type = $5,
            period_secs = $6, jitter_secs = $7, priority = $8, limit_count = $9,
            paused = $10, extra_json = $11, steps = $12,
            position = COALESCE($13, position),
            version = version + 1, updated_at = now()
         WHERE id = $1 AND ($14::integer IS NULL OR version = $14)
         RETURNING *",
    )
    .bind(id)
    .bind(&body.name)
    .bind(&body.origin)
    .bind(&body.destination)
    .bind(&body.payload_type)
    .bind(body.period_secs)
    .bind(body.jitter_secs)
    .bind(body.priority)
    .bind(body.limit_count)
    .bind(body.paused)
    .bind(&body.extra_json)
    .bind(&body.steps)
    .bind(body.position)
    .bind(expected)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else {
        tx.rollback().await?;
        return Err(stale_or_missing(&state.pool, "simulation_reservations", id).await);
    };
    audit::record(
        &mut *tx,
        user.user_id,
        "simulation_reservation.update",
        "simulation_reservation",
        id,
        serde_json::json!({ "job_id": row.job_id, "name": row.name }),
        ip.0.as_deref(),
    )
    .await?;
    tx.commit().await?;
    crate::ordersim_client::resync_simulation_solutions(&state.pool).await;
    Ok(json_with_version_etag(row.version, row))
}

async fn delete_reservation(
    State(state): State<AppState>,
    user: AuthUser,
    ip: ClientIp,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> ApiResult<StatusCode> {
    let expected = expected_version(&headers)?;
    require_draft(&state.pool, Owner::Reservation(id)).await?;
    let mut tx = state.pool.begin().await?;
    let row = sqlx::query_as::<_, SimulationReservation>(
        "DELETE FROM simulation_reservations
         WHERE id = $1 AND ($2::integer IS NULL OR version = $2)
         RETURNING *",
    )
    .bind(id)
    .bind(expected)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else {
        tx.rollback().await?;
        return Err(stale_or_missing(&state.pool, "simulation_reservations", id).await);
    };
    audit::record(
        &mut *tx,
        user.user_id,
        "simulation_reservation.delete",
        "simulation_reservation",
        id,
        serde_json::json!({ "job_id": row.job_id, "name": row.name }),
        ip.0.as_deref(),
    )
    .await?;
    tx.commit().await?;
    crate::ordersim_client::resync_simulation_solutions(&state.pool).await;
    Ok(StatusCode::NO_CONTENT)
}
