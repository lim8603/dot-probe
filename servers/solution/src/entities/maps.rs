//! `maps` — 배경(Map) 마스터: CAD/도면/BIM 원본 + 파생 타일 + CRS
//! (`data_model.md` §2.2, ADR-020 배경 애그리거트).
//!
//! 명명은 ADR-024 를 따른다: UI 라벨 = "배경", 도메인·코드·API = `Map`/`maps`,
//! "레이아웃"은 솔루션의 합성(배경 핀 + 오버레이)에만 쓴다.
//!
//! `version` is an optimistic-lock counter managed server-side: it starts at 1
//! and is incremented on each update. World Pack generation (TASK-018) consumes
//! maps but is out of scope here.

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::prelude::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::AuthUser;
use crate::error::{ApiError, ApiResult};
use crate::page::{
    ExactKind, ListSpec, PageParams, Paged, expected_version, fetch_page, json_with_version_etag,
    stale_or_missing,
};

// `maps_rows` (0069) = `maps` + `solution_count`; writes still go to `maps`.
const SPEC: ListSpec = ListSpec {
    table: "maps_rows",
    sortable: &[
        "name",
        "version",
        "solution_count",
        "created_at",
        "updated_at",
    ],
    filter_exact: &[
        ("cad_source_type", ExactKind::Text),
        ("organization_id", ExactKind::Uuid),
    ],
    filter_like: &["name"],
};

#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct Map {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub cad_source_type: Option<String>,
    pub cad_source_filename: Option<String>,
    pub created_by: Option<Uuid>,
    /// Organization label (ADR-030) — a filter aid, not an access boundary.
    pub organization_id: Option<Uuid>,
    /// Solutions pinning this background (any lifecycle). Non-zero means the
    /// delete is refused (409) — the list shows the reason before the click.
    pub solution_count: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub version: i32,
}

async fn fetch(state: &AppState, id: Uuid) -> ApiResult<Option<Map>> {
    Ok(
        sqlx::query_as::<_, Map>("SELECT * FROM maps_rows WHERE id = $1")
            .bind(id)
            .fetch_optional(&state.pool)
            .await?,
    )
}

/// `created_by` is deliberately absent: it derives from the caller's token on
/// create and is never writable afterwards (#097 B2 — a body-supplied value
/// allowed actor forgery and forced the client to echo it back on every save).
#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertMap {
    pub name: String,
    pub description: Option<String>,
    pub cad_source_type: Option<String>,
    pub cad_source_filename: Option<String>,
    /// Organization label; `null` clears it.
    pub organization_id: Option<Uuid>,
}

/// `/maps` CRUD routes.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/maps", get(list).post(create))
        .route("/maps/{id}", get(get_one).put(update).delete(delete))
}

async fn list(
    State(state): State<AppState>,
    Query(raw): Query<HashMap<String, String>>,
) -> ApiResult<Json<Paged<Map>>> {
    let params = PageParams::from_query(&raw)?;
    Ok(Json(fetch_page(&state.pool, &SPEC, &params, None).await?))
}

async fn get_one(State(state): State<AppState>, Path(id): Path<Uuid>) -> ApiResult<Response> {
    let row = fetch(&state, id).await?.ok_or(ApiError::NotFound)?;
    // Maps carry a `version` optimistic-lock counter — derive the ETag from it
    // (exact, monotonic) instead of the updated_at timestamp.
    Ok(json_with_version_etag(row.version, row))
}

async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<UpsertMap>,
) -> ApiResult<(StatusCode, Json<Map>)> {
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO maps
            (name, description, cad_source_type, cad_source_filename, created_by,
             organization_id)
         VALUES ($1, $2, $3, $4, $5, $6)
         RETURNING id",
    )
    .bind(&body.name)
    .bind(&body.description)
    .bind(&body.cad_source_type)
    .bind(&body.cad_source_filename)
    .bind(user.user_id)
    .bind(body.organization_id)
    .fetch_one(&state.pool)
    .await?;
    let row = fetch(&state, id).await?.ok_or(ApiError::NotFound)?;
    Ok((StatusCode::CREATED, Json(row)))
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(body): Json<UpsertMap>,
) -> ApiResult<Response> {
    let expected = expected_version(&headers)?;
    // `created_by` is untouched on update — creation provenance, not a
    // mutable attribute (#097 B2, same idiom as the WI zone_binding fix).
    let updated: Option<Uuid> = sqlx::query_scalar(
        "UPDATE maps SET
            name = $2, description = $3, cad_source_type = $4,
            cad_source_filename = $5, organization_id = $7,
            version = version + 1, updated_at = now()
         WHERE id = $1 AND ($6::integer IS NULL OR version = $6)
         RETURNING id",
    )
    .bind(id)
    .bind(&body.name)
    .bind(&body.description)
    .bind(&body.cad_source_type)
    .bind(&body.cad_source_filename)
    .bind(expected)
    .bind(body.organization_id)
    .fetch_optional(&state.pool)
    .await?;
    if updated.is_none() {
        return Err(stale_or_missing(&state.pool, SPEC.table, id).await);
    }
    let row = fetch(&state, id).await?.ok_or(ApiError::NotFound)?;
    Ok(json_with_version_etag(row.version, row))
}

async fn delete(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> ApiResult<StatusCode> {
    let expected = expected_version(&headers)?;
    // A refused delete is a state conflict, not a payload problem: 0022 lets
    // the map's world packs cascade, but a solution pinning the map (or one of
    // its packs) blocks the whole delete via NO ACTION FKs — contract it as
    // 409 instead of the generic FK 422 (#102 Sage).
    let result = sqlx::query(
        "DELETE FROM maps
         WHERE id = $1 AND ($2::integer IS NULL OR version = $2)",
    )
    .bind(id)
    .bind(expected)
    .execute(&state.pool)
    .await
    .map_err(|err| match &err {
        sqlx::Error::Database(db) if db.code().as_deref() == Some("23503") => ApiError::Conflict(
            "map is still referenced — a solution pins it or one of its world packs; \
                 delete those solutions first"
                .to_owned(),
        ),
        _ => ApiError::from(err),
    })?;
    if result.rows_affected() == 0 {
        return Err(stale_or_missing(&state.pool, SPEC.table, id).await);
    }
    // The version assets go after the rows (TASK-188 S1). Every version of
    // this background lives under `<storage_root>/maps/<map_id>/<hash>`
    // (`map_versions::version_dir`) and the rows just cascaded, so the whole
    // folder is unreferenced — the single-version delete reclaims one hash
    // directory, this reclaims the parent. A leftover folder is reclaimable
    // and not worth failing a delete that already happened, so it is a warning.
    let folder = state.maps.storage_root.join("maps").join(id.to_string());
    if let Err(err) = tokio::fs::remove_dir_all(&folder).await
        && err.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!(path = %folder.display(), %err, "could not reclaim the background's version assets");
    }
    Ok(StatusCode::NO_CONTENT)
}
