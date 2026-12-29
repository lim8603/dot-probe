//! Background import + publish pipeline (ADR-028) and authored versions
//! (ADR-064, ADR-065).
//!
//! Covers the two-step wizard contract end to end against a real database: stage
//! an upload, publish a version from it through a background job, and read the
//! tiles back; then raster and CRS republish, editor (vector) and blank
//! publishes, source read-back, restore and version deletion. The properties
//! under test are the ones the design leans on: the published version is
//! content-addressed, its extent is derived (never client-supplied), and a
//! missing tile is empty space rather than an error.
//!
//! Skips (returns early) when `TEST_DATABASE_URL` is unset, like every other
//! suite here.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use common::{Fixture, Opts};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

/// An ASCII DXF with two layers of straight walls, 10 m × 6 m in millimetres.
///
/// Written through the `dxf` crate rather than committed as an opaque blob, so
/// the geometry under test is readable in the test itself.
fn drawing(extra_layer: Option<&str>) -> Vec<u8> {
    use dxf::entities::{Entity, EntityType, Line};
    use dxf::{Drawing, Point};

    let mut drawing = Drawing::new();
    let mut push = |layer: &str, x1: f64, y1: f64, x2: f64, y2: f64| {
        let mut entity = Entity::new(EntityType::Line(Line::new(
            Point::new(x1, y1, 0.0),
            Point::new(x2, y2, 0.0),
        )));
        layer.clone_into(&mut entity.common.layer);
        drawing.add_entity(entity);
    };
    // 10 000 mm x 6 000 mm outline.
    push("WALLS", 0.0, 0.0, 10_000.0, 0.0);
    push("WALLS", 10_000.0, 0.0, 10_000.0, 6_000.0);
    push("WALLS", 10_000.0, 6_000.0, 0.0, 6_000.0);
    push("WALLS", 0.0, 6_000.0, 0.0, 0.0);
    push("A-DOOR", 2_000.0, 0.0, 3_000.0, 0.0);
    if let Some(layer) = extra_layer {
        push(layer, 500.0, 500.0, 1_500.0, 500.0);
    }

    let mut bytes = Vec::new();
    drawing.save(&mut bytes).expect("in-memory DXF save");
    bytes
}

fn multipart_body(boundary: &str, filename: &str, file: &[u8]) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        format!("Content-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\n")
            .as_bytes(),
    );
    body.extend_from_slice(b"Content-Type: application/octet-stream\r\n\r\n");
    body.extend_from_slice(file);
    body.extend_from_slice(b"\r\n");
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    body
}

async fn stage(app: &Router, filename: &str, file: &[u8]) -> (StatusCode, Value) {
    let boundary = "probe-map-import-boundary";
    let token = common::auth_token().await;
    let request = Request::builder()
        .method("POST")
        .uri("/api/v1/map-imports")
        .header(
            "content-type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .header("authorization", format!("Bearer {token}"))
        .body(Body::from(multipart_body(boundary, filename, file)))
        .unwrap();
    let reply = common::raw(app, request).await;
    (reply.status, reply.body)
}

/// Create a background catalog row to publish versions under.
async fn create_map(app: &Router, name: &str) -> Uuid {
    let reply = common::admin_request(
        app,
        "POST",
        "/api/v1/maps",
        Some(json!({ "name": name, "description": null,
                     "cad_source_type": null, "cad_source_filename": null })),
        None,
    )
    .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{:?}", reply.body);
    reply.body["id"].as_str().unwrap().parse().unwrap()
}

/// Millimetre drawing, origin unchanged, Y up.
fn crs_mm() -> Value {
    json!({ "unit_scale": 0.001, "origin_x": 0.0, "origin_y": 0.0, "y_axis_down": false })
}

async fn publish(app: &Router, map_id: Uuid, body: Value) -> common::Reply {
    common::admin_request(
        app,
        "POST",
        &format!("/api/v1/maps/{map_id}/versions"),
        Some(body),
        None,
    )
    .await
}

/// Publishes, waits for the background job, then answers with the published
/// version.
///
/// Publishing answers `202 + job` (ADR-028 §7): everything decidable is still
/// answered by the request (so a 4xx here is a real rejection), and only the
/// render runs in the background. Tests that care about the *result* go through
/// this; tests that care about the *rejection* call `publish` directly.
async fn publish_and_wait(app: &Router, map_id: Uuid, body: Value) -> common::Reply {
    let accepted = publish(app, map_id, body).await;
    assert_eq!(accepted.status, StatusCode::ACCEPTED, "{:?}", accepted.body);
    let job_id = accepted.body["id"].as_str().unwrap().to_owned();

    for _ in 0..600 {
        let job = common::admin_request(
            app,
            "GET",
            &format!("/api/v1/maps/{map_id}/version-jobs/{job_id}"),
            None,
            None,
        )
        .await;
        assert_eq!(job.status, StatusCode::OK, "{:?}", job.body);
        match job.body["status"].as_str().unwrap() {
            "completed" => {
                let version_id = job.body["map_version_id"].as_str().unwrap().to_owned();
                return common::admin_request(
                    app,
                    "GET",
                    &format!("/api/v1/maps/{map_id}/versions/{version_id}"),
                    None,
                    None,
                )
                .await;
            }
            "failed" => panic!("publish job failed: {}", job.body["error"]),
            _ => tokio::time::sleep(std::time::Duration::from_millis(50)).await,
        }
    }
    panic!("publish job never finished");
}

async fn cleanup(pool: &PgPool, map_id: Uuid) {
    sqlx::query("DELETE FROM map_versions WHERE map_id = $1")
        .bind(map_id)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM maps WHERE id = $1")
        .bind(map_id)
        .execute(pool)
        .await
        .unwrap();
}

#[tokio::test]
async fn staging_reports_the_layer_inventory_without_persisting_anything() {
    let Some(Fixture { app, pool }) = common::fixture().await else {
        return;
    };
    // Rows are counted under a name of this run only: the other tests of this
    // file publish versions at the same time.
    let filename = format!("site-plan-{}.dxf", Uuid::new_v4());

    let (status, body) = stage(&app, &filename, &drawing(None)).await;
    assert_eq!(status, StatusCode::CREATED, "{body:?}");
    assert_eq!(body["source_filename"], filename.as_str());
    assert_eq!(body["source_format"], "DXF");

    let layers: Vec<&str> = body["layers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["name"].as_str().unwrap())
        .collect();
    assert!(layers.contains(&"WALLS"), "got {layers:?}");
    assert!(layers.contains(&"A-DOOR"), "got {layers:?}");
    // An unclassified layer must be proposed as visible-only, never structure.
    assert_eq!(body["layers"][0]["suggested_semantic"], "drawing");

    let kept: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM map_versions WHERE source_filename = $1")
            .bind(&filename)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(kept, 0, "an abandoned wizard must leave no rows");
}

#[tokio::test]
async fn publish_derives_extent_and_renders_a_sparse_pyramid() {
    let Some(Fixture { app, pool }) = common::fixture().await else {
        return;
    };
    let map_id = create_map(&app, "bg-import-publish").await;

    let (_, staged) = stage(&app, "site-plan.dxf", &drawing(None)).await;
    let reply = publish_and_wait(
        &app,
        map_id,
        json!({
            "import_id": staged["import_id"],
            "source_filename": "site-plan.dxf",
            "layer_mapping": [{ "layer": "WALLS", "semantic": "structure" }],
            "crs": crs_mm(),
        }),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{:?}", reply.body);

    assert_eq!(reply.body["version_no"], 1);
    // 10 000 mm x 6 000 mm at 0.001 -> 10 m x 6 m, derived by the server.
    let extent = &reply.body["extent"];
    assert!((extent["max_x"].as_f64().unwrap() - 10.0).abs() < 1e-6);
    assert!((extent["max_y"].as_f64().unwrap() - 6.0).abs() < 1e-6);
    assert!(reply.body["tile_count"].as_i64().unwrap() > 0);
    assert_eq!(reply.body["tile_min_zoom"], 0);
    assert!(reply.body["content_hash"].as_str().unwrap().len() == 64);

    // The layer the operator left alone is stored as `drawing`, not dropped.
    let mapping = reply.body["layer_mapping"].as_array().unwrap();
    let door = mapping
        .iter()
        .find(|m| m["layer"] == "A-DOOR")
        .expect("A-DOOR retained");
    assert_eq!(door["semantic"], "drawing");
    let walls = mapping.iter().find(|m| m["layer"] == "WALLS").unwrap();
    assert_eq!(walls["semantic"], "structure");
    assert_eq!(walls["entity_count"], 4);

    cleanup(&pool, map_id).await;
}

#[tokio::test]
async fn identical_input_conflicts_and_a_different_crs_publishes_the_next_version() {
    let Some(Fixture { app, pool }) = common::fixture().await else {
        return;
    };
    let map_id = create_map(&app, "bg-import-lineage").await;
    let file = drawing(None);

    let (_, first_staged) = stage(&app, "plan.dxf", &file).await;
    let first = publish_and_wait(
        &app,
        map_id,
        json!({ "import_id": first_staged["import_id"], "source_filename": "plan.dxf",
                "layer_mapping": [], "crs": crs_mm() }),
    )
    .await;
    assert_eq!(first.status, StatusCode::OK);

    // Same bytes, same mapping, same CRS -> same content hash. Re-publishing
    // must not fork the lineage (ADR-020).
    let (_, again) = stage(&app, "plan.dxf", &file).await;
    let duplicate = publish(
        &app,
        map_id,
        json!({ "import_id": again["import_id"], "source_filename": "plan.dxf",
                "layer_mapping": [], "crs": crs_mm() }),
    )
    .await;
    assert_eq!(
        duplicate.status,
        StatusCode::CONFLICT,
        "{:?}",
        duplicate.body
    );

    // A different CRS is a different background -> v2.
    let (_, third) = stage(&app, "plan.dxf", &file).await;
    let next = publish_and_wait(
        &app,
        map_id,
        json!({ "import_id": third["import_id"], "source_filename": "plan.dxf",
                "layer_mapping": [],
                "crs": { "unit_scale": 0.01, "origin_x": 0.0, "origin_y": 0.0,
                         "y_axis_down": false } }),
    )
    .await;
    assert_eq!(next.status, StatusCode::OK, "{:?}", next.body);
    assert_eq!(next.body["version_no"], 2);
    assert_ne!(next.body["content_hash"], first.body["content_hash"]);

    // ...but the same drawing may legitimately start *another* background's
    // lineage: an identical hall at a second site, or a re-import under a new
    // background. A globally unique content hash would reject this with a
    // baffling 409.
    let other_map = create_map(&app, "bg-import-same-drawing-other-bg").await;
    let (_, elsewhere) = stage(&app, "plan.dxf", &file).await;
    let reused = publish_and_wait(
        &app,
        other_map,
        json!({ "import_id": elsewhere["import_id"], "source_filename": "plan.dxf",
                "layer_mapping": [], "crs": crs_mm() }),
    )
    .await;
    assert_eq!(reused.status, StatusCode::OK, "{:?}", reused.body);
    assert_eq!(reused.body["version_no"], 1, "a new lineage starts at v1");
    assert_eq!(
        reused.body["content_hash"], first.body["content_hash"],
        "same input still addresses the same content"
    );
    cleanup(&pool, other_map).await;

    // The lineage lists both versions, scoped to this background.
    let list = common::admin_request(
        &app,
        "GET",
        &format!("/api/v1/maps/{map_id}/versions?sort=version_no:asc"),
        None,
        None,
    )
    .await;
    assert_eq!(list.body["total"], 2);

    cleanup(&pool, map_id).await;
}

#[tokio::test]
async fn tiles_are_served_and_missing_tiles_are_transparent_not_404() {
    let Some(Fixture { app, pool }) = common::fixture().await else {
        return;
    };
    let map_id = create_map(&app, "bg-import-tiles").await;

    let (_, staged) = stage(&app, "plan.dxf", &drawing(Some("EQUIP"))).await;
    let published = publish_and_wait(
        &app,
        map_id,
        json!({ "import_id": staged["import_id"], "source_filename": "plan.dxf",
                "layer_mapping": [{ "layer": "WALLS", "semantic": "structure" }],
                "crs": crs_mm() }),
    )
    .await;
    assert_eq!(published.status, StatusCode::OK, "{:?}", published.body);
    let version_id = published.body["id"].as_str().unwrap();
    let token = common::auth_token().await;

    // z0 always exists: the whole site fits one tile.
    let tile = common::raw(
        &app,
        Request::builder()
            .method("GET")
            .uri(format!(
                "/api/v1/maps/{map_id}/versions/{version_id}/tiles/0/0/0"
            ))
            .header("authorization", format!("Bearer {token}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(tile.status, StatusCode::OK);
    assert_eq!(tile.headers["content-type"], "image/png");

    // A tile far outside the rendered set is empty space, not an error — a 404
    // would surface blank floor as a failure in the map client (ADR-028 §4).
    let empty = common::raw(
        &app,
        Request::builder()
            .method("GET")
            .uri(format!(
                "/api/v1/maps/{map_id}/versions/{version_id}/tiles/3/7/7"
            ))
            .header("authorization", format!("Bearer {token}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(empty.status, StatusCode::OK);
    assert_eq!(empty.headers["content-type"], "image/png");

    // One that is there and cannot be read is a failure: as empty space a browser would
    // keep the hole in the floor for good.
    let stored: String = sqlx::query_scalar("SELECT storage_path FROM map_versions WHERE id = $1")
        .bind(uuid::Uuid::parse_str(version_id).unwrap())
        .fetch_one(&pool)
        .await
        .unwrap();
    let of_z0 = std::path::Path::new(&stored).join("tiles/0/0/0.png");
    std::fs::remove_file(&of_z0).unwrap();
    std::fs::create_dir(&of_z0).unwrap();
    let unread = common::raw(
        &app,
        Request::builder()
            .method("GET")
            .uri(format!(
                "/api/v1/maps/{map_id}/versions/{version_id}/tiles/0/0/0"
            ))
            .header("authorization", format!("Bearer {token}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(unread.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(!unread.headers.contains_key("cache-control"));

    cleanup(&pool, map_id).await;
}

#[tokio::test]
async fn publish_rejects_unknown_layers_and_a_fully_excluded_drawing() {
    let Some(Fixture { app, pool }) = common::fixture().await else {
        return;
    };
    let map_id = create_map(&app, "bg-import-reject").await;
    let file = drawing(None);

    let (_, staged) = stage(&app, "plan.dxf", &file).await;
    // A layer name the wizard never showed: rejected, not silently dropped —
    // otherwise the published background differs from the confirmed table.
    let unknown = publish(
        &app,
        map_id,
        json!({ "import_id": staged["import_id"], "source_filename": "plan.dxf",
                "layer_mapping": [{ "layer": "GHOST", "semantic": "structure" }],
                "crs": crs_mm() }),
    )
    .await;
    assert_eq!(unknown.status, StatusCode::UNPROCESSABLE_ENTITY);

    // Excluding everything leaves nothing to render.
    let all_excluded = publish(
        &app,
        map_id,
        json!({ "import_id": staged["import_id"], "source_filename": "plan.dxf",
                "layer_mapping": [
                    { "layer": "0", "semantic": "excluded" },
                    { "layer": "WALLS", "semantic": "excluded" },
                    { "layer": "A-DOOR", "semantic": "excluded" }
                ],
                "crs": crs_mm() }),
    )
    .await;
    assert_eq!(
        all_excluded.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{:?}",
        all_excluded.body
    );

    // A degenerate scale cannot define a plane.
    let bad_crs = publish(
        &app,
        map_id,
        json!({ "import_id": staged["import_id"], "source_filename": "plan.dxf",
                "layer_mapping": [],
                "crs": { "unit_scale": 0.0, "origin_x": 0.0, "origin_y": 0.0,
                         "y_axis_down": false } }),
    )
    .await;
    assert_eq!(bad_crs.status, StatusCode::UNPROCESSABLE_ENTITY);

    cleanup(&pool, map_id).await;
}

#[tokio::test]
async fn publishing_to_a_missing_background_is_404_and_a_stale_import_is_422() {
    let Some(Fixture { app, pool }) = common::fixture().await else {
        return;
    };
    let (_, staged) = stage(&app, "plan.dxf", &drawing(None)).await;

    let missing_map = publish(
        &app,
        Uuid::new_v4(),
        json!({ "import_id": staged["import_id"], "source_filename": "plan.dxf",
                "layer_mapping": [], "crs": crs_mm() }),
    )
    .await;
    assert_eq!(missing_map.status, StatusCode::NOT_FOUND);

    let map_id = create_map(&app, "bg-import-staging").await;
    let stale = publish(
        &app,
        map_id,
        json!({ "import_id": Uuid::new_v4(), "source_filename": "plan.dxf",
                "layer_mapping": [], "crs": crs_mm() }),
    )
    .await;
    assert_eq!(stale.status, StatusCode::UNPROCESSABLE_ENTITY);

    cleanup(&pool, map_id).await;
}

/// The browser E2E drives the wizard with a hand-written ASCII DXF. If that
/// file ever stops parsing, the failure should name the fixture here rather than
/// surfacing as an opaque Playwright timeout.
#[tokio::test]
async fn the_browser_e2e_fixture_drawing_publishes() {
    let Some(Fixture { app, pool }) = common::fixture().await else {
        return;
    };
    let fixture_path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../client/e2e/fixtures/site-plan.dxf"
    );
    let bytes = std::fs::read(fixture_path).expect("e2e DXF fixture is readable");

    let (status, staged) = stage(&app, "site-plan.dxf", &bytes).await;
    assert_eq!(status, StatusCode::CREATED, "{staged:?}");
    // The header declares millimetres, so the wizard can prefill the scale.
    assert!((staged["detected_unit_scale"].as_f64().unwrap() - 0.001).abs() < 1e-12);
    let layers: Vec<&str> = staged["layers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["name"].as_str().unwrap())
        .collect();
    assert!(
        layers.contains(&"WALLS") && layers.contains(&"A-DOOR"),
        "got {layers:?}"
    );

    let map_id = create_map(&app, "bg-e2e-fixture").await;
    let published = publish_and_wait(
        &app,
        map_id,
        json!({ "import_id": staged["import_id"], "source_filename": "site-plan.dxf",
                "layer_mapping": [{ "layer": "WALLS", "semantic": "structure" }],
                "crs": crs_mm() }),
    )
    .await;
    assert_eq!(published.status, StatusCode::OK, "{:?}", published.body);
    let extent = &published.body["extent"];
    assert!((extent["max_x"].as_f64().unwrap() - 10.0).abs() < 1e-6);
    assert!((extent["max_y"].as_f64().unwrap() - 6.0).abs() < 1e-6);

    cleanup(&pool, map_id).await;
}

/// The job is the publish's only progress surface (ADR-028 §7). What matters is
/// that the request answers immediately with a handle, that the handle names
/// the content hash it will produce (so a caller recognises its own publish),
/// and that it eventually points at a real version.
#[tokio::test]
async fn publishing_answers_with_a_job_that_completes_into_a_version() {
    let Some(Fixture { app, pool }) = common::fixture().await else {
        return;
    };
    let map_id = create_map(&app, "bg-import-job").await;

    let (_, staged) = stage(&app, "plan.dxf", &drawing(None)).await;
    let accepted = publish(
        &app,
        map_id,
        json!({ "import_id": staged["import_id"], "source_filename": "plan.dxf",
                "layer_mapping": [], "crs": crs_mm() }),
    )
    .await;
    assert_eq!(
        accepted.status,
        StatusCode::ACCEPTED,
        "publishing must not hold the request open: {:?}",
        accepted.body
    );
    assert_eq!(accepted.body["status"], "rendering");
    assert_eq!(accepted.body["source_filename"], "plan.dxf");
    assert_eq!(
        accepted.body["content_hash"].as_str().unwrap().len(),
        64,
        "the hash is decided synchronously, before the job is queued"
    );
    assert!(accepted.body["map_version_id"].is_null());

    let job_id = accepted.body["id"].as_str().unwrap().to_owned();
    let mut finished = None;
    for _ in 0..600 {
        let job = common::admin_request(
            &app,
            "GET",
            &format!("/api/v1/maps/{map_id}/version-jobs/{job_id}"),
            None,
            None,
        )
        .await;
        assert_eq!(job.status, StatusCode::OK);
        if job.body["status"] == "completed" {
            finished = Some(job.body);
            break;
        }
        assert_ne!(job.body["status"], "failed", "{:?}", job.body["error"]);
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let finished = finished.expect("the publish job completes");
    assert!(finished["error"].is_null());

    let version_id = finished["map_version_id"].as_str().unwrap();
    let version = common::admin_request(
        &app,
        "GET",
        &format!("/api/v1/maps/{map_id}/versions/{version_id}"),
        None,
        None,
    )
    .await;
    assert_eq!(version.status, StatusCode::OK, "{:?}", version.body);
    assert_eq!(version.body["content_hash"], finished["content_hash"]);

    // A job belongs to its background: asking another one for it is a 404, not
    // a peek across lineages.
    let other = create_map(&app, "bg-import-job-other").await;
    let cross = common::admin_request(
        &app,
        "GET",
        &format!("/api/v1/maps/{other}/version-jobs/{job_id}"),
        None,
        None,
    )
    .await;
    assert_eq!(cross.status, StatusCode::NOT_FOUND);

    cleanup(&pool, other).await;
    cleanup(&pool, map_id).await;
}

/// Deleting a version reclaims its assets, and the newest version of a
/// referenced background is protected (ADR-028 §7).
#[tokio::test]
async fn deleting_a_version_reclaims_assets_and_spares_the_referenced_newest() {
    let Some(Fixture { app, pool }) = common::fixture().await else {
        return;
    };
    let map_id = create_map(&app, "bg-import-delete").await;
    let file = drawing(None);

    let (_, first_staged) = stage(&app, "plan.dxf", &file).await;
    let first = publish_and_wait(
        &app,
        map_id,
        json!({ "import_id": first_staged["import_id"], "source_filename": "plan.dxf",
                "layer_mapping": [], "crs": crs_mm() }),
    )
    .await;
    let (_, second_staged) = stage(&app, "plan.dxf", &file).await;
    let second = publish_and_wait(
        &app,
        map_id,
        json!({ "import_id": second_staged["import_id"], "source_filename": "plan.dxf",
                "layer_mapping": [],
                "crs": { "unit_scale": 0.01, "origin_x": 0.0, "origin_y": 0.0,
                         "y_axis_down": false } }),
    )
    .await;

    let superseded_dir = first.body["storage_path"].as_str().unwrap().to_owned();
    assert!(
        std::path::Path::new(&superseded_dir).exists(),
        "the published version wrote its assets"
    );

    // A superseded version is free to go.
    let removed = common::admin_request(
        &app,
        "DELETE",
        &format!(
            "/api/v1/maps/{map_id}/versions/{}",
            first.body["id"].as_str().unwrap()
        ),
        None,
        None,
    )
    .await;
    assert_eq!(removed.status, StatusCode::NO_CONTENT, "{:?}", removed.body);
    assert!(
        !std::path::Path::new(&superseded_dir).exists(),
        "its tiles and source must not outlive the row"
    );

    // Now make a solution stand on this background. Its editor floors the map
    // with the newest version, so that version can no longer be deleted —
    // otherwise the CRS underneath saved overlay coordinates changes silently.
    let hash = "0".repeat(64);
    sqlx::query(
        "INSERT INTO world_packs (world_pack_hash, map_id, manifest, world_ir)
         VALUES ($1, $2, '{}'::jsonb, '{}'::jsonb)",
    )
    .bind(&hash)
    .bind(map_id)
    .execute(&pool)
    .await
    .unwrap();
    let solution_id: Uuid = sqlx::query_scalar(
        "INSERT INTO solutions (name, map_id, world_pack_hash, robot_assignments)
         VALUES ('map-version-delete-guard', $1, $2, '[]'::jsonb) RETURNING id",
    )
    .bind(map_id)
    .bind(&hash)
    .fetch_one(&pool)
    .await
    .unwrap();

    let guarded = common::admin_request(
        &app,
        "DELETE",
        &format!(
            "/api/v1/maps/{map_id}/versions/{}",
            second.body["id"].as_str().unwrap()
        ),
        None,
        None,
    )
    .await;
    assert_eq!(guarded.status, StatusCode::CONFLICT, "{:?}", guarded.body);
    assert!(
        std::path::Path::new(second.body["storage_path"].as_str().unwrap()).exists(),
        "a refused delete must not have reclaimed anything"
    );

    sqlx::query("DELETE FROM solutions WHERE id = $1")
        .bind(solution_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM world_packs WHERE world_pack_hash = $1")
        .bind(&hash)
        .execute(&pool)
        .await
        .unwrap();
    let _ = tokio::fs::remove_dir_all(second.body["storage_path"].as_str().unwrap()).await;
    cleanup(&pool, map_id).await;
}

/// A raster background: no layers to classify, scale supplied by the operator,
/// and otherwise the same published version as a drawing.
#[tokio::test]
async fn a_png_publishes_with_no_layers_and_an_operator_supplied_scale() {
    let Some(Fixture { app, pool }) = common::fixture().await else {
        return;
    };
    let map_id = create_map(&app, "bg-import-raster").await;

    // The same file the browser E2E drives the wizard with, so a fixture that
    // stops decoding fails here — with a message that names it — rather than as
    // an opaque Playwright timeout (the DXF fixture follows the same rule).
    let fixture_path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../client/e2e/fixtures/site-plan.png"
    );
    let image = std::fs::read(fixture_path).expect("e2e PNG fixture is readable");

    // Staging recognises the format from the bytes and reports no layers — that
    // absence is what tells the wizard to skip its mapping step.
    let (status, staged) = stage(&app, "floor-plan.png", &image).await;
    assert_eq!(status, StatusCode::CREATED, "{staged:?}");
    assert_eq!(staged["source_format"], "PNG");
    assert_eq!(staged["layers"].as_array().unwrap().len(), 0);
    assert!(
        staged["detected_unit_scale"].is_null(),
        "an image declares no unit — the operator must supply the scale"
    );
    // Source bounds are pixels for a raster.
    assert!((staged["source_bounds"]["max_x"].as_f64().unwrap() - 400.0).abs() < 1e-9);

    // 5 cm per pixel -> 20 m x 10 m.
    let published = publish_and_wait(
        &app,
        map_id,
        json!({ "import_id": staged["import_id"], "source_filename": "floor-plan.png",
                "layer_mapping": [],
                "crs": { "unit_scale": 0.05, "origin_x": 0.0, "origin_y": 0.0,
                         "y_axis_down": true } }),
    )
    .await;
    assert_eq!(published.status, StatusCode::OK, "{:?}", published.body);
    assert_eq!(published.body["source_format"], "PNG");
    assert_eq!(published.body["layer_mapping"].as_array().unwrap().len(), 0);
    let extent = &published.body["extent"];
    assert!(
        (extent["max_x"].as_f64().unwrap() - extent["min_x"].as_f64().unwrap() - 20.0).abs() < 1e-6
    );
    assert!(
        (extent["max_y"].as_f64().unwrap() - extent["min_y"].as_f64().unwrap() - 10.0).abs() < 1e-6
    );
    assert!(published.body["tile_count"].as_i64().unwrap() > 0);
    // The image is 400 px wide over 20 m — 5 cm/px. Publishing deeper than the
    // picture's own resolution would only multiply tiles for the same blur.
    assert!(
        published.body["tile_max_zoom"].as_i64().unwrap() <= 2,
        "depth follows the image resolution: {:?}",
        published.body["tile_max_zoom"]
    );

    // Tiles serve like any other background's.
    let version_id = published.body["id"].as_str().unwrap();
    let token = common::auth_token().await;
    let tile = common::raw(
        &app,
        Request::builder()
            .method("GET")
            .uri(format!(
                "/api/v1/maps/{map_id}/versions/{version_id}/tiles/0/0/0"
            ))
            .header("authorization", format!("Bearer {token}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(tile.status, StatusCode::OK);

    // Layers on a raster are a contradiction, not a no-op: accepting them would
    // publish a version whose stored mapping describes nothing.
    let (_, again) = stage(&app, "floor-plan.png", &image).await;
    let rejected = publish(
        &app,
        map_id,
        json!({ "import_id": again["import_id"], "source_filename": "floor-plan.png",
                "layer_mapping": [{ "layer": "WALLS", "semantic": "structure" }],
                "crs": { "unit_scale": 0.05, "origin_x": 0.0, "origin_y": 0.0,
                         "y_axis_down": true } }),
    )
    .await;
    assert_eq!(rejected.status, StatusCode::UNPROCESSABLE_ENTITY);

    let _ = tokio::fs::remove_dir_all(published.body["storage_path"].as_str().unwrap()).await;
    cleanup(&pool, map_id).await;
}

/// `POST .../republish`: publishes a stored version's source again under `crs`.
async fn republish(app: &Router, map_id: Uuid, version_id: &str, crs: Value) -> common::Reply {
    common::admin_request(
        app,
        "POST",
        &format!("/api/v1/maps/{map_id}/versions/{version_id}/republish"),
        Some(json!({ "crs": crs })),
        None,
    )
    .await
}

/// A picture's only correction is its CRS: republishing the stored PNG under a
/// new scale yields the next version (same source, new extent), republishing
/// under the CRS it already has is the duplicate the lineage already refuses,
/// and a bad CRS is refused before anything is queued.
#[tokio::test]
async fn a_png_republishes_under_a_new_crs_as_the_next_version() {
    let Some(Fixture { app, pool }) = common::fixture().await else {
        return;
    };
    let map_id = create_map(&app, "bg-raster-republish").await;
    let image = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../client/e2e/fixtures/site-plan.png"
    ))
    .expect("e2e PNG fixture is readable");
    let (_, staged) = stage(&app, "floor-plan.png", &image).await;
    let first = publish_and_wait(
        &app,
        map_id,
        json!({ "import_id": staged["import_id"], "source_filename": "floor-plan.png",
                "layer_mapping": [],
                "crs": { "unit_scale": 0.05, "origin_x": 0.0, "origin_y": 0.0,
                         "y_axis_down": true } }),
    )
    .await;
    assert_eq!(first.status, StatusCode::OK, "{:?}", first.body);
    let first_id = first.body["id"].as_str().unwrap().to_owned();

    // The editor's starting point for a picture is its frame: the pixel
    // rectangle on one drawing layer, under the CRS it was published with.
    let source = common::admin_request(
        &app,
        "GET",
        &format!("/api/v1/maps/{map_id}/versions/{first_id}/source"),
        None,
        None,
    )
    .await;
    assert_eq!(source.status, StatusCode::OK, "{:?}", source.body);
    assert_eq!(source.body["source_format"], "PNG");
    assert_eq!(source.body["source"]["layers"][0]["name"], "frame");
    assert_eq!(
        source.body["source"]["segments"].as_array().unwrap().len(),
        4
    );
    assert!((source.body["source"]["segments"][1]["x1"].as_f64().unwrap() - 400.0).abs() < 1e-9);
    assert!((source.body["crs"]["unit_scale"].as_f64().unwrap() - 0.05).abs() < 1e-12);

    // Twice the scale: the same 400 px picture is now 40 m wide.
    let accepted = republish(
        &app,
        map_id,
        &first_id,
        json!({ "unit_scale": 0.1, "origin_x": 2.0, "origin_y": 0.0, "y_axis_down": true }),
    )
    .await;
    let second = wait_for_version(&app, map_id, accepted).await;
    assert_eq!(second.status, StatusCode::OK, "{:?}", second.body);
    assert_eq!(second.body["version_no"], 2);
    assert_eq!(second.body["source_format"], "PNG");
    assert_eq!(second.body["source_filename"], "floor-plan.png");
    assert!((second.body["crs"]["unit_scale"].as_f64().unwrap() - 0.1).abs() < 1e-12);
    let extent = &second.body["extent"];
    assert!(
        (extent["max_x"].as_f64().unwrap() - extent["min_x"].as_f64().unwrap() - 40.0).abs() < 1e-6,
        "{extent:?}"
    );
    assert!(
        (extent["min_x"].as_f64().unwrap() - 2.0).abs() < 1e-6,
        "{extent:?}"
    );
    assert_ne!(second.body["content_hash"], first.body["content_hash"]);
    assert!(second.body["tile_count"].as_i64().unwrap() > 0);

    // The CRS it already has is not a new version.
    let duplicate = republish(
        &app,
        map_id,
        &first_id,
        json!({ "unit_scale": 0.05, "origin_x": 0.0, "origin_y": 0.0, "y_axis_down": true }),
    )
    .await;
    assert_eq!(
        duplicate.status,
        StatusCode::CONFLICT,
        "{:?}",
        duplicate.body
    );

    // And a bad CRS is refused before anything is queued.
    let bad = republish(
        &app,
        map_id,
        &first_id,
        json!({ "unit_scale": 0.0, "origin_x": 0.0, "origin_y": 0.0, "y_axis_down": true }),
    )
    .await;
    assert_eq!(
        bad.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{:?}",
        bad.body
    );

    let _ = tokio::fs::remove_dir_all(first.body["storage_path"].as_str().unwrap()).await;
    let _ = tokio::fs::remove_dir_all(second.body["storage_path"].as_str().unwrap()).await;
    cleanup(&pool, map_id).await;
}

#[tokio::test]
async fn import_requires_the_master_write_tier() {
    let Some(app) = common::router().await else {
        return;
    };
    // No token at all: the auth gate rejects before the pipeline runs.
    let boundary = "probe-map-import-boundary";
    let anonymous = common::raw(
        &app,
        Request::builder()
            .method("POST")
            .uri("/api/v1/map-imports")
            .header(
                "content-type",
                format!("multipart/form-data; boundary={boundary}"),
            )
            .body(Body::from(multipart_body(
                boundary,
                "plan.dxf",
                &drawing(None),
            )))
            .unwrap(),
    )
    .await;
    assert_eq!(anonymous.status, StatusCode::UNAUTHORIZED);

    let publish_anonymous = common::request(
        &app,
        "POST",
        &format!("/api/v1/maps/{}/versions", Uuid::new_v4()),
        Some(json!({ "import_id": Uuid::new_v4(), "layer_mapping": [], "crs": crs_mm() })),
        Opts::default(),
    )
    .await;
    assert_eq!(publish_anonymous.status, StatusCode::UNAUTHORIZED);
}

// --- Authored versions, source, restore (ADR-064, ADR-065) --------------------

/// The editor's document: two layers, a 10 m × 6 m outline in metres plus one
/// drawing-class reference line.
fn vector_document() -> Value {
    json!({
        "layers": [
            { "name": "walls", "semantic": "structure" },
            { "name": "notes", "semantic": "drawing" }
        ],
        "segments": [
            { "layer": 0, "x1": 0.0, "y1": 0.0, "x2": 10.0, "y2": 0.0 },
            { "layer": 0, "x1": 10.0, "y1": 0.0, "x2": 10.0, "y2": 6.0 },
            { "layer": 0, "x1": 10.0, "y1": 6.0, "x2": 0.0, "y2": 6.0 },
            { "layer": 0, "x1": 0.0, "y1": 6.0, "x2": 0.0, "y2": 0.0 },
            { "layer": 1, "x1": 2.0, "y1": 3.0, "x2": 8.0, "y2": 3.0 }
        ]
    })
}

/// Metres, origin unchanged, Y up.
fn crs_m() -> Value {
    json!({ "unit_scale": 1.0, "origin_x": 0.0, "origin_y": 0.0, "y_axis_down": false })
}

/// Poll a `202 + job` reply until it completes, then answer with the version.
async fn wait_for_version(app: &Router, map_id: Uuid, accepted: common::Reply) -> common::Reply {
    assert_eq!(accepted.status, StatusCode::ACCEPTED, "{:?}", accepted.body);
    let job_id = accepted.body["id"].as_str().unwrap().to_owned();
    for _ in 0..600 {
        let job = common::admin_request(
            app,
            "GET",
            &format!("/api/v1/maps/{map_id}/version-jobs/{job_id}"),
            None,
            None,
        )
        .await;
        match job.body["status"].as_str().unwrap() {
            "completed" => {
                let version_id = job.body["map_version_id"].as_str().unwrap().to_owned();
                return common::admin_request(
                    app,
                    "GET",
                    &format!("/api/v1/maps/{map_id}/versions/{version_id}"),
                    None,
                    None,
                )
                .await;
            }
            "failed" => panic!("publish job failed: {}", job.body["error"]),
            _ => tokio::time::sleep(std::time::Duration::from_millis(50)).await,
        }
    }
    panic!("publish job never finished");
}

async fn publish_vector(app: &Router, map_id: Uuid, body: Value) -> common::Reply {
    common::admin_request(
        app,
        "POST",
        &format!("/api/v1/maps/{map_id}/versions/vector"),
        Some(body),
        None,
    )
    .await
}

#[tokio::test]
async fn a_vector_publish_stores_probe_vec_and_answers_its_source() {
    let Some(Fixture { app, pool }) = common::fixture().await else {
        return;
    };
    let map_id = create_map(&app, "bg-vector-publish").await;

    let version = wait_for_version(
        &app,
        map_id,
        publish_vector(
            &app,
            map_id,
            json!({ "source": vector_document(), "crs": crs_m() }),
        )
        .await,
    )
    .await;
    assert_eq!(version.status, StatusCode::OK, "{:?}", version.body);
    assert_eq!(version.body["version_no"], 1);
    assert_eq!(version.body["source_format"], "probe-vec");
    // No human note on a version (ADR-065): the row says who published it and
    // where it came from.
    assert!(
        version.body.get("description").is_none(),
        "{:?}",
        version.body
    );
    assert_eq!(version.body["created_by_name"], common::admin_username());
    assert!(version.body["restored_from"].is_null());
    let extent = &version.body["extent"];
    assert!(
        (extent["max_x"].as_f64().unwrap() - 10.0).abs() < 1e-9,
        "{extent}"
    );
    assert!(
        (extent["max_y"].as_f64().unwrap() - 6.0).abs() < 1e-9,
        "{extent}"
    );
    assert_eq!(version.body["layer_mapping"][0]["entity_count"], 4);
    assert_eq!(version.body["layer_mapping"][1]["entity_count"], 1);
    assert!(version.body["tile_count"].as_i64().unwrap() > 0);

    // What the editor opens is exactly what it published.
    let version_id = version.body["id"].as_str().unwrap();
    let source = common::admin_request(
        &app,
        "GET",
        &format!("/api/v1/maps/{map_id}/versions/{version_id}/source"),
        None,
        None,
    )
    .await;
    assert_eq!(source.status, StatusCode::OK, "{:?}", source.body);
    assert_eq!(source.body["source"], vector_document());
    assert_eq!(source.body["crs"]["rotation_deg"], 0.0);
    assert_eq!(source.body["source_format"], "probe-vec");

    // Publishing the same document again is "nothing changed" (409); a dangling
    // layer index is a 422.
    let again = publish_vector(
        &app,
        map_id,
        json!({ "source": vector_document(), "crs": crs_m() }),
    )
    .await;
    assert_eq!(again.status, StatusCode::CONFLICT, "{:?}", again.body);
    let dangling = publish_vector(
        &app,
        map_id,
        json!({ "source": { "layers": [{ "name": "a", "semantic": "drawing" }],
                            "segments": [{ "layer": 3, "x1": 0.0, "y1": 0.0, "x2": 1.0, "y2": 1.0 }] },
                "crs": crs_m() }),
    )
    .await;
    assert_eq!(
        dangling.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{:?}",
        dangling.body
    );

    let _ = tokio::fs::remove_dir_all(version.body["storage_path"].as_str().unwrap()).await;
    cleanup(&pool, map_id).await;
}

#[tokio::test]
async fn a_blank_background_is_a_frame_of_the_given_size() {
    let Some(Fixture { app, pool }) = common::fixture().await else {
        return;
    };
    let map_id = create_map(&app, "bg-blank").await;

    let rejected = common::admin_request(
        &app,
        "POST",
        &format!("/api/v1/maps/{map_id}/versions/blank"),
        Some(json!({ "width_m": 0.0, "height_m": 12.0 })),
        None,
    )
    .await;
    assert_eq!(
        rejected.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{:?}",
        rejected.body
    );

    let version = wait_for_version(
        &app,
        map_id,
        common::admin_request(
            &app,
            "POST",
            &format!("/api/v1/maps/{map_id}/versions/blank"),
            Some(json!({ "width_m": 24.0, "height_m": 12.0 })),
            None,
        )
        .await,
    )
    .await;
    assert_eq!(version.status, StatusCode::OK, "{:?}", version.body);
    assert_eq!(version.body["source_format"], "probe-vec");
    let extent = &version.body["extent"];
    assert!(
        (extent["max_x"].as_f64().unwrap() - 24.0).abs() < 1e-9,
        "{extent}"
    );
    assert!(
        (extent["max_y"].as_f64().unwrap() - 12.0).abs() < 1e-9,
        "{extent}"
    );
    assert_eq!(version.body["layer_mapping"][0]["layer"], "frame");
    assert_eq!(version.body["layer_mapping"][0]["entity_count"], 4);

    let _ = tokio::fs::remove_dir_all(version.body["storage_path"].as_str().unwrap()).await;
    cleanup(&pool, map_id).await;
}

#[tokio::test]
async fn restoring_an_older_version_republishes_it_as_the_newest_and_shares_its_assets() {
    let Some(Fixture { app, pool }) = common::fixture().await else {
        return;
    };
    let map_id = create_map(&app, "bg-restore").await;

    let v1 = wait_for_version(
        &app,
        map_id,
        publish_vector(
            &app,
            map_id,
            json!({ "source": vector_document(), "crs": crs_m() }),
        )
        .await,
    )
    .await;
    let mut moved = vector_document();
    moved["segments"][4]["y1"] = json!(4.0);
    moved["segments"][4]["y2"] = json!(4.0);
    let v2 = wait_for_version(
        &app,
        map_id,
        publish_vector(&app, map_id, json!({ "source": moved, "crs": crs_m() })).await,
    )
    .await;
    assert_eq!(v2.body["version_no"], 2);
    let v1_id = v1.body["id"].as_str().unwrap();
    let v2_id = v2.body["id"].as_str().unwrap();

    // The newest cannot be "restored" — there is nothing to go back to.
    let noop = common::admin_request(
        &app,
        "POST",
        &format!("/api/v1/maps/{map_id}/versions/{v2_id}/restore"),
        None,
        None,
    )
    .await;
    assert_eq!(noop.status, StatusCode::CONFLICT, "{:?}", noop.body);

    // Restore v1: a v3 with v1's content, and v1 · v2 untouched.
    let v3 = common::admin_request(
        &app,
        "POST",
        &format!("/api/v1/maps/{map_id}/versions/{v1_id}/restore"),
        None,
        None,
    )
    .await;
    assert_eq!(v3.status, StatusCode::CREATED, "{:?}", v3.body);
    assert_eq!(v3.body["version_no"], 3);
    assert_eq!(v3.body["content_hash"], v1.body["content_hash"]);
    assert_eq!(v3.body["storage_path"], v1.body["storage_path"]);
    // Origin is a field, not a note: the restore names the version it copied.
    assert_eq!(v3.body["restored_from"], 1);
    assert!(v1.body["restored_from"].is_null());
    assert_eq!(v3.body["created_by_name"], common::admin_username());
    assert_ne!(v3.body["id"], v1.body["id"]);
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM map_versions WHERE map_id = $1")
        .bind(map_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 3, "restore adds a row, it never rewrites one");

    // Its source reads back as v1's document.
    let v3_id = v3.body["id"].as_str().unwrap();
    let source = common::admin_request(
        &app,
        "GET",
        &format!("/api/v1/maps/{map_id}/versions/{v3_id}/source"),
        None,
        None,
    )
    .await;
    assert_eq!(source.body["source"], vector_document());

    // Deleting v1 leaves the shared assets in place for v3.
    let shared_dir = v1.body["storage_path"].as_str().unwrap().to_owned();
    let removed = common::admin_request(
        &app,
        "DELETE",
        &format!("/api/v1/maps/{map_id}/versions/{v1_id}"),
        None,
        None,
    )
    .await;
    assert_eq!(removed.status, StatusCode::NO_CONTENT, "{:?}", removed.body);
    assert!(
        std::path::Path::new(&shared_dir).exists(),
        "assets shared with the restored copy must survive the older row"
    );

    for path in [
        shared_dir.as_str(),
        v2.body["storage_path"].as_str().unwrap(),
    ] {
        let _ = tokio::fs::remove_dir_all(path).await;
    }
    cleanup(&pool, map_id).await;
}

#[tokio::test]
async fn a_dxf_version_answers_its_parsed_source_and_a_rotated_crs_turns_the_extent() {
    let Some(Fixture { app, pool }) = common::fixture().await else {
        return;
    };
    let map_id = create_map(&app, "bg-dxf-source-rotation").await;

    let (_, staged) = stage(&app, "site-plan.dxf", &drawing(None)).await;
    let version = publish_and_wait(
        &app,
        map_id,
        json!({
            "import_id": staged["import_id"],
            "source_filename": "site-plan.dxf",
            "layer_mapping": [{ "layer": "WALLS", "semantic": "structure" }],
            "crs": { "unit_scale": 0.001, "origin_x": 0.0, "origin_y": 0.0,
                     "y_axis_down": false, "rotation_deg": 90.0 }

        }),
    )
    .await;
    assert_eq!(version.status, StatusCode::OK, "{:?}", version.body);
    // 10 m × 6 m turned a quarter: 6 m wide, 10 m tall.
    let extent = &version.body["extent"];
    let width = extent["max_x"].as_f64().unwrap() - extent["min_x"].as_f64().unwrap();
    let height = extent["max_y"].as_f64().unwrap() - extent["min_y"].as_f64().unwrap();
    assert!(
        (width - 6.0).abs() < 1e-6 && (height - 10.0).abs() < 1e-6,
        "{extent}"
    );
    assert_eq!(version.body["crs"]["rotation_deg"], 90.0);

    // The DXF's source is parsed on demand, layer semantics re-attached.
    let version_id = version.body["id"].as_str().unwrap();
    let source = common::admin_request(
        &app,
        "GET",
        &format!("/api/v1/maps/{map_id}/versions/{version_id}/source"),
        None,
        None,
    )
    .await;
    assert_eq!(source.status, StatusCode::OK, "{:?}", source.body);
    assert_eq!(source.body["source_format"], "DXF");
    let layers = source.body["source"]["layers"].as_array().unwrap();
    let walls = layers
        .iter()
        .find(|l| l["name"] == "WALLS")
        .expect("WALLS layer");
    assert_eq!(walls["semantic"], "structure");
    let door = layers
        .iter()
        .find(|l| l["name"] == "A-DOOR")
        .expect("A-DOOR layer");
    assert_eq!(
        door["semantic"], "drawing",
        "unmapped layers read back as drawing"
    );
    assert_eq!(
        source.body["source"]["segments"].as_array().unwrap().len(),
        5
    );

    let _ = tokio::fs::remove_dir_all(version.body["storage_path"].as_str().unwrap()).await;
    cleanup(&pool, map_id).await;
}

/// Polls a `202 + job` reply until the job settles and answers the job row,
/// whether it completed or failed.
async fn settle_job(app: &Router, map_id: Uuid, accepted: &common::Reply) -> Value {
    assert_eq!(accepted.status, StatusCode::ACCEPTED, "{:?}", accepted.body);
    let job_id = accepted.body["id"].as_str().unwrap().to_owned();
    for _ in 0..600 {
        let job = common::admin_request(
            app,
            "GET",
            &format!("/api/v1/maps/{map_id}/version-jobs/{job_id}"),
            None,
            None,
        )
        .await;
        match job.body["status"].as_str().unwrap() {
            "completed" | "failed" => return job.body,
            _ => tokio::time::sleep(std::time::Duration::from_millis(20)).await,
        }
    }
    panic!("publish job never finished");
}

/// A vector document that differs from its siblings only by one reference line.
fn nth_document(n: u32) -> Value {
    let mut doc = vector_document();
    doc["segments"][4]["y1"] = json!(f64::from(n) * 0.5);
    doc["segments"][4]["y2"] = json!(f64::from(n) * 0.5);
    doc
}

/// Overlapping publishes of one background each get their own number: the
/// number is allocated under the map's row lock, not read before it.
#[tokio::test]
async fn overlapping_publishes_all_complete_with_distinct_numbers() {
    let Some(Fixture { app, pool }) = common::fixture().await else {
        return;
    };
    let map_id = create_map(&app, "bg-overlap").await;

    let (a, b, c, d) = tokio::join!(
        publish_vector(
            &app,
            map_id,
            json!({ "source": nth_document(1), "crs": crs_m() })
        ),
        publish_vector(
            &app,
            map_id,
            json!({ "source": nth_document(2), "crs": crs_m() })
        ),
        publish_vector(
            &app,
            map_id,
            json!({ "source": nth_document(3), "crs": crs_m() })
        ),
        publish_vector(
            &app,
            map_id,
            json!({ "source": nth_document(4), "crs": crs_m() })
        ),
    );
    let (ja, jb, jc, jd) = tokio::join!(
        settle_job(&app, map_id, &a),
        settle_job(&app, map_id, &b),
        settle_job(&app, map_id, &c),
        settle_job(&app, map_id, &d),
    );
    for job in [&ja, &jb, &jc, &jd] {
        assert_eq!(job["status"], "completed", "{job}");
    }
    let mut numbers: Vec<i32> =
        sqlx::query_scalar("SELECT version_no FROM map_versions WHERE map_id = $1")
            .bind(map_id)
            .fetch_all(&pool)
            .await
            .unwrap();
    numbers.sort_unstable();
    assert_eq!(numbers, vec![1, 2, 3, 4]);

    let dirs: Vec<String> =
        sqlx::query_scalar("SELECT DISTINCT storage_path FROM map_versions WHERE map_id = $1")
            .bind(map_id)
            .fetch_all(&pool)
            .await
            .unwrap();
    for dir in dirs {
        let _ = tokio::fs::remove_dir_all(dir).await;
    }
    cleanup(&pool, map_id).await;
}

/// Two identical publishes in flight both pass the synchronous duplicate check;
/// the check repeated under the lock lets only one of them record a version.
#[tokio::test]
async fn overlapping_identical_publishes_record_one_version() {
    let Some(Fixture { app, pool }) = common::fixture().await else {
        return;
    };
    let map_id = create_map(&app, "bg-overlap-same").await;

    let body = json!({ "source": nth_document(7), "crs": crs_m() });
    let (a, b) = tokio::join!(
        publish_vector(&app, map_id, body.clone()),
        publish_vector(&app, map_id, body.clone()),
    );
    // One of them may already be refused synchronously; the other must land.
    let mut completed = 0;
    for reply in [&a, &b] {
        if reply.status == StatusCode::CONFLICT {
            continue;
        }
        let job = settle_job(&app, map_id, reply).await;
        if job["status"] == "completed" {
            completed += 1;
        }
    }
    assert_eq!(completed, 1);
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM map_versions WHERE map_id = $1")
        .bind(map_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(rows, 1, "the same content must be recorded once");

    let dirs: Vec<String> =
        sqlx::query_scalar("SELECT DISTINCT storage_path FROM map_versions WHERE map_id = $1")
            .bind(map_id)
            .fetch_all(&pool)
            .await
            .unwrap();
    for dir in dirs {
        let _ = tokio::fs::remove_dir_all(dir).await;
    }
    cleanup(&pool, map_id).await;
}
