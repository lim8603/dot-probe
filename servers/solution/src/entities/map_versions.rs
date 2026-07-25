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
//! Step 2 deliberately **re-parses rather than trusting step 1's output**: the
//! server is the sole producer of the content hash (ADR-028 축 A), so no part of
//! the hashed input may arrive from the client except the mapping and CRS it
//! actually chose.
//!
//! Tracer scope (#107): publish is synchronous — the request returns when the
//! pyramid is written. The wizard's progress checklist therefore reflects
//! request phases, not server-reported progress. Asynchronous publish with a
//! polled progress resource is the follow-up (ADR-028 Consequences).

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
use crate::cad::tiles::{PlacedSegment, TILE_SIZE, render_pyramid, target_max_zoom};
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

/// The only source format this pipeline accepts today. PDF/PNG raster import is
/// explicitly out of scope (ADR-028 Consequences) — the wizard shows them
/// disabled rather than pretending.
const SOURCE_FORMAT_DXF: &str = "DXF";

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

/// `/map-imports` + `/maps/{map_id}/versions` routes.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/map-imports", post(stage_import))
        .route("/map-imports/{import_id}/preview", get(get_import_preview))
        .route(
            "/maps/{map_id}/versions",
            get(list_for_map).post(publish_version),
        )
        .route("/maps/{map_id}/versions/{version_id}", get(get_one))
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
    let document = parse_dxf(&bytes).map_err(|err| cad_error(&err))?;

    let import_id = Uuid::new_v4();
    let staged = staging_path(&state, import_id);
    write_file(&staged, &bytes).await?;

    let source_bounds = source_bounds(&document);
    let analysis = ImportAnalysis {
        import_id,
        source_filename: filename,
        source_format: SOURCE_FORMAT_DXF.to_owned(),
        source_size_bytes: i64::try_from(bytes.len()).unwrap_or(i64::MAX),
        detected_unit_scale: document.detected_unit_scale,
        layers: document
            .layers
            .iter()
            .map(|layer| AnalyzedLayer {
                name: layer.name.clone(),
                entity_count: layer.entity_count,
                color: layer.color.clone(),
                suggested_semantic: LayerSemantic::default_for_unmapped(),
            })
            .collect(),
        source_bounds,
    };
    Ok((StatusCode::CREATED, Json(analysis)))
}

/// Render the staged drawing as a single overview image for the wizard's
/// mapping step.
///
/// It is the z0 tile of the same rasterizer the publish uses, so what the
/// operator classifies layers against is the real drawing rather than a
/// placeholder. Layer semantics are not applied — the mapping is still being
/// decided, so every layer is drawn as reference linework.
async fn get_import_preview(
    State(state): State<AppState>,
    Path(import_id): Path<Uuid>,
) -> ApiResult<Response> {
    let staged = staging_path(&state, import_id);
    let source = tokio::fs::read(&staged)
        .await
        .map_err(|_| ApiError::NotFound)?;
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

/// Publish a new immutable version of a background from a staged upload.
async fn publish_version(
    State(state): State<AppState>,
    Path(map_id): Path<Uuid>,
    user: AuthUser,
    Json(body): Json<PublishMapVersion>,
) -> ApiResult<(StatusCode, Json<MapVersion>)> {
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

    // CPU-bound rasterization: keep it off the async worker so a large drawing
    // cannot stall unrelated requests on the same thread.
    let Prepared {
        extent,
        placed,
        layer_mapping,
        content_hash,
    } = prepared;
    let pyramid = tokio::task::spawn_blocking(move || {
        render_pyramid(&placed, &extent, target_max_zoom(&extent))
    })
    .await
    .map_err(|e| ApiError::Internal(format!("tile rendering failed: {e}")))?;

    let version_dir = version_dir(&state, map_id, &content_hash);
    write_file(&version_dir.join("source.dxf"), &source).await?;
    for tile in &pyramid.tiles {
        let path = version_dir
            .join("tiles")
            .join(tile.z.to_string())
            .join(tile.x.to_string())
            .join(format!("{}.png", tile.y));
        write_file(&path, &tile.png).await?;
    }

    let version_no: i32 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(version_no), 0) + 1 FROM map_versions WHERE map_id = $1",
    )
    .bind(map_id)
    .fetch_one(&state.pool)
    .await?;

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
    .bind(SOURCE_FORMAT_DXF)
    .bind(sanitize_filename(
        body.source_filename.as_deref().unwrap_or("drawing.dxf"),
    ))
    .bind(i64::try_from(source.len()).unwrap_or(i64::MAX))
    .bind(version_dir.to_string_lossy().as_ref())
    .bind(SqlxJson(&layer_mapping))
    .bind(SqlxJson(body.crs))
    .bind(SqlxJson(extent))
    .bind(0_i32)
    .bind(i32::try_from(pyramid.max_zoom).unwrap_or(0))
    .bind(i32::try_from(pyramid.tiles.len()).unwrap_or(i32::MAX))
    .bind(user.user_id)
    .fetch_one(&state.pool)
    .await
    .map_err(|err| match &err {
        sqlx::Error::Database(db) if db.code().as_deref() == Some("23505") => ApiError::Conflict(
            "this background already has a version published from that exact drawing, \
             layer mapping and CRS"
                .to_owned(),
        ),
        _ => ApiError::from(err),
    })?;

    // The catalog row mirrors the newest publish so the background list shows
    // what it is made of. `version` bumps because the row genuinely changed.
    sqlx::query(
        "UPDATE maps SET cad_source_type = $2, cad_source_filename = $3,
                version = version + 1, updated_at = now()
         WHERE id = $1",
    )
    .bind(map_id)
    .bind(SOURCE_FORMAT_DXF)
    .bind(&row.source_filename)
    .execute(&state.pool)
    .await?;

    // Staging has served its purpose; a failed publish deliberately leaves it
    // in place so the operator can retry with a different mapping.
    let _ = tokio::fs::remove_file(&staged).await;

    Ok((StatusCode::CREATED, Json(row)))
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
    placed: Vec<PlacedSegment>,
    layer_mapping: Vec<LayerMapping>,
    content_hash: String,
}

/// Derive the publishable form of a staged drawing: classify layers, apply the
/// CRS, place the geometry, and address the result by content hash.
///
/// Re-parses the source rather than trusting the staging response — everything
/// that feeds the content hash must be server-derived (ADR-028 축 A).
fn prepare(source: &[u8], body: &PublishMapVersion) -> ApiResult<Prepared> {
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
        placed,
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
fn sanitize_filename(raw: &str) -> String {
    let trimmed = FsPath::new(raw)
        .file_name()
        .map_or("drawing.dxf", |name| name.to_str().unwrap_or("drawing.dxf"));
    let cleaned: String = trimmed
        .chars()
        .filter(|c| !matches!(c, '/' | '\\' | '\0'))
        .take(200)
        .collect();
    if cleaned.trim().is_empty() {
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

    #[test]
    fn upload_names_cannot_carry_a_path() {
        assert_eq!(sanitize_filename("../../etc/passwd"), "passwd");
        assert_eq!(sanitize_filename(r"C:\plans\site.dxf"), "site.dxf");
        assert_eq!(sanitize_filename("   "), "drawing.dxf");
    }
}
