//! `map_versions` — background import + publish pipeline (ADR-028, TASK-059B).
//!
//! A background (`maps` row, ADR-024) is a *lineage header*; what a solution
//! actually pins is a **published version**: source drawing + layer semantics +
//! CRS + derived extent + rendered tile pyramid, addressed by content hash
//! (`domain_model` §3.7 `MapVersion`, ADR-020 축 5). Published versions are
//! immutable — a re-import or a CRS change publishes v(n+1).
//!
//! Two steps, matching the import wizard:
//!
//! 1. `POST /map-imports` stages an upload and answers with its layer
//!    inventory, so the operator can classify layers and set the CRS against
//!    real values instead of guessing.
//! 2. `POST /maps/{id}/versions` re-parses the staged file, applies the chosen
//!    mapping/CRS, rasterizes the pyramid and publishes.
//!
//! Two source formats (D2, #108): a **DXF** drawing, or a **PNG** raster for
//! sites whose plan only exists as an image. The raster path differs in exactly
//! two places — it has no layers to classify, and its scale comes from the
//! operator rather than a file header — and shares everything else, including
//! the derived extent, the content hash and the tile pyramid. PDF stays out:
//! rasterizing it would mean shipping a native library with the server.
//!
//! Step 2 deliberately **re-parses rather than trusting step 1's output**: the
//! server is the sole producer of the content hash (ADR-028 축 A), so no part of
//! the hashed input may arrive from the client except the mapping and CRS it
//! actually chose.
//!
//! Publishing is **half synchronous by design** (ADR-028 §7, #108). Parsing,
//! layer resolution, extent derivation, the content hash and the duplicate
//! check all happen inside the request, so bad input still answers `404` /
//! `422` / `409` instead of leaking those meanings into a job that the client
//! would have to poll to discover. Only the expensive half — rasterizing the
//! pyramid and writing the assets — runs in the background against a
//! `map_version_jobs` row, which the wizard polls for server-reported stages.

use std::collections::{HashMap, HashSet};
use std::path::{Path as FsPath, PathBuf};
use std::sync::LazyLock;

use axum::body::Body;
use axum::extract::multipart::MultipartError;
use axum::extract::{DefaultBodyLimit, Multipart, Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::prelude::FromRow;
use sqlx::types::Json as SqlxJson;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::AuthUser;
use crate::cad::parse::{CadError, DxfDocument, parse_dxf};
use crate::cad::raster::{RasterImage, decode_png, is_png};
use crate::cad::tiles::{
    PlacedSegment, TILE_SIZE, raster_max_zoom, render_pyramid, render_raster_pyramid,
    target_max_zoom,
};
use crate::cad::{CrsParams, Extent, LayerSemantic};
use crate::error::{ApiError, ApiResult};
use crate::page::{ExactKind, ListSpec, PageParams, Paged, fetch_page};

const SPEC: ListSpec = ListSpec {
    table: "map_versions",
    sortable: &["version_no", "created_at"],
    filter_exact: &[("content_hash", ExactKind::Text)],
    filter_like: &["source_filename"],
};

/// Upper bound on an uploaded drawing (64 MiB). Large enough for a plant-scale
/// DXF, small enough that a stray upload cannot exhaust the staging disk.
const MAX_UPLOAD_BYTES: usize = 64 * 1024 * 1024;

/// Vector source format — a CAD drawing with classifiable layers.
const SOURCE_FORMAT_DXF: &str = "DXF";

/// Raster background source (D2, #108). PDF stays out — Rust has no native
/// rasterizer for it, so it would mean shipping a native library with the
/// server, which is a deployment decision rather than an import feature.
const SOURCE_FORMAT_PNG: &str = "PNG";

/// Rejection for re-publishing an identical drawing + mapping + CRS into the
/// same lineage. Shared by the synchronous pre-check and the unique-index race
/// path so the operator reads the same sentence either way.
const DUPLICATE_PUBLISH: &str = "this background already has a version published from that exact \
                                 drawing, layer mapping and CRS";

/// A 256×256 fully transparent PNG, served for tiles the sparse pyramid never
/// rendered. ADR-028 §4: a missing tile is *empty space*, not an error — a 404
/// would make the client's console (and the `OpenLayers` error path) treat
/// blank floor as a failure.
static EMPTY_TILE_PNG: LazyLock<Vec<u8>> = LazyLock::new(|| {
    tiny_skia::Pixmap::new(TILE_SIZE, TILE_SIZE)
        .and_then(|pixmap| pixmap.encode_png().ok())
        .unwrap_or_default()
});

/// A published background version.
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct MapVersion {
    pub id: Uuid,
    pub map_id: Uuid,
    /// Lineage number shown to operators (`v4 @a1b2c3d4`). Distinct from
    /// `maps.version`, which is the catalog row's optimistic-lock counter.
    pub version_no: i32,
    pub content_hash: String,
    pub source_format: String,
    pub source_filename: String,
    pub source_size_bytes: i64,
    pub storage_path: String,
    #[schema(value_type = Vec<LayerMapping>)]
    pub layer_mapping: SqlxJson<Vec<LayerMapping>>,
    #[schema(value_type = CrsParams)]
    pub crs: SqlxJson<CrsParams>,
    #[schema(value_type = Extent)]
    pub extent: SqlxJson<Extent>,
    pub tile_min_zoom: i32,
    /// Deepest level actually rendered. The client truncates its tile source at
    /// this level and over-zooms it, instead of requesting levels that were
    /// never produced.
    pub tile_max_zoom: i32,
    pub tile_count: i32,
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
}

/// One layer's classification, as stored on the published version.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct LayerMapping {
    pub layer: String,
    pub semantic: LayerSemantic,
    pub entity_count: u32,
}

/// Layer inventory answered by the staging step.
#[derive(Debug, Serialize, ToSchema)]
pub struct ImportAnalysis {
    /// Handle for the staged upload; hand it back to publish.
    pub import_id: Uuid,
    pub source_filename: String,
    pub source_format: String,
    pub source_size_bytes: i64,
    /// Metre factor implied by the drawing header, when it declares one.
    pub detected_unit_scale: Option<f64>,
    pub layers: Vec<AnalyzedLayer>,
    /// Drawing bounds in source units — lets the wizard preview the resulting
    /// extent while the operator is still adjusting the scale.
    pub source_bounds: Extent,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AnalyzedLayer {
    pub name: String,
    pub entity_count: u32,
    /// `#RRGGBB` swatch so the operator can tell layers apart at a glance.
    pub color: String,
    /// What this layer becomes unless the operator says otherwise.
    pub suggested_semantic: LayerSemantic,
}

/// Publish request: which staged upload, how its layers map, and the CRS.
#[derive(Debug, Deserialize, ToSchema)]
pub struct PublishMapVersion {
    pub import_id: Uuid,
    /// Original upload name, echoed back from the staging response. Metadata
    /// only — it is sanitized to a bare file name before storage.
    pub source_filename: Option<String>,
    /// Layers the operator classified. Layers left out default to
    /// [`LayerSemantic::default_for_unmapped`].
    #[serde(default)]
    pub layer_mapping: Vec<LayerAssignment>,
    pub crs: CrsParams,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct LayerAssignment {
    pub layer: String,
    pub semantic: LayerSemantic,
}

/// A background publish in flight (ADR-028 §7).
///
/// The wizard polls this instead of holding a request open for the length of a
/// pyramid render. `status` is the server's own stage — the client displays it
/// rather than estimating progress from elapsed time.
#[derive(Debug, Serialize, FromRow, ToSchema)]
pub struct MapVersionJob {
    pub id: Uuid,
    pub map_id: Uuid,
    pub import_id: Uuid,
    /// `rendering` → `storing` → `completed`, or `failed`.
    pub status: String,
    pub source_filename: String,
    /// Decided synchronously, before the job was queued.
    pub content_hash: String,
    /// Set once the job completes.
    pub map_version_id: Option<Uuid>,
    /// Failure reason, shown verbatim by the wizard.
    pub error: Option<String>,
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Job stages. Kept as `&str` constants rather than an enum because the value
/// crosses the database and the wire, and the set is closed by the schema
/// comment on `map_version_jobs.status`.
const JOB_RENDERING: &str = "rendering";
const JOB_STORING: &str = "storing";
const JOB_COMPLETED: &str = "completed";
const JOB_FAILED: &str = "failed";

/// How long a staged upload survives without being published.
///
/// Staging is a wizard scratch area: the operator uploads, classifies layers,
/// and publishes within one sitting. Anything older than this was abandoned
/// (closed tab, failed publish never retried), and nothing references it — the
/// publish request carries the only handle.
const STAGING_TTL: std::time::Duration = std::time::Duration::from_hours(24);

/// `/map-imports` + `/maps/{map_id}/versions` routes.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/map-imports", post(stage_import))
        .route("/map-imports/{import_id}/preview", get(get_import_preview))
        .route(
            "/maps/{map_id}/versions",
            get(list_for_map).post(publish_version),
        )
        .route("/maps/{map_id}/version-jobs/{job_id}", get(get_job))
        .route(
            "/maps/{map_id}/versions/{version_id}",
            get(get_one).delete(delete_version),
        )
        .route(
            "/maps/{map_id}/versions/{version_id}/tiles/{z}/{x}/{y}",
            get(get_tile),
        )
        .layer(DefaultBodyLimit::max(MAX_UPLOAD_BYTES))
}

/// Stage an uploaded drawing and report its layer inventory.
///
/// The file is written under the staging root and parsed once; nothing is
/// persisted to the database, so an abandoned wizard leaves no rows.
async fn stage_import(
    State(state): State<AppState>,
    mut multipart: Multipart,
) -> ApiResult<(StatusCode, Json<ImportAnalysis>)> {
    let mut filename: Option<String> = None;
    let mut bytes: Option<Vec<u8>> = None;

    while let Some(field) = multipart.next_field().await.map_err(bad_multipart)? {
        if field.name() == Some("file") {
            filename = field.file_name().map(str::to_owned);
            bytes = Some(field.bytes().await.map_err(bad_multipart)?.to_vec());
        }
    }

    let bytes = bytes.ok_or_else(|| ApiError::BadRequest("missing file field".to_owned()))?;
    let filename = sanitize_filename(filename.as_deref().unwrap_or("drawing.dxf"));

    // Format follows the bytes, not the extension (D2). A raster has no layers
    // and no declared unit, so the wizard gets an empty inventory and no
    // suggested scale — which is exactly what tells it to skip its mapping step
    // and ask the operator for metres per pixel.
    let analysis_source = if is_png(&bytes) {
        let image = decode_png(&bytes).map_err(|err| ApiError::Validation(err.to_string()))?;
        (SOURCE_FORMAT_PNG, None, Vec::new(), image.source_bounds())
    } else {
        let document = parse_dxf(&bytes).map_err(|err| cad_error(&err))?;
        let layers = document
            .layers
            .iter()
            .map(|layer| AnalyzedLayer {
                name: layer.name.clone(),
                entity_count: layer.entity_count,
                color: layer.color.clone(),
                suggested_semantic: LayerSemantic::default_for_unmapped(),
            })
            .collect();
        let bounds = source_bounds(&document);
        (
            SOURCE_FORMAT_DXF,
            document.detected_unit_scale,
            layers,
            bounds,
        )
    };
    let (source_format, detected_unit_scale, layers, source_bounds) = analysis_source;

    let import_id = Uuid::new_v4();
    let staged = staging_path(&state, import_id);
    write_file(&staged, &bytes).await?;

    let analysis = ImportAnalysis {
        import_id,
        source_filename: filename,
        source_format: source_format.to_owned(),
        source_size_bytes: i64::try_from(bytes.len()).unwrap_or(i64::MAX),
        detected_unit_scale,
        layers,
        source_bounds,
    };
    Ok((StatusCode::CREATED, Json(analysis)))
}

/// Render the staged source as a single overview image for the wizard.
///
/// It is the z0 tile of the same rasterizer the publish uses, so what the
/// operator sees while deciding is the real drawing rather than a placeholder.
/// Layer semantics are not applied — the mapping is still being decided, so
/// every layer is drawn as reference linework.
async fn get_import_preview(
    State(state): State<AppState>,
    Path(import_id): Path<Uuid>,
) -> ApiResult<Response> {
    let staged = staging_path(&state, import_id);
    let source = tokio::fs::read(&staged)
        .await
        .map_err(|_| ApiError::NotFound)?;

    // A raster previews as itself: the image scaled into one tile, through the
    // same renderer the publish uses.
    if is_png(&source) {
        let image = decode_png(&source).map_err(|err| ApiError::Validation(err.to_string()))?;
        let extent = image.source_bounds();
        let png = tokio::task::spawn_blocking(move || {
            render_raster_pyramid(&image.pixmap, &extent, 0)
                .tiles
                .into_iter()
                .next()
                .map_or_else(|| EMPTY_TILE_PNG.clone(), |tile| tile.png)
        })
        .await
        .map_err(|e| ApiError::Internal(format!("preview rendering failed: {e}")))?;
        return Response::builder()
            .header(header::CONTENT_TYPE, "image/png")
            .body(Body::from(png))
            .map_err(|e| ApiError::Internal(format!("preview response: {e}")));
    }

    let document = parse_dxf(&source).map_err(|err| cad_error(&err))?;
    let identity = CrsParams {
        unit_scale: 1.0,
        origin_x: 0.0,
        origin_y: 0.0,
        y_axis_down: false,
    };
    let all: Vec<LayerSemantic> = document
        .layers
        .iter()
        .map(|_| LayerSemantic::Drawing)
        .collect();
    let extent = document
        .extent_for(&all, &identity)
        .ok_or(ApiError::NotFound)?
        .padded_to_min_span(1.0);
    let placed: Vec<PlacedSegment> = document
        .segments
        .iter()
        .map(|segment| PlacedSegment {
            semantic: LayerSemantic::Drawing,
            x1: segment.x1,
            y1: segment.y1,
            x2: segment.x2,
            y2: segment.y2,
        })
        .collect();
    let pyramid = tokio::task::spawn_blocking(move || render_pyramid(&placed, &extent, 0))
        .await
        .map_err(|e| ApiError::Internal(format!("preview rendering failed: {e}")))?;
    let png = pyramid
        .tiles
        .into_iter()
        .next()
        .map_or_else(|| EMPTY_TILE_PNG.clone(), |tile| tile.png);
    Response::builder()
        .header(header::CONTENT_TYPE, "image/png")
        .body(Body::from(png))
        .map_err(|e| ApiError::Internal(format!("preview response: {e}")))
}

/// Accept a publish: validate everything decidable now, then hand the render
/// off to a background job (ADR-028 §7).
///
/// Everything that can answer with a status code — the background exists, the
/// CRS is sane, the staged file is still there, the drawing parses, the layer
/// mapping resolves, the result is not a duplicate — happens here. What is left
/// for the job is rasterizing and writing, the part that actually takes time.
async fn publish_version(
    State(state): State<AppState>,
    Path(map_id): Path<Uuid>,
    user: AuthUser,
    Json(body): Json<PublishMapVersion>,
) -> ApiResult<(StatusCode, Json<MapVersionJob>)> {
    let map_exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM maps WHERE id = $1)")
        .bind(map_id)
        .fetch_one(&state.pool)
        .await?;
    if !map_exists {
        return Err(ApiError::NotFound);
    }

    body.crs.validate().map_err(ApiError::Validation)?;

    let staged = staging_path(&state, body.import_id);
    let source = tokio::fs::read(&staged).await.map_err(|_| {
        ApiError::Validation(
            "staged import not found — upload the drawing again (staging is not durable)"
                .to_owned(),
        )
    })?;

    let prepared = prepare(&source, &body)?;

    // Answer the duplicate synchronously. The unique index is still the
    // authority — it catches two publishes racing — but a caller that simply
    // re-submits the same drawing deserves a 409 now, not a job it has to poll
    // to find out it never had a chance.
    let duplicate: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM map_versions WHERE map_id = $1 AND content_hash = $2)",
    )
    .bind(map_id)
    .bind(&prepared.content_hash)
    .fetch_one(&state.pool)
    .await?;
    if duplicate {
        return Err(ApiError::Conflict(DUPLICATE_PUBLISH.to_owned()));
    }

    let source_filename =
        sanitize_filename(body.source_filename.as_deref().unwrap_or("drawing.dxf"));
    let job = sqlx::query_as::<_, MapVersionJob>(
        "INSERT INTO map_version_jobs
            (map_id, import_id, status, source_filename, content_hash, created_by)
         VALUES ($1, $2, $3, $4, $5, $6)
         RETURNING *",
    )
    .bind(map_id)
    .bind(body.import_id)
    .bind(JOB_RENDERING)
    .bind(&source_filename)
    .bind(&prepared.content_hash)
    .bind(user.user_id)
    .fetch_one(&state.pool)
    .await?;

    let task = PublishTask {
        state: state.clone(),
        job_id: job.id,
        map_id,
        staged,
        source,
        source_filename,
        crs: body.crs,
        prepared,
        created_by: Some(user.user_id),
    };
    tokio::spawn(async move {
        let job_id = task.job_id;
        let pool = task.state.pool.clone();
        if let Err(message) = run_publish(task).await {
            // A failed publish leaves staging in place on purpose, so the
            // operator can retry the same upload with a different mapping.
            tracing::warn!(%job_id, message, "background publish failed");
            let _ = sqlx::query(
                "UPDATE map_version_jobs SET status = $2, error = $3, updated_at = now()
                 WHERE id = $1",
            )
            .bind(job_id)
            .bind(JOB_FAILED)
            .bind(&message)
            .execute(&pool)
            .await;
        }
    });

    Ok((StatusCode::ACCEPTED, Json(job)))
}

/// Everything the background half of a publish needs, moved into the task.
struct PublishTask {
    state: AppState,
    job_id: Uuid,
    map_id: Uuid,
    staged: PathBuf,
    source: Vec<u8>,
    source_filename: String,
    crs: CrsParams,
    prepared: Prepared,
    created_by: Option<Uuid>,
}

/// Rasterize the pyramid, write the assets, and record the published version.
///
/// Returns the failure message to store on the job — there is no caller left to
/// answer, so a failure has to land somewhere the wizard can read it.
async fn run_publish(task: PublishTask) -> Result<(), String> {
    let PublishTask {
        state,
        job_id,
        map_id,
        staged,
        source,
        source_filename,
        crs,
        prepared,
        created_by,
    } = task;
    let Prepared {
        extent,
        geometry,
        layer_mapping,
        content_hash,
    } = prepared;
    let source_format = geometry.source_format();

    // CPU-bound rasterization: keep it off the async worker so a large drawing
    // cannot stall unrelated requests on the same thread.
    let pyramid = tokio::task::spawn_blocking(move || match geometry {
        Geometry::Vector(placed) => render_pyramid(&placed, &extent, target_max_zoom(&extent)),
        Geometry::Raster(image) => {
            let depth = raster_max_zoom(&extent, image.width(), image.height());
            render_raster_pyramid(&image.pixmap, &extent, depth)
        }
    })
    .await
    .map_err(|e| format!("tile rendering failed: {e}"))?;

    set_job_status(&state, job_id, JOB_STORING).await;

    let version_dir = version_dir(&state, map_id, &content_hash);
    write_assets(&version_dir, source_format, &source, &pyramid).await?;

    let version_no: i32 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(version_no), 0) + 1 FROM map_versions WHERE map_id = $1",
    )
    .bind(map_id)
    .fetch_one(&state.pool)
    .await
    .map_err(|e| format!("cannot allocate the next version number: {e}"))?;

    let row = sqlx::query_as::<_, MapVersion>(
        "INSERT INTO map_versions
            (map_id, version_no, content_hash, source_format, source_filename,
             source_size_bytes, storage_path, layer_mapping, crs, extent,
             tile_min_zoom, tile_max_zoom, tile_count, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)
         RETURNING *",
    )
    .bind(map_id)
    .bind(version_no)
    .bind(&content_hash)
    .bind(source_format)
    .bind(&source_filename)
    .bind(i64::try_from(source.len()).unwrap_or(i64::MAX))
    .bind(version_dir.to_string_lossy().as_ref())
    .bind(SqlxJson(&layer_mapping))
    .bind(SqlxJson(crs))
    .bind(SqlxJson(extent))
    .bind(0_i32)
    .bind(i32::try_from(pyramid.max_zoom).unwrap_or(0))
    .bind(i32::try_from(pyramid.tiles.len()).unwrap_or(i32::MAX))
    .bind(created_by)
    .fetch_one(&state.pool)
    .await
    .map_err(|err| match &err {
        sqlx::Error::Database(db) if db.code().as_deref() == Some("23505") => {
            DUPLICATE_PUBLISH.to_owned()
        }
        _ => format!("cannot record the published version: {err}"),
    })?;

    // The catalog row mirrors the newest publish so the background list shows
    // what it is made of. `version` bumps because the row genuinely changed.
    sqlx::query(
        "UPDATE maps SET cad_source_type = $2, cad_source_filename = $3,
                version = version + 1, updated_at = now()
         WHERE id = $1",
    )
    .bind(map_id)
    .bind(source_format)
    .bind(&row.source_filename)
    .execute(&state.pool)
    .await
    .map_err(|e| format!("cannot update the background catalog row: {e}"))?;

    sqlx::query(
        "UPDATE map_version_jobs SET status = $2, map_version_id = $3, updated_at = now()
         WHERE id = $1",
    )
    .bind(job_id)
    .bind(JOB_COMPLETED)
    .bind(row.id)
    .execute(&state.pool)
    .await
    .map_err(|e| format!("cannot close the publish job: {e}"))?;

    // Staging has served its purpose.
    let _ = tokio::fs::remove_file(&staged).await;
    Ok(())
}

/// Write a published version's assets: the source copy and every rendered tile.
async fn write_assets(
    version_dir: &FsPath,
    source_format: &str,
    source: &[u8],
    pyramid: &crate::cad::tiles::Pyramid,
) -> Result<(), String> {
    write_file(&version_dir.join(source_file_name(source_format)), source)
        .await
        .map_err(|e| format!("cannot write the source drawing: {e}"))?;
    for tile in &pyramid.tiles {
        let path = version_dir
            .join("tiles")
            .join(tile.z.to_string())
            .join(tile.x.to_string())
            .join(format!("{}.png", tile.y));
        write_file(&path, &tile.png)
            .await
            .map_err(|e| format!("cannot write tile z{}/{}/{}: {e}", tile.z, tile.x, tile.y))?;
    }
    Ok(())
}

async fn set_job_status(state: &AppState, job_id: Uuid, status: &str) {
    let _ =
        sqlx::query("UPDATE map_version_jobs SET status = $2, updated_at = now() WHERE id = $1")
            .bind(job_id)
            .bind(status)
            .execute(&state.pool)
            .await;
}

/// Poll a publish in flight.
async fn get_job(
    State(state): State<AppState>,
    Path((map_id, job_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<MapVersionJob>> {
    sqlx::query_as::<_, MapVersionJob>(
        "SELECT * FROM map_version_jobs WHERE id = $1 AND map_id = $2",
    )
    .bind(job_id)
    .bind(map_id)
    .fetch_optional(&state.pool)
    .await?
    .map(Json)
    .ok_or(ApiError::NotFound)
}

/// Delete a published version and reclaim its assets (ADR-028 §7).
///
/// The newest version of a background that solutions are built on is protected:
/// the editor floors a map with its latest published version, so deleting that
/// version silently swaps the CRS and extent underneath overlay coordinates
/// that were drawn against it.
async fn delete_version(
    State(state): State<AppState>,
    Path((map_id, version_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    let version = fetch(&state, map_id, version_id).await?;

    // A pinned version is what some solution's layout is drawn on (0045) —
    // deleting it would silently re-base that layout.
    let pinned: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM solutions WHERE map_version_id = $1)")
            .bind(version.id)
            .fetch_one(&state.pool)
            .await?;
    if pinned {
        return Err(ApiError::Conflict(
            "this background version is pinned by a solution — re-pin it first".to_owned(),
        ));
    }

    let latest: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM map_versions WHERE map_id = $1 ORDER BY version_no DESC LIMIT 1",
    )
    .bind(map_id)
    .fetch_optional(&state.pool)
    .await?;
    if latest == Some(version.id) {
        let referenced: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM solutions WHERE map_id = $1)")
                .bind(map_id)
                .fetch_one(&state.pool)
                .await?;
        if referenced {
            return Err(ApiError::Conflict(
                "this is the newest version of a background that solutions are built on — \
                 deleting it would move their layouts onto an older coordinate system"
                    .to_owned(),
            ));
        }
    }

    sqlx::query("DELETE FROM map_versions WHERE id = $1")
        .bind(version.id)
        .execute(&state.pool)
        .await?;

    // Assets go after the row: a leftover directory is reclaimable, but a row
    // pointing at deleted tiles is a background that renders blank.
    if let Err(err) = tokio::fs::remove_dir_all(&version.storage_path).await
        && err.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!(path = %version.storage_path, %err, "could not reclaim version assets");
    }

    Ok(StatusCode::NO_CONTENT)
}

/// Close out jobs that a restart orphaned (ADR-028 §7, single instance).
///
/// A job row only advances while the process that owns it is alive. After a
/// restart nothing will ever move a `rendering` / `storing` row again, and a
/// wizard polling one would wait forever — so a restart declares them failed.
///
/// # Errors
///
/// Returns an error if the update cannot be applied.
pub async fn fail_orphaned_jobs(pool: &sqlx::PgPool) -> anyhow::Result<u64> {
    let result = sqlx::query(
        "UPDATE map_version_jobs
            SET status = $1,
                error = 'the server restarted while this background was being published — publish it again',
                updated_at = now()
          WHERE status IN ($2, $3)",
    )
    .bind(JOB_FAILED)
    .bind(JOB_RENDERING)
    .bind(JOB_STORING)
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}

/// Remove staged uploads older than [`STAGING_TTL`] (ADR-028 §7).
///
/// Staging is only reachable through the `import_id` a publish request carries,
/// so once the wizard is gone the file is unreferenced. Publishing used to
/// delete it at the end of the request; with the render moved into a job that
/// implicit lifetime no longer holds, which is what makes the sweep a rule
/// rather than a nicety.
///
/// Returns how many files it reclaimed. A storage root that does not exist yet
/// simply has nothing to sweep.
pub async fn sweep_staging(config: &crate::config::MapConfig) -> u64 {
    let dir = config.storage_root.join("staging");
    let Ok(mut entries) = tokio::fs::read_dir(&dir).await else {
        return 0;
    };
    let mut removed = 0;
    while let Ok(Some(entry)) = entries.next_entry().await {
        let expired = entry.metadata().await.ok().is_some_and(|meta| {
            meta.modified()
                .ok()
                .and_then(|modified| modified.elapsed().ok())
                .is_some_and(|age| age > STAGING_TTL)
        });
        if expired && tokio::fs::remove_file(entry.path()).await.is_ok() {
            removed += 1;
        }
    }
    if removed > 0 {
        tracing::info!(removed, "reclaimed abandoned background uploads");
    }
    removed
}

async fn list_for_map(
    State(state): State<AppState>,
    Path(map_id): Path<Uuid>,
    Query(raw): Query<HashMap<String, String>>,
) -> ApiResult<Json<Paged<MapVersion>>> {
    let params = PageParams::from_query(&raw)?;
    Ok(Json(
        fetch_page(&state.pool, &SPEC, &params, Some(("map_id", map_id))).await?,
    ))
}

async fn get_one(
    State(state): State<AppState>,
    Path((map_id, version_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<MapVersion>> {
    Ok(Json(fetch(&state, map_id, version_id).await?))
}

/// Serve one tile. Missing tiles are empty space, not errors (ADR-028 §4).
async fn get_tile(
    State(state): State<AppState>,
    Path((map_id, version_id, z, x, y)): Path<(Uuid, Uuid, u32, u32, u32)>,
) -> ApiResult<Response> {
    let version = fetch(&state, map_id, version_id).await?;
    let path = FsPath::new(&version.storage_path)
        .join("tiles")
        .join(z.to_string())
        .join(x.to_string())
        .join(format!("{y}.png"));
    let bytes = tokio::fs::read(&path)
        .await
        .unwrap_or_else(|_| EMPTY_TILE_PNG.clone());
    Response::builder()
        .header(header::CONTENT_TYPE, "image/png")
        // Published versions are immutable, so a tile can be cached forever.
        .header(header::CACHE_CONTROL, "public, max-age=31536000, immutable")
        .body(Body::from(bytes))
        .map_err(|e| ApiError::Internal(format!("tile response: {e}")))
}

async fn fetch(state: &AppState, map_id: Uuid, version_id: Uuid) -> ApiResult<MapVersion> {
    sqlx::query_as::<_, MapVersion>("SELECT * FROM map_versions WHERE id = $1 AND map_id = $2")
        .bind(version_id)
        .bind(map_id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or(ApiError::NotFound)
}

/// Everything the publish derives from the staged bytes before any I/O.
struct Prepared {
    extent: Extent,
    geometry: Geometry,
    layer_mapping: Vec<LayerMapping>,
    content_hash: String,
}

/// What the pyramid gets rasterized from — the one place the two source formats
/// actually differ (D2). Everything downstream (extent, hash, tiles, storage,
/// serving) is shared.
enum Geometry {
    /// Placed linework from a DXF.
    Vector(Vec<PlacedSegment>),
    /// A decoded raster stretched across the extent.
    Raster(RasterImage),
}

impl Geometry {
    const fn source_format(&self) -> &'static str {
        match self {
            Self::Vector(_) => SOURCE_FORMAT_DXF,
            Self::Raster(_) => SOURCE_FORMAT_PNG,
        }
    }
}

/// File name the published source copy is stored under.
const fn source_file_name(format: &str) -> &'static str {
    if matches!(format.as_bytes(), b"PNG") {
        "source.png"
    } else {
        "source.dxf"
    }
}

/// Derive the publishable form of a staged source: classify layers, apply the
/// CRS, place the geometry, and address the result by content hash.
///
/// Re-parses the source rather than trusting the staging response — everything
/// that feeds the content hash must be server-derived (ADR-028 축 A).
fn prepare(source: &[u8], body: &PublishMapVersion) -> ApiResult<Prepared> {
    if is_png(source) {
        return prepare_raster(source, body);
    }
    let document = parse_dxf(source).map_err(|err| cad_error(&err))?;
    let semantics = resolve_semantics(&document, &body.layer_mapping)?;

    let extent = document
        .extent_for(&semantics, &body.crs)
        .ok_or_else(|| {
            ApiError::Validation(
                "no geometry left after layer mapping — at least one layer must be structure or drawing"
                    .to_owned(),
            )
        })?
        // A purely linear drawing has zero span on one axis; without this the
        // tile grid would divide by zero.
        .padded_to_min_span(1.0);

    let placed = document
        .segments
        .iter()
        .filter_map(|segment| {
            let semantic = *semantics.get(segment.layer as usize)?;
            if !semantic.is_rendered() {
                return None;
            }
            let (x1, y1) = body.crs.apply(segment.x1, segment.y1);
            let (x2, y2) = body.crs.apply(segment.x2, segment.y2);
            Some(PlacedSegment {
                semantic,
                x1,
                y1,
                x2,
                y2,
            })
        })
        .collect();

    let layer_mapping: Vec<LayerMapping> = document
        .layers
        .iter()
        .zip(&semantics)
        .map(|(layer, semantic)| LayerMapping {
            layer: layer.name.clone(),
            semantic: *semantic,
            entity_count: layer.entity_count,
        })
        .collect();

    let content_hash = content_hash(source, &layer_mapping, &body.crs);
    Ok(Prepared {
        extent,
        geometry: Geometry::Vector(placed),
        layer_mapping,
        content_hash,
    })
}

/// The raster half of [`prepare`] (D2).
///
/// Shorter than the vector path for one reason: an image has nothing to
/// classify. The extent is the image corners through the CRS, and the CRS is
/// the only place the physical size of the picture is stated at all — so a
/// wrong `unit_scale` here is not a rendering detail, it is a site that is the
/// wrong size. That is why the wizard makes the operator type it.
fn prepare_raster(source: &[u8], body: &PublishMapVersion) -> ApiResult<Prepared> {
    if !body.layer_mapping.is_empty() {
        return Err(ApiError::Validation(
            "a raster background has no layers to classify — send an empty layer_mapping"
                .to_owned(),
        ));
    }
    let image = decode_png(source).map_err(|err| ApiError::Validation(err.to_string()))?;
    let extent = image.extent_for(&body.crs).padded_to_min_span(1.0);
    let layer_mapping = Vec::new();
    let content_hash = content_hash(source, &layer_mapping, &body.crs);
    Ok(Prepared {
        extent,
        geometry: Geometry::Raster(image),
        layer_mapping,
        content_hash,
    })
}

/// Align the operator's assignments to the parsed layer list.
///
/// Unknown layer names are rejected rather than ignored: silently dropping a
/// mapping would publish a background classified differently from what the
/// wizard showed.
fn resolve_semantics(
    document: &DxfDocument,
    assignments: &[LayerAssignment],
) -> ApiResult<Vec<LayerSemantic>> {
    let known: HashSet<&str> = document
        .layers
        .iter()
        .map(|layer| layer.name.as_str())
        .collect();
    let mut chosen: HashMap<&str, LayerSemantic> = HashMap::new();
    for assignment in assignments {
        if !known.contains(assignment.layer.as_str()) {
            return Err(ApiError::Validation(format!(
                "unknown layer '{}' in layer_mapping",
                assignment.layer
            )));
        }
        chosen.insert(assignment.layer.as_str(), assignment.semantic);
    }
    Ok(document
        .layers
        .iter()
        .map(|layer| {
            chosen
                .get(layer.name.as_str())
                .copied()
                .unwrap_or_else(LayerSemantic::default_for_unmapped)
        })
        .collect())
}

/// Content hash over everything that determines the rendered result: the source
/// bytes, the layer classification, and the CRS. Identical inputs therefore
/// collide on the per-lineage unique index instead of forking that lineage
/// (ADR-020 축 5) — while the *same* drawing may still start a different
/// background's lineage.
fn content_hash(source: &[u8], layer_mapping: &[LayerMapping], crs: &CrsParams) -> String {
    let mut hasher = Sha256::new();
    hasher.update(source);
    // Serde emits struct fields in declaration order and the mapping is already
    // in the parser's name order, so this string is reproducible.
    hasher.update(
        serde_json::to_string(layer_mapping)
            .unwrap_or_default()
            .as_bytes(),
    );
    hasher.update(serde_json::to_string(crs).unwrap_or_default().as_bytes());
    hex::encode(hasher.finalize())
}

/// Drawing bounds in source units (identity CRS) — wizard preview input.
fn source_bounds(document: &DxfDocument) -> Extent {
    let identity = CrsParams {
        unit_scale: 1.0,
        origin_x: 0.0,
        origin_y: 0.0,
        y_axis_down: false,
    };
    let all: Vec<LayerSemantic> = document
        .layers
        .iter()
        .map(|_| LayerSemantic::Drawing)
        .collect();
    document.extent_for(&all, &identity).unwrap_or(Extent {
        min_x: 0.0,
        min_y: 0.0,
        max_x: 0.0,
        max_y: 0.0,
    })
}

fn staging_path(state: &AppState, import_id: Uuid) -> PathBuf {
    state
        .maps
        .storage_root
        .join("staging")
        .join(format!("{import_id}.dxf"))
}

fn version_dir(state: &AppState, map_id: Uuid, content_hash: &str) -> PathBuf {
    state
        .maps
        .storage_root
        .join("maps")
        .join(map_id.to_string())
        .join(content_hash)
}

/// Keep only the file name component, so a crafted upload name cannot steer a
/// path. The value is metadata only, but it is displayed and stored.
///
/// Splits on both separators whatever the server runs on. `Path::file_name`
/// follows the *host's* rules, and the name came over HTTP from a client whose
/// platform we do not know — on Linux it would keep `C:\plans\site.dxf` whole.
fn sanitize_filename(raw: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or(raw);
    let cleaned: String = base.chars().filter(|c| *c != '\0').take(200).collect();
    // `.` and `..` name a directory, not a file, and are the two that matter if
    // this value is ever joined to a path.
    if cleaned.trim().is_empty() || matches!(cleaned.trim(), "." | "..") {
        "drawing.dxf".to_owned()
    } else {
        cleaned
    }
}

fn cad_error(err: &CadError) -> ApiError {
    ApiError::Validation(err.to_string())
}

// RATIONALE: used as a `map_err` argument, which must take the error by value.
#[allow(clippy::needless_pass_by_value)]
fn bad_multipart(err: MultipartError) -> ApiError {
    ApiError::BadRequest(format!("invalid multipart upload: {err}"))
}

async fn write_file(path: &FsPath, bytes: &[u8]) -> ApiResult<()> {
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|e| ApiError::Internal(format!("cannot create storage dir: {e}")))?;
    }
    tokio::fs::write(path, bytes)
        .await
        .map_err(|e| ApiError::Internal(format!("cannot write file: {e}")))
}

#[cfg(test)]
mod tests {
    use super::{
        LayerAssignment, LayerMapping, content_hash, resolve_semantics, sanitize_filename,
    };
    use crate::cad::parse::{DxfDocument, LayerInfo};
    use crate::cad::{CrsParams, LayerSemantic};
    use uuid::Uuid;

    fn document() -> DxfDocument {
        DxfDocument {
            layers: vec![
                LayerInfo {
                    name: "A-DOOR".to_owned(),
                    entity_count: 3,
                    color: "#ff0000".to_owned(),
                },
                LayerInfo {
                    name: "TEXT".to_owned(),
                    entity_count: 9,
                    color: "#9e9e9e".to_owned(),
                },
                LayerInfo {
                    name: "WALLS".to_owned(),
                    entity_count: 12,
                    color: "#00ff00".to_owned(),
                },
            ],
            segments: Vec::new(),
            detected_unit_scale: Some(0.001),
        }
    }

    fn crs() -> CrsParams {
        CrsParams {
            unit_scale: 0.001,
            origin_x: 0.0,
            origin_y: 0.0,
            y_axis_down: false,
        }
    }

    #[test]
    fn unmapped_layers_fall_back_to_drawing() {
        let semantics = resolve_semantics(
            &document(),
            &[LayerAssignment {
                layer: "WALLS".to_owned(),
                semantic: LayerSemantic::Structure,
            }],
        )
        .expect("known layer");
        assert_eq!(
            semantics,
            vec![
                LayerSemantic::Drawing,   // A-DOOR, unmapped
                LayerSemantic::Drawing,   // TEXT, unmapped
                LayerSemantic::Structure, // WALLS
            ]
        );
    }

    #[test]
    fn unknown_layer_names_are_rejected_not_ignored() {
        // Ignoring them would publish a background classified differently from
        // the table the operator confirmed.
        let result = resolve_semantics(
            &document(),
            &[LayerAssignment {
                layer: "NO-SUCH-LAYER".to_owned(),
                semantic: LayerSemantic::Excluded,
            }],
        );
        assert!(result.is_err());
    }

    #[test]
    fn content_hash_covers_mapping_and_crs_not_just_bytes() {
        let source = b"same drawing bytes";
        let walls_structure = vec![LayerMapping {
            layer: "WALLS".to_owned(),
            semantic: LayerSemantic::Structure,
            entity_count: 12,
        }];
        let walls_drawing = vec![LayerMapping {
            layer: "WALLS".to_owned(),
            semantic: LayerSemantic::Drawing,
            entity_count: 12,
        }];

        let base = content_hash(source, &walls_structure, &crs());
        assert_eq!(
            base,
            content_hash(source, &walls_structure, &crs()),
            "same inputs must hash identically"
        );
        assert_ne!(
            base,
            content_hash(source, &walls_drawing, &crs()),
            "reclassifying a layer changes the rendered background"
        );
        assert_ne!(
            base,
            content_hash(
                source,
                &walls_structure,
                &CrsParams {
                    unit_scale: 1.0,
                    ..crs()
                }
            ),
            "a different CRS is a different background"
        );
    }

    /// The name arrives over HTTP, so the separators in it are the *client's*,
    /// not the server's — every case here must hold on every platform we build
    /// for (the Windows one passed for weeks while Linux read it as one long
    /// file name).
    #[test]
    fn upload_names_cannot_carry_a_path() {
        assert_eq!(sanitize_filename("../../etc/passwd"), "passwd");
        assert_eq!(sanitize_filename(r"C:\plans\site.dxf"), "site.dxf");
        assert_eq!(sanitize_filename(r"..\..\windows\win.ini"), "win.ini");
        assert_eq!(sanitize_filename("/plans/site.dxf"), "site.dxf");
        assert_eq!(sanitize_filename("   "), "drawing.dxf");
        // A bare directory name would be a path if it were ever joined.
        assert_eq!(sanitize_filename(".."), "drawing.dxf");
        assert_eq!(sanitize_filename("plans/.."), "drawing.dxf");
    }

    /// The janitor's dangerous direction is deleting *too much*: a staged file
    /// belongs to a wizard that may be seconds away from publishing it, and the
    /// publish request carries the only handle to it. Sweeping a fresh upload
    /// would surface as "staged import not found" with nothing to explain it.
    #[tokio::test]
    async fn the_staging_sweep_leaves_fresh_uploads_alone() {
        let root = std::env::temp_dir().join(format!("probe-staging-sweep-{}", Uuid::new_v4()));
        let staging = root.join("staging");
        tokio::fs::create_dir_all(&staging).await.unwrap();
        let fresh = staging.join(format!("{}.dxf", Uuid::new_v4()));
        tokio::fs::write(&fresh, b"just uploaded").await.unwrap();

        let config = crate::config::MapConfig::for_tests(&root);
        assert_eq!(super::sweep_staging(&config).await, 0);
        assert!(fresh.exists(), "a fresh upload must survive the sweep");

        // A storage root that does not exist yet simply has nothing to sweep.
        let missing = crate::config::MapConfig::for_tests(root.join("never-created"));
        assert_eq!(super::sweep_staging(&missing).await, 0);

        tokio::fs::remove_dir_all(&root).await.unwrap();
    }
}
