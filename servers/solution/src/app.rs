//! HTTP application assembly — shared state and the top-level router.

use axum::http::StatusCode;
use axum::response::Response;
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
    /// OTA package storage + trusted verifying key.
    pub ota: OtaConfig,
    /// JWT signing/verification + account-lock policy.
    pub auth: AuthConfig,
    /// Background (map) source and tile asset storage (ADR-028).
    pub maps: MapConfig,
    /// The last agent discovery round. **Process memory, not a table** — a
    /// candidate is an observation, and putting observations in the ledger would
    /// answer *"which organization runs what"* with guesses.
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
/// Everything but `/health` is nested under `/api/v1`; everything there except
/// `/auth/login`, `/auth/refresh` and `/auth/signup` requires a valid access token.
pub fn build_router(state: AppState) -> Router {
    // Master-data mutations require the solution-write tier (the server mirror
    // of the client `solution:write` permission). Reads stay open to every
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
        .merge(entities::payload_tags::routes())
        .merge(entities::drive_limits::routes())
        .merge(entities::robot_settings::routes())
        .merge(entities::robot_alarm_catalog::routes())
        .merge(entities::payload_instances::routes())
        .merge(entities::maps::routes())
        .merge(entities::map_versions::routes())
        .merge(entities::overlays::routes())
        .merge(entities::job_templates::routes())
        .merge(entities::sw_packages::routes())
        .merge(entities::sw_releases::routes())
        .merge(entities::sw_instances::routes())
        .merge(entities::sw_operations::routes())
        .merge(entities::sw_autostart::routes())
        // Software updates the fleet handed over: reads open, the retry and
        // cancel actions Administrator and above, per handler.
        .merge(entities::sw_update_signals::routes())
        // Discovery is not a ledger write, but it is **the entrance to the ledger**,
        // so it sits in this group; approval is narrowed further by the handler's
        // `require_sw_install` (ADR-047 §3).
        .merge(entities::agent_discovery::routes())
        .merge(entities::work_instruction_packs::routes())
        .merge(entities::world_packs::routes())
        // Solution-wide settings: reads open, writes Administrator and above —
        // exactly the master-data tiers, so the same middleware.
        .merge(entities::settings::routes())
        // Agent host clocks: read-only here, the clock watch writes them.
        .merge(entities::host_clocks::routes())
        // Redundant fleet pairs this server witnesses: writes
        // Administrator and above, per handler.
        .merge(entities::fleet_pairs::routes())
        .route_layer(middleware::from_fn(auth::require_master_write));

    // Simulation domain (ADR-043): reads are gated too — the whole simulation
    // surface sits behind Administrator and above, unlike master data whose reads
    // are open. Hence its own group, not `master`.
    let simulation = entities::simulation_jobs::routes()
        .route_layer(middleware::from_fn(auth::require_simulation_domain));

    // Everything except login/refresh/signup sits behind the auth gate: users + all
    // master-data CRUD require a valid access token.
    let protected = Router::new()
        .merge(auth::protected_routes())
        .merge(entities::users::routes())
        .merge(entities::signups::routes())
        .merge(entities::solutions::routes())
        .merge(entities::solution_overrides::routes())
        .merge(entities::robot_instances::counters_write_routes())
        .merge(entities::promotion_gates::routes())
        .merge(simulation)
        .merge(master);

    // Test-only forced deletion. Compiled in only under the `test-support`
    // feature and still behind the auth gate below — the feature is the barrier
    // that matters, the token is defence in depth.
    #[cfg(feature = "test-support")]
    let protected = protected.merge(crate::test_support::routes());

    let protected = protected.route_layer(middleware::from_fn_with_state(
        state.clone(),
        auth::require_auth,
    ));

    // Outermost, so an error the framework words itself (a path, a body or a
    // method it refuses) answers the error body too.
    let api = Router::new()
        .merge(auth::public_routes())
        .merge(protected)
        // Its own, so a path the API does not serve is not answered with the
        // console's page.
        .fallback(no_such_route)
        .layer(middleware::map_response(probe_rest::json_errors));

    Router::new()
        .route("/health", get(health))
        .nest("/api/v1", api)
        .with_state(state)
}

/// The answer for a path under the API that no route serves.
async fn no_such_route() -> Response {
    probe_rest::response(
        StatusCode::NOT_FOUND,
        probe_rest::ErrorBody::new("no such API path"),
    )
}

/// Liveness probe — returns 200 with a small JSON body.
async fn health() -> axum::Json<serde_json::Value> {
    axum::Json(serde_json::json!({ "status": "ok" }))
}
