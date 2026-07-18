//! `world_packs` — World Pack generation pipeline (`data_model.md` §2.3,
//! TASK-018, S-SOL-REF-01).
//!
//! A World Pack is the single source of truth a simulation and a live site both
//! reference. The pipeline takes a map's (배경, ADR-024) world IR, validates it, assembles a
//! `manifest + world.ir + meta_mapping` pack, and computes the reproducible
//! content hash — all via the shared [`probe_world`] crate so every server in
//! the system derives the *same* hash for the same content.
//!
//! World Packs are immutable (BR-SOL-07): editing the IR yields a new hash and a
//! new row; the same content yields the same hash, so re-generating it conflicts
//! (409) rather than creating a duplicate. There is deliberately no update or
//! delete route.

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use probe_world::{WorldModel, WorldPack, WorldPackManifest};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::prelude::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::app::AppState;
use crate::error::{ApiError, ApiResult};
use crate::page::{ExactKind, ListSpec, PageParams, Paged, fetch_page};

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

#[derive(Debug, Deserialize, ToSchema)]
pub struct GenerateWorldPack {
    /// The world IR (a `probe_world::WorldModel` shape).
    pub world_ir: Value,
    /// Optional `meta_mapping.json` content.
    #[serde(default)]
    pub meta_mapping: Option<Value>,
    /// Pack format version recorded in the manifest (defaults to `1.0`).
    pub version: Option<String>,
    pub description: Option<String>,
}

/// `/world-packs` + nested `/maps/{id}/world-packs` routes (ADR-024).
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/world-packs", get(list_all))
        .route("/world-packs/{id}", get(get_one))
        .route(
            "/maps/{map_id}/world-packs",
            get(list_for_map).post(generate),
        )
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

/// Generate a World Pack from a map's world IR (S-SOL-REF-01). Validates the
/// IR, computes the reproducible content hash, and stores the immutable pack.
async fn generate(
    State(state): State<AppState>,
    Path(map_id): Path<Uuid>,
    Json(body): Json<GenerateWorldPack>,
) -> ApiResult<(StatusCode, Json<WorldPackRow>)> {
    // The map must exist (the FK would also reject, but 404 is clearer).
    let map_exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM maps WHERE id = $1)")
        .bind(map_id)
        .fetch_one(&state.pool)
        .await?;
    if !map_exists {
        return Err(ApiError::NotFound);
    }

    // Canonicalize (serde_json objects are sorted-key BTreeMaps, so `to_string`
    // is a stable form) and validate the IR via the shared world model.
    let world_ir_json = canonical_json(&body.world_ir);
    WorldModel::from_json(&world_ir_json)
        .map_err(|e| ApiError::Validation(format!("invalid world IR: {e}")))?;
    let meta_mapping_json = body.meta_mapping.as_ref().map(canonical_json);

    // Assemble the pack and compute the reproducible content hash. `created_at`
    // is left empty on purpose: the hash keys on content, not wall-clock time
    // (the DB `created_at` column records the actual generation time).
    // `WorldPackManifest.layout_id` keeps its name on purpose: it belongs to the
    // shared `probe_world` crate and is hashed into the pack, so renaming it
    // would invalidate every existing pack hash. ADR-024 scopes the rename to
    // the Solution server and leaves the World BC vocabulary alone.
    let manifest = WorldPackManifest {
        version: body.version.clone().unwrap_or_else(|| "1.0".to_owned()),
        layout_id: map_id.to_string(),
        created_at: String::new(),
        description: body.description.clone(),
    };
    let manifest_value = serde_json::to_value(&manifest)
        .map_err(|e| ApiError::Internal(format!("manifest serialization: {e}")))?;
    let pack = WorldPack {
        manifest,
        world_ir_json,
        meta_mapping_json,
    };
    let hash = pack.compute_hash().0;

    // Immutable insert: identical content -> identical hash -> 409 (BR-SOL-07).
    let row = sqlx::query_as::<_, WorldPackRow>(
        "INSERT INTO world_packs (map_id, world_pack_hash, manifest, world_ir, meta_mapping)
         VALUES ($1, $2, $3, $4, $5)
         RETURNING *",
    )
    .bind(map_id)
    .bind(&hash)
    .bind(&manifest_value)
    .bind(&body.world_ir)
    .bind(&body.meta_mapping)
    .fetch_one(&state.pool)
    .await?;

    Ok((StatusCode::CREATED, Json(row)))
}

/// Canonical JSON string for hashing. `serde_json::Value` objects are backed by
/// sorted-key `BTreeMap`s, so `to_string` collapses whitespace and key-order
/// differences into one reproducible form.
fn canonical_json(value: &Value) -> String {
    value.to_string()
}
