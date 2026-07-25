//! `promotion_gates` — per-solution promotion gate records (`data_model.md` §2.13,
//! TASK-016; fifth check `layout_integrity_passed` per ADR-020, TASK-058E).
//!
//! A gate passes when all five checks (replay, benchmark, contract,
//! compatibility, layout integrity) are green, or when it is force-approved.
//! Force approval requires a reason (BR-SOL-03). Mounted under
//! `/solutions/{id}/promotion-gates`; the promotion transition itself lives in
//! [`super::solutions`] (`POST /solutions/{id}/promote`).

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::prelude::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::app::AppState;
use crate::error::{ApiError, ApiResult};
use crate::page::{ExactKind, ListSpec, PageParams, Paged, fetch_page};

const SPEC: ListSpec = ListSpec {
    table: "promotion_gates",
    sortable: &["created_at", "approved_at"],
    filter_exact: &[("force_approved", ExactKind::Bool)],
    filter_like: &[],
};

// RATIONALE: these flags map 1:1 to the promotion_gates columns (data_model.md
// §2.13). They are independent persisted check results, not a state that would
// be better expressed as an enum, so the >3-bool lint does not apply here.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct PromotionGate {
    pub id: Uuid,
    pub solution_id: Uuid,
    pub replay_passed: bool,
    pub benchmark_passed: bool,
    pub contract_test_passed: bool,
    pub compatibility_passed: bool,
    pub layout_integrity_passed: bool,
    /// Why layout integrity failed, when the server can name it (D3: which
    /// nodes the route graph cannot reach). `None` when the check passed or
    /// when the record predates the detail column (0025).
    pub layout_integrity_detail: Option<String>,
    pub force_approved: bool,
    pub force_reason: Option<String>,
    pub approved_by: Option<Uuid>,
    pub approved_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

// RATIONALE: mirrors the persisted check flags (see `PromotionGate`); independent
// inputs, not enum-shaped state.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateGate {
    #[serde(default)]
    pub replay_passed: bool,
    #[serde(default)]
    pub benchmark_passed: bool,
    #[serde(default)]
    pub contract_test_passed: bool,
    #[serde(default)]
    pub compatibility_passed: bool,
    #[serde(default)]
    pub layout_integrity_passed: bool,
    /// Server-authored explanation for a failed layout-integrity check. Manual
    /// gate records leave it unset — a human recording a check by hand states
    /// their reasoning in `force_reason`, not here.
    #[serde(default, skip_deserializing)]
    pub layout_integrity_detail: Option<String>,
    #[serde(default)]
    pub force_approved: bool,
    pub force_reason: Option<String>,
    pub approved_by: Option<Uuid>,
}

impl CreateGate {
    /// Same pass rule as [`PromotionGate::passes`], evaluated before
    /// persistence — the single source both `create` and `promote` use.
    pub(crate) fn passes(&self) -> bool {
        self.force_approved
            || (self.replay_passed
                && self.benchmark_passed
                && self.contract_test_passed
                && self.compatibility_passed
                && self.layout_integrity_passed)
    }
}

/// Routes nested under the `/solutions/{id}` namespace.
pub fn routes() -> Router<AppState> {
    Router::new().route("/solutions/{id}/promotion-gates", get(list).post(create))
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

/// Record a gate manually. Administrator only — the check booleans are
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
    // BR-SOL-03: a force approval must carry a non-empty reason.
    if body.force_approved
        && body
            .force_reason
            .as_ref()
            .is_none_or(|r| r.trim().is_empty())
    {
        return Err(ApiError::Validation(
            "force_reason is required when force_approved is true".to_owned(),
        ));
    }

    // Actor identity derives from the token, never the body (#097 B2 클래스,
    // #101 Sage): a body-supplied approver would let the record blame someone
    // who never acted. `promote` already stamps this way (solutions.rs).
    let body = CreateGate {
        approved_by: Some(user.user_id),
        ..body
    };
    let passes = body.passes();
    let row = insert_gate(&state.pool, solution_id, &body, passes).await?;
    Ok((StatusCode::CREATED, Json(row)))
}

/// Persist one gate record; `passes` stamps `approved_at`.
pub(crate) async fn insert_gate<'e, E>(
    executor: E,
    solution_id: Uuid,
    body: &CreateGate,
    passes: bool,
) -> Result<PromotionGate, sqlx::Error>
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres>,
{
    sqlx::query_as::<_, PromotionGate>(
        "INSERT INTO promotion_gates
            (solution_id, replay_passed, benchmark_passed, contract_test_passed,
             compatibility_passed, layout_integrity_passed, layout_integrity_detail,
             force_approved, force_reason, approved_by, approved_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, CASE WHEN $11 THEN now() ELSE NULL END)
         RETURNING *",
    )
    .bind(solution_id)
    .bind(body.replay_passed)
    .bind(body.benchmark_passed)
    .bind(body.contract_test_passed)
    .bind(body.compatibility_passed)
    .bind(body.layout_integrity_passed)
    .bind(&body.layout_integrity_detail)
    .bind(body.force_approved)
    .bind(&body.force_reason)
    .bind(body.approved_by)
    .bind(passes)
    .fetch_one(executor)
    .await
}

// NOTE: the former `latest_gate_passes` start-guard is gone (#092 Sage review):
// a failed promote attempt persisting as the newest gate was silently revoking
// startability. `Running(Live)` eligibility is now the promotion axis itself —
// `solutions::start` checks `lifecycle == "live"`, and promotion is the only
// way to get there. Gate rows are audit records, not a live authorization bit.
