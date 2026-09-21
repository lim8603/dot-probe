//! `promotion_gates` — per-solution promotion gate records (`data_model.md` §2.13,
//! TASK-016; list-shaped since ADR-075, 0075).
//!
//! A gate passes when no blocking check failed, or when it is force-approved
//! ([`gate_catalog::passes`]). Force approval requires a reason (BR-SOL-03).
//! Mounted under `/solutions/{id}/promotion-gates`; the promotion transition
//! itself lives in [`super::solutions`] (`POST /solutions/{id}/promote`).

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::prelude::FromRow;
use sqlx::types::Json as SqlJson;
use utoipa::ToSchema;
use uuid::Uuid;

use super::gate_catalog::{self, CheckResult, CheckSpec, CheckStatus};
use crate::app::AppState;
use crate::error::{ApiError, ApiResult};
use crate::page::{ExactKind, ListSpec, PageParams, Paged, fetch_page};

const SPEC: ListSpec = ListSpec {
    table: "promotion_gates",
    sortable: &["created_at", "approved_at"],
    filter_exact: &[("force_approved", ExactKind::Bool)],
    filter_like: &[],
};

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct PromotionGate {
    pub id: Uuid,
    pub solution_id: Uuid,
    /// One element per check, in catalogue order (ADR-075).
    #[schema(value_type = Vec<CheckResult>)]
    pub checks: SqlJson<Vec<CheckResult>>,
    pub force_approved: bool,
    pub force_reason: Option<String>,
    pub approved_by: Option<Uuid>,
    pub approved_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

/// A manually asserted check: key + verdict. Group and severity come from
/// the catalogue, never from the caller.
#[derive(Debug, Deserialize, ToSchema)]
pub struct CheckInput {
    pub key: String,
    pub status: CheckStatus,
    pub detail: Option<String>,
}

/// `POST /solutions/{id}/promotion-gates` body — a gate recorded by hand.
#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateGate {
    #[serde(default)]
    pub checks: Vec<CheckInput>,
    #[serde(default)]
    pub force_approved: bool,
    pub force_reason: Option<String>,
    pub approved_by: Option<Uuid>,
}

/// What [`insert_gate`] persists — the server-evaluated shape `promote`
/// builds, and what a manual record resolves to.
pub(crate) struct NewGate {
    pub checks: Vec<CheckResult>,
    pub force_approved: bool,
    pub force_reason: Option<String>,
    pub approved_by: Option<Uuid>,
}

impl NewGate {
    /// The single pass definition both `create` and `promote` use
    /// (#092 Sage review) — [`gate_catalog::passes`].
    pub(crate) fn passes(&self) -> bool {
        gate_catalog::passes(&self.checks, self.force_approved)
    }
}

/// BR-SOL-03: a force approval must carry a non-empty reason.
pub(crate) fn require_force_reason(force_approved: bool, reason: Option<&String>) -> ApiResult<()> {
    if force_approved && reason.is_none_or(|r| r.trim().is_empty()) {
        return Err(ApiError::Validation(
            "force_reason is required when force_approved is true".to_owned(),
        ));
    }
    Ok(())
}

/// Routes nested under the `/solutions/{id}` namespace, plus the catalogue.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/solutions/{id}/promotion-gates", get(list).post(create))
        .route("/promotion-gate-catalog", get(catalog))
}

/// What the gate knows how to check — the client draws the checklist from
/// this before any verdict exists.
async fn catalog() -> Json<&'static [CheckSpec]> {
    Json(gate_catalog::CATALOG)
}

async fn list(
    State(state): State<AppState>,
    Path(solution_id): Path<Uuid>,
    Query(raw): Query<HashMap<String, String>>,
) -> ApiResult<Json<Paged<PromotionGate>>> {
    let params = PageParams::from_query(&raw)?;
    Ok(Json(
        fetch_page(
            &state.pool,
            &SPEC,
            &params,
            Some(("solution_id", solution_id)),
        )
        .await?,
    ))
}

/// Record a gate manually. Administrator only — the verdicts are
/// caller-asserted, so an open endpoint would let any authenticated user forge
/// an all-green gate (#092 Sage review). The promotion transition itself
/// evaluates checks server-side (`solutions::promote`).
async fn create(
    State(state): State<AppState>,
    Path(solution_id): Path<Uuid>,
    user: crate::auth::AuthUser,
    Json(body): Json<CreateGate>,
) -> ApiResult<(StatusCode, Json<PromotionGate>)> {
    crate::auth::require_administrator(&user)?;
    require_force_reason(body.force_approved, body.force_reason.as_ref())?;
    let mut checks = body
        .checks
        .into_iter()
        .map(|c| {
            gate_catalog::spec(&c.key)
                .map(|spec| CheckResult::new(spec, c.status, c.detail))
                .ok_or_else(|| ApiError::Validation(format!("unknown gate check: {}", c.key)))
        })
        .collect::<ApiResult<Vec<_>>>()?;
    gate_catalog::sort_by_catalog(&mut checks);

    // Actor identity derives from the token, never the body (#097 B2 클래스,
    // #101 Sage): a body-supplied approver would let the record blame someone
    // who never acted. `promote` already stamps this way (solutions.rs).
    let gate = NewGate {
        checks,
        force_approved: body.force_approved,
        force_reason: body.force_reason,
        approved_by: Some(user.user_id),
    };
    let passes = gate.passes();
    let row = insert_gate(&state.pool, solution_id, &gate, passes).await?;
    Ok((StatusCode::CREATED, Json(row)))
}

/// Persist one gate record; `passes` stamps `approved_at`.
pub(crate) async fn insert_gate<'e, E>(
    executor: E,
    solution_id: Uuid,
    gate: &NewGate,
    passes: bool,
) -> Result<PromotionGate, sqlx::Error>
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres>,
{
    sqlx::query_as::<_, PromotionGate>(
        "INSERT INTO promotion_gates
            (solution_id, checks, force_approved, force_reason, approved_by, approved_at)
         VALUES ($1, $2, $3, $4, $5, CASE WHEN $6 THEN now() ELSE NULL END)
         RETURNING *",
    )
    .bind(solution_id)
    .bind(SqlJson(&gate.checks))
    .bind(gate.force_approved)
    .bind(&gate.force_reason)
    .bind(gate.approved_by)
    .bind(passes)
    .fetch_one(executor)
    .await
}

// NOTE: the former `latest_gate_passes` start-guard is gone (#092 Sage review):
// a failed promote attempt persisting as the newest gate was silently revoking
// startability. `Running(Live)` eligibility is now the promotion axis itself —
// `solutions::start` checks `lifecycle == "live"`, and promotion is the only
// way to get there. Gate rows are audit records, not a live authorization bit.
