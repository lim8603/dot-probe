//! HTTP application assembly — shared state and the top-level router.

use axum::Router;
use axum::routing::get;
use sqlx::PgPool;

use crate::config::OtaConfig;
use crate::entities;

/// Shared application state handed to every handler.
#[derive(Clone)]
pub struct AppState {
    /// Connection pool for the Solution-server `PostgreSQL` database.
    pub pool: PgPool,
    /// OTA package storage + trusted verifying key (TASK-017).
    pub ota: OtaConfig,
}

/// Build the full Solution-server router over the given state.
///
/// Baseline-data CRUD (TASK-015), solution lifecycle (TASK-016), OTA (TASK-017)
/// and World Pack generation (TASK-018) are all mounted under `/api/v1`.
pub fn build_router(state: AppState) -> Router {
    let api = Router::new()
        .merge(entities::robot_models::routes())
        .merge(entities::robot_instances::routes())
        .merge(entities::equipments::routes())
        .merge(entities::payloads::routes())
        .merge(entities::payload_instances::routes())
        .merge(entities::layouts::routes())
        .merge(entities::solutions::routes())
        .merge(entities::promotion_gates::routes())
        .merge(entities::sw_packages::routes())
        .merge(entities::world_packs::routes());

    Router::new()
        .route("/health", get(health))
        .nest("/api/v1", api)
        .with_state(state)
}

/// Liveness probe — returns 200 with a small JSON body.
async fn health() -> axum::Json<serde_json::Value> {
    axum::Json(serde_json::json!({ "status": "ok" }))
}
