//! HTTP application assembly — shared state and the top-level router.

use axum::routing::get;
use axum::{Router, middleware};
use sqlx::PgPool;

use crate::config::{AuthConfig, MapConfig, OtaConfig};
use crate::{auth, entities};

/// Shared application state handed to every handler.
#[derive(Clone)]
pub struct AppState {
    /// Connection pool for the Solution-server `PostgreSQL` database.
    pub pool: PgPool,
    /// OTA package storage + trusted verifying key (TASK-017).
    pub ota: OtaConfig,
    /// JWT signing/verification + account-lock policy (TASK-136).
    pub auth: AuthConfig,
    /// Background source/tile asset storage (TASK-059B, ADR-028).
    pub maps: MapConfig,
    /// The last agent discovery round (TASK-064). **Process memory, not a
    /// table** — a candidate is an observation, and putting observations in the
    /// ledger would answer *"which organization runs what"* with guesses.
    pub agents: std::sync::Arc<entities::agent_discovery::CandidateStore>,
}

// Lets extractors that only need the auth policy (`ClientIp`) take it via
// `FromRef` instead of the whole state.
impl axum::extract::FromRef<AppState> for AuthConfig {
    fn from_ref(state: &AppState) -> Self {
        state.auth.clone()
    }
}

/// Build the full Solution-server router over the given state.
///
/// Baseline-data CRUD (TASK-015), solution lifecycle (TASK-016), OTA (TASK-017),
/// World Pack generation (TASK-018) and users + auth (TASK-136) are all mounted
/// under `/api/v1`.
pub fn build_router(state: AppState) -> Router {
    // Master-data mutations require the solution-write tier (#101: server
    // mirrors the client `solution:write` matrix). Reads stay open to every
    // authenticated role, which the method-aware middleware preserves.
    // `users` (own admin tier), `solutions` (mixed write/operate/admin tiers,
    // gated per handler) and `promotion_gates` (Administrator, per handler)
    // are deliberately outside this group.
    let master = Router::new()
        .merge(entities::organizations::routes())
        .merge(entities::robot_models::routes())
        .merge(entities::robot_instances::routes())
        .merge(entities::capabilities::routes())
        .merge(entities::equipment_kinds::routes())
        .merge(entities::equipment_types::routes())
        .merge(entities::equipments::routes())
        .merge(entities::protocols::routes())
        .merge(entities::payloads::routes())
        .merge(entities::payload_instances::routes())
        .merge(entities::maps::routes())
        .merge(entities::map_versions::routes())
        .merge(entities::overlays::routes())
        .merge(entities::job_templates::routes())
        .merge(entities::sw_packages::routes())
        .merge(entities::sw_releases::routes())
        .merge(entities::sw_instances::routes())
        .merge(entities::sw_operations::routes())
        // 발견은 원장 쓰기가 아니지만 **원장 진입의 입구**라 같은 그룹에 둔다 —
        // 승인은 핸들러가 `require_sw_install` 로 한 번 더 좁힌다 (ADR-047 §3).
        .merge(entities::agent_discovery::routes())
        .merge(entities::work_instruction_packs::routes())
        .merge(entities::world_packs::routes())
        // Solution-wide settings (TASK-176 ⑨): reads open, writes Administrator —
        // exactly the master-data tiers, so the same middleware.
        .merge(entities::settings::routes())
        .route_layer(middleware::from_fn(auth::require_master_write));

    // Simulation domain (ADR-043): reads are gated too — IA-Q9 (#131) puts the
    // whole simulation surface behind Developer/Administrator, unlike master
    // data whose reads are open. Hence its own group, not `master`.
    let simulation = entities::simulation_jobs::routes()
        .route_layer(middleware::from_fn(auth::require_simulation_domain));

    // Everything except login/refresh sits behind the auth gate: users + all
    // master-data CRUD require a valid access token (TASK-136).
    let protected = Router::new()
        .merge(auth::protected_routes())
        .merge(entities::users::routes())
        .merge(entities::solutions::routes())
        .merge(entities::solution_overrides::routes())
        .merge(entities::promotion_gates::routes())
        .merge(simulation)
        .merge(master);

    // Test-only forced deletion (#113, 이월 A3). Compiled in only under the
    // `test-support` feature and still behind the auth gate below — the feature
    // is the barrier that matters, the token is defence in depth.
    #[cfg(feature = "test-support")]
    let protected = protected.merge(crate::test_support::routes());

    let protected = protected.route_layer(middleware::from_fn_with_state(
        state.clone(),
        auth::require_auth,
    ));

    let api = Router::new().merge(auth::public_routes()).merge(protected);

    Router::new()
        .route("/health", get(health))
        .nest("/api/v1", api)
        .with_state(state)
}

/// Liveness probe — returns 200 with a small JSON body.
async fn health() -> axum::Json<serde_json::Value> {
    axum::Json(serde_json::json!({ "status": "ok" }))
}
