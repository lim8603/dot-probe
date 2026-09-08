//! `world_packs` — World Pack rows (`data_model.md` §2.3, TASK-018, S-SOL-REF-01).
//!
//! A World Pack is the single source of truth a simulation and a live site both
//! reference: `manifest + world.ir + meta_mapping` with a reproducible content
//! hash computed by the shared [`probe_world`] crate, so every server derives
//! the *same* hash for the same content.
//!
//! **Packs are a promotion output (ADR-067).** `solutions::promote` assembles
//! one from the pinned background version + the solution's overlay
//! (`world_ir::assemble`) and stores it through [`store`]. There is no public
//! route that creates a pack: the old `POST /maps/{id}/world-packs` lives
//! behind the `test-support` feature (`crate::test_support`) for suites that
//! need a pack without a promotion. The read routes stay for lineage displays.
//!
//! World Packs are immutable (BR-SOL-07): the same content yields the same
//! hash, so [`store`] reuses the existing row instead of conflicting. There is
//! deliberately no update or delete route.

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use sqlx::prelude::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::app::AppState;
use crate::error::{ApiError, ApiResult};
use crate::page::{ExactKind, ListSpec, PageParams, Paged, fetch_page};

use super::world_ir::Assembled;

const SPEC: ListSpec = ListSpec {
    table: "world_packs",
    sortable: &["world_pack_hash", "created_at"],
    filter_exact: &[
        ("map_id", ExactKind::Uuid),
        ("world_pack_hash", ExactKind::Text),
    ],
    filter_like: &[],
};

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct WorldPackRow {
    pub id: Uuid,
    pub map_id: Uuid,
    pub world_pack_hash: String,
    pub manifest: Value,
    pub world_ir: Value,
    pub meta_mapping: Option<Value>,
    pub created_at: DateTime<Utc>,
    // `pack_data` (BYTEA) is left NULL in the MVP — the JSONB IR is sufficient.
}

/// `/world-packs` + nested `/maps/{id}/world-packs` read routes (ADR-024).
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/world-packs", get(list_all))
        .route("/world-packs/{id}", get(get_one))
        .route("/maps/{map_id}/world-packs", get(list_for_map))
}

async fn list_all(
    State(state): State<AppState>,
    Query(raw): Query<HashMap<String, String>>,
) -> ApiResult<Json<Paged<WorldPackRow>>> {
    let params = PageParams::from_query(&raw)?;
    Ok(Json(fetch_page(&state.pool, &SPEC, &params, None).await?))
}

async fn list_for_map(
    State(state): State<AppState>,
    Path(map_id): Path<Uuid>,
    Query(raw): Query<HashMap<String, String>>,
) -> ApiResult<Json<Paged<WorldPackRow>>> {
    let params = PageParams::from_query(&raw)?;
    Ok(Json(
        fetch_page(&state.pool, &SPEC, &params, Some(("map_id", map_id))).await?,
    ))
}

async fn get_one(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<WorldPackRow>> {
    let row = sqlx::query_as::<_, WorldPackRow>("SELECT * FROM world_packs WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok(Json(row))
}

/// Store an assembled pack for `map_id` and return its hash. Same content =
/// same hash = the existing row is kept (ADR-067 결정 2 — promotion must not
/// 409 on "we already made exactly this"). Runs on the caller's executor so
/// promotion can put it in its transaction.
///
/// # Errors
///
/// Database errors only — a duplicate hash is not one.
pub async fn store<'e, E>(executor: E, map_id: Uuid, pack: &Assembled) -> ApiResult<String>
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres>,
{
    sqlx::query(
        "INSERT INTO world_packs (map_id, world_pack_hash, manifest, world_ir, meta_mapping)
         VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (world_pack_hash) DO NOTHING",
    )
    .bind(map_id)
    .bind(&pack.hash)
    .bind(&pack.manifest)
    .bind(&pack.world_ir)
    .bind(&pack.meta_mapping)
    .execute(executor)
    .await?;
    Ok(pack.hash.clone())
}
