//! `world_packs`: World Pack rows.
//!
//! A World Pack is the single source of truth a simulation and a live site both
//! reference: `manifest + world.ir + meta_mapping` with a reproducible content
//! hash computed by the shared [`probe_world`] crate, so every server derives
//! the *same* hash for the same content.
//!
//! Packs are a promotion output. `solutions::promote` assembles one from the
//! pinned background version and the solution's overlay (`world_ir::assemble`)
//! and stores it through [`store`]. No public route creates a pack: the
//! `POST /maps/{map_id}/world-packs` route exists only behind the `test-support`
//! feature (`crate::test_support`), for suites that need a pack without a
//! promotion. The read routes serve lineage displays. See ADR-067.
//!
//! World Packs are immutable: the same content yields the same hash, so
//! [`store`] keeps the existing row instead of conflicting. There is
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

/// A stored World Pack, immutable once written.
///
/// `world_pack_hash` is the SHA-256 content hash (hex) over the manifest, the
/// World IR and `meta_mapping`; the same content always yields the same hash.
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct WorldPackRow {
    pub id: Uuid,
    pub map_id: Uuid,
    pub world_pack_hash: String,
    pub manifest: Value,
    pub world_ir: Value,
    pub meta_mapping: Option<Value>,
    pub created_at: DateTime<Utc>,
    // `pack_data` (BYTEA) is always NULL: the JSONB IR carries the pack.
}

/// `/world-packs` and nested `/maps/{map_id}/world-packs` read routes. See ADR-024.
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

/// Stores an assembled pack for `map_id` and returns its hash.
///
/// Same content means same hash, and the existing row is kept: promotion must not
/// answer 409 for "we already made exactly this". Runs on the caller's executor
/// so promotion can put it in its transaction. See ADR-067.
///
/// # Errors
///
/// Database errors only; a duplicate hash is not one.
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

/// The stored pack with `hash`, rebuilt as the pack that was hashed, for
/// `InitFleet` to carry (ADR-039 Amendment 4).
///
/// The fleet recomputes the hash from what it receives, so the rebuilt pack must
/// hash the same. It does because the World IR and `meta_mapping` were hashed as
/// `serde_json::Value::to_string` (sorted keys), which reading them back
/// reproduces; the check here makes a drift an error on this side rather than a
/// refusal on the fleet's.
///
/// # Errors
/// [`PackError`]: a database error, no such pack, or a stored pack that no longer
/// reads or reproduces its hash.
pub async fn pack_for(
    pool: &sqlx::PgPool,
    hash: &str,
) -> Result<probe_world::WorldPack, PackError> {
    let row: Option<(Value, Value, Option<Value>)> = sqlx::query_as(
        "SELECT manifest, world_ir, meta_mapping FROM world_packs WHERE world_pack_hash = $1",
    )
    .bind(hash)
    .fetch_optional(pool)
    .await
    .map_err(|source| PackError::Database {
        hash: hash.to_owned(),
        source,
    })?;
    let Some((manifest, world_ir, meta_mapping)) = row else {
        return Err(PackError::Missing {
            hash: hash.to_owned(),
        });
    };
    let pack = probe_world::WorldPack {
        manifest: serde_json::from_value(manifest).map_err(|source| PackError::Unreadable {
            hash: hash.to_owned(),
            source,
        })?,
        world_ir_json: world_ir.to_string(),
        meta_mapping_json: meta_mapping.map(|m| m.to_string()),
    };
    let rebuilt = pack.compute_hash().0;
    if rebuilt != hash {
        return Err(PackError::HashMismatch {
            hash: hash.to_owned(),
            rebuilt,
        });
    }
    Ok(pack)
}

/// Why [`pack_for`] could not give back a pack.
///
/// A database error says nothing about the pack; the other three say the stored
/// record cannot be run as recorded.
#[derive(Debug, thiserror::Error)]
pub enum PackError {
    #[error("could not read world pack {hash}: {source}")]
    Database { hash: String, source: sqlx::Error },
    #[error("no world pack {hash}")]
    Missing { hash: String },
    #[error("world pack {hash} has an unreadable manifest: {source}")]
    Unreadable {
        hash: String,
        source: serde_json::Error,
    },
    #[error("world pack {hash} no longer reproduces its hash (rebuilt {rebuilt})")]
    HashMismatch { hash: String, rebuilt: String },
}
