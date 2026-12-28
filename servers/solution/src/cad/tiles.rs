//! Tile-pyramid rasterization (ADR-028 §4, `ui_spec` §5.2).
//!
//! The pyramid is **sparse**: site drawings are mostly empty space, so only
//! tiles a segment actually crosses are rendered and stored. Missing tiles are
//! consumed as transparent by the client, not as errors.
//!
//! The resolution ladder is the same one the editor view derives in
//! `client/src/features/layout/mapProjection.ts` — `base = max(w, h) / 256`,
//! halving per level. Both sides deriving it from the published extent is what
//! keeps the tile grid and the view zoom steps from drifting apart.
//!
//! Pure module (ADR-026): geometry in, PNG bytes out. No filesystem here.

use std::collections::BTreeMap;

use tiny_skia::{LineCap, Paint, PathBuilder, Pixmap, Stroke, Transform};

use super::{CrsParams, Extent, LayerSemantic};

/// Tile edge in pixels (`ui_spec` §5.2).
pub const TILE_SIZE: u32 = 256;

/// Deepest pyramid level the ladder allows, i.e. z0..=z9 (ADR-023).
pub const MAX_ZOOM: u32 = 9;

/// Ground resolution the deepest rendered level aims for, in metres per pixel.
///
/// 1 cm/px is the density a site CAD actually carries (`mapProjection.ts`
/// records the 80k×60k @ 1px=1cm reference drawing). Rendering past it multiplies
/// tile count by 4 per level for no additional detail — the client over-zooms
/// the deepest published level instead.
pub const TARGET_GROUND_RESOLUTION_M: f64 = 0.01;

/// Upper bound on tiles rendered for one background version.
///
/// A guard, not a target: the sparse pyramid for a normal site plan lands far
/// below it. When a drawing would exceed the budget the pyramid stops at the
/// last level that fits and the published `tile_max_zoom` records where it
/// stopped — the client then simply has no tiles past that zoom (transparent),
/// rather than the publish request running unbounded.
pub const TILE_BUDGET: usize = 20_000;

/// Structure (wall) stroke — dark, heavier: it is the load-bearing information.
const STRUCTURE_COLOR: (u8, u8, u8, u8) = (0x1f, 0x2a, 0x37, 0xff);
const STRUCTURE_WIDTH: f32 = 2.0;
/// Visual-only linework — lighter so walls stay readable on top of it.
const DRAWING_COLOR: (u8, u8, u8, u8) = (0x8a, 0x94, 0xa6, 0xff);
const DRAWING_WIDTH: f32 = 1.0;

/// A segment already transformed into site metres and classified.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlacedSegment {
    pub semantic: LayerSemantic,
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
}

/// One rendered tile. `png` is a full 256×256 RGBA PNG.
#[derive(Debug, Clone)]
pub struct RenderedTile {
    pub z: u32,
    pub x: u32,
    pub y: u32,
    pub png: Vec<u8>,
}

/// Result of rasterizing a background version.
#[derive(Debug, Clone)]
pub struct Pyramid {
    pub tiles: Vec<RenderedTile>,
    /// Deepest level actually rendered — equals [`MAX_ZOOM`] unless the tile
    /// budget cut the pyramid short.
    pub max_zoom: u32,
}

/// Metres per pixel at z0: the longer site axis spans exactly one tile.
#[must_use]
pub fn base_resolution(extent: &Extent) -> f64 {
    let longest = extent.width().max(extent.height());
    longest / f64::from(TILE_SIZE)
}

/// Metres per pixel at `zoom`.
#[must_use]
pub fn resolution_at(extent: &Extent, zoom: u32) -> f64 {
    base_resolution(extent) / f64::from(1u32 << zoom)
}

/// Deepest level worth rendering for this site: the first whose resolution
/// reaches [`TARGET_GROUND_RESOLUTION_M`], capped at [`MAX_ZOOM`].
///
/// A small site therefore publishes a shallow pyramid (a 10 m cell needs 3
/// levels) while a full plant reaches the cap — depth follows the drawing
/// instead of being a fixed cost per import.
#[must_use]
pub fn target_max_zoom(extent: &Extent) -> u32 {
    let base = base_resolution(extent);
    if !base.is_finite() || base <= TARGET_GROUND_RESOLUTION_M {
        return 0;
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the ratio is finite and > 1 here, and the result is clamped to MAX_ZOOM"
    )]
    let levels = (base / TARGET_GROUND_RESOLUTION_M).log2().ceil() as u32;
    levels.min(MAX_ZOOM)
}

/// Rasterize the sparse pyramid for `segments` over `extent`, up to `max_zoom`
/// (use [`target_max_zoom`] unless you are deliberately capping depth).
///
/// Excluded segments are expected to be filtered out by the caller; any that
/// slip through are ignored here too.
#[must_use]
pub fn render_pyramid(segments: &[PlacedSegment], extent: &Extent, max_zoom: u32) -> Pyramid {
    let mut tiles = Vec::new();
    let mut max_zoom_rendered = 0;

    for zoom in 0..=max_zoom.min(MAX_ZOOM) {
        let resolution = resolution_at(extent, zoom);
        if !resolution.is_finite() || resolution <= 0.0 {
            break;
        }
        let span = resolution * f64::from(TILE_SIZE);
        let grid = grid_dimensions(extent, span);

        // Which segments touch which tile. BTreeMap so the render order (and
        // therefore the emitted tile order) is deterministic.
        let mut occupied: BTreeMap<(u32, u32), Vec<usize>> = BTreeMap::new();
        for (index, segment) in segments.iter().enumerate() {
            if !segment.semantic.is_rendered() {
                continue;
            }
            for_each_tile_crossed(segment, extent, span, grid, |tile| {
                occupied.entry(tile).or_default().push(index);
            });
        }

        if tiles.len() + occupied.len() > TILE_BUDGET {
            // Stop *before* this level so the published max_zoom describes a
            // complete ladder rather than a half-rendered one.
            break;
        }

        for ((tile_x, tile_y), members) in occupied {
            if let Some(png) = render_tile(segments, &members, extent, zoom, tile_x, tile_y) {
                tiles.push(RenderedTile {
                    z: zoom,
                    x: tile_x,
                    y: tile_y,
                    png,
                });
            }
        }
        max_zoom_rendered = zoom;
    }

    Pyramid {
        tiles,
        max_zoom: max_zoom_rendered,
    }
}

/// Deepest level worth rendering for a raster source: the level whose ground
/// resolution reaches the image's own, capped by [`target_max_zoom`].
///
/// Past that point every level is pure upsampling — four times the tiles for
/// the same blur. The client over-zooms the deepest published level instead,
/// which is the same thing visually and free.
#[must_use]
pub fn raster_max_zoom(extent: &Extent, image_width: u32, image_height: u32) -> u32 {
    let native = (extent.width() / f64::from(image_width.max(1)))
        .min(extent.height() / f64::from(image_height.max(1)));
    let base = base_resolution(extent);
    if !native.is_finite() || native <= 0.0 || !base.is_finite() || base <= native {
        return 0;
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the ratio is finite and > 1 here, and the result is clamped to MAX_ZOOM"
    )]
    let levels = (base / native).log2().ceil() as u32;
    levels.min(target_max_zoom(extent))
}

/// Rasterize the pyramid for an image background (ADR-028 §7).
///
/// The picture is placed on the site plane **through the CRS** — scale, Y
/// orientation, rotation (ADR-064), origin — and each tile samples it
/// bilinearly under that transform. `extent` is the bounding box of the placed
/// picture (see `RasterImage::extent_for`); tiles the picture does not reach
/// stay unrendered, so a rotated or non-square site still produces a sparse
/// pyramid at its edges rather than bands of blank tiles.
#[must_use]
pub fn render_raster_pyramid(
    image: &Pixmap,
    extent: &Extent,
    crs: &CrsParams,
    max_zoom: u32,
) -> Pyramid {
    let mut tiles = Vec::new();
    let mut max_zoom_rendered = 0;

    for zoom in 0..=max_zoom.min(MAX_ZOOM) {
        let resolution = resolution_at(extent, zoom);
        if !resolution.is_finite() || resolution <= 0.0 {
            break;
        }
        let span = resolution * f64::from(TILE_SIZE);
        let (cols, rows) = grid_dimensions(extent, span);

        let level_tiles = (cols as usize).saturating_mul(rows as usize);
        if tiles.len() + level_tiles > TILE_BUDGET {
            // Stop before the level, as the vector path does, so the published
            // max_zoom always describes a complete ladder.
            break;
        }

        for tile_y in 0..rows {
            for tile_x in 0..cols {
                if let Some(png) = render_raster_tile(image, extent, crs, zoom, tile_x, tile_y) {
                    tiles.push(RenderedTile {
                        z: zoom,
                        x: tile_x,
                        y: tile_y,
                        png,
                    });
                }
            }
        }
        max_zoom_rendered = zoom;
    }

    Pyramid {
        tiles,
        max_zoom: max_zoom_rendered,
    }
}

/// Render one raster tile, or `None` when the picture does not reach it.
///
/// The affine that carries an image pixel `(u, v)` onto this tile's pixels is
/// the CRS (source → site metres) composed with the tile's own metre → pixel
/// mapping, so rotation and Y orientation fall out of one matrix instead of
/// being special-cased per axis.
fn render_raster_tile(
    image: &Pixmap,
    extent: &Extent,
    crs: &CrsParams,
    zoom: u32,
    tile_x: u32,
    tile_y: u32,
) -> Option<Vec<u8>> {
    let resolution = resolution_at(extent, zoom);
    if !resolution.is_finite() || resolution <= 0.0 {
        return None;
    }
    let span = resolution * f64::from(TILE_SIZE);
    let tile_origin_x = extent.min_x + f64::from(tile_x) * span;
    let tile_origin_y = extent.max_y - f64::from(tile_y) * span;

    // Site metres of an image pixel `(u, v)`:
    //   x = img_col_to_x·u + img_row_to_x·v + origin_x,  y = img_col_to_y·u + img_row_to_y·v + origin_y.
    let flip = if crs.y_axis_down { -1.0 } else { 1.0 };
    let (sin, cos) = crs.rotation_deg.to_radians().sin_cos();
    let img_col_to_x = crs.unit_scale * cos;
    let img_row_to_x = -flip * crs.unit_scale * sin;
    let img_col_to_y = crs.unit_scale * sin;
    let img_row_to_y = flip * crs.unit_scale * cos;
    // Tile pixels: px = (x - tile_origin_x) / res, py = (tile_origin_y - y) / res.
    let sx = img_col_to_x / resolution;
    let kx = img_row_to_x / resolution;
    let tx = (crs.origin_x - tile_origin_x) / resolution;
    let ky = -img_col_to_y / resolution;
    let sy = -img_row_to_y / resolution;
    let ty = (tile_origin_y - crs.origin_y) / resolution;
    if ![sx, kx, tx, ky, sy, ty].iter().all(|v| v.is_finite()) {
        return None;
    }

    // Where the picture lands in tile pixels — its four corners through the
    // affine. No overlap with the tile means nothing to draw.
    let (w, h) = (f64::from(image.width()), f64::from(image.height()));
    let corners = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)]
        .map(|(u, v)| (sx * u + kx * v + tx, ky * u + sy * v + ty));
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    );
    for (x, y) in corners {
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
    }
    let tile_pixels = f64::from(TILE_SIZE);
    if max_x <= 0.0 || max_y <= 0.0 || min_x >= tile_pixels || min_y >= tile_pixels {
        return None;
    }

    let mut pixmap = Pixmap::new(TILE_SIZE, TILE_SIZE)?;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "tile-local pixel coordinates; f32 is the rasterizer's own precision"
    )]
    let transform = Transform::from_row(
        sx as f32, ky as f32, kx as f32, sy as f32, tx as f32, ty as f32,
    );
    // The picture's outline under the same transform — filling it (rather
    // than the whole tile) keeps `SpreadMode::Pad` from smearing edge pixels
    // across the empty part of a rotated tile.
    let mut outline = PathBuilder::new();
    #[expect(
        clippy::cast_possible_truncation,
        reason = "tile-local pixel coordinates; f32 is the rasterizer's own precision"
    )]
    {
        outline.move_to(corners[0].0 as f32, corners[0].1 as f32);
        for (x, y) in &corners[1..] {
            outline.line_to(*x as f32, *y as f32);
        }
    }
    outline.close();
    let outline = outline.finish()?;
    let mut paint = Paint {
        shader: tiny_skia::Pattern::new(
            image.as_ref(),
            tiny_skia::SpreadMode::Pad,
            // Bilinear: a plan scaled down to a tile is otherwise a mess of
            // dropped pixels — thin printed lines vanish entirely at z0 — and
            // a rotated plan needs the interpolation to stay legible at all
            // (ADR-064).
            tiny_skia::FilterQuality::Bilinear,
            1.0,
            transform,
        ),
        ..Paint::default()
    };
    paint.anti_alias = true;
    pixmap.fill_path(
        &outline,
        &paint,
        tiny_skia::FillRule::Winding,
        Transform::identity(),
        None,
    );

    if pixmap.pixels().iter().all(|pixel| pixel.alpha() == 0) {
        return None;
    }
    pixmap.encode_png().ok()
}

/// Tile columns/rows covering the extent at the given tile span.
fn grid_dimensions(extent: &Extent, span: f64) -> (u32, u32) {
    let cols = (extent.width() / span).ceil().max(1.0);
    let rows = (extent.height() / span).ceil().max(1.0);
    (clamp_index(cols), clamp_index(rows))
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "value is a positive finite tile count; the clamp bounds it before the cast"
)]
fn clamp_index(value: f64) -> u32 {
    value.clamp(1.0, f64::from(u32::MAX >> 1)) as u32
}

/// Visit every tile the segment crosses (Amanatides–Woo grid traversal).
///
/// A bounding-box approximation would be catastrophic here: one site-length
/// diagonal at z9 has a bbox covering the whole grid, while the line itself
/// only touches ~one tile per column.
fn for_each_tile_crossed(
    segment: &PlacedSegment,
    extent: &Extent,
    span: f64,
    grid: (u32, u32),
    mut visit: impl FnMut((u32, u32)),
) {
    let (cols, rows) = grid;
    // Grid space: origin at the extent's top-left, +x right, +y down.
    let to_grid = |x: f64, y: f64| ((x - extent.min_x) / span, (extent.max_y - y) / span);
    let (gx1, gy1) = to_grid(segment.x1, segment.y1);
    let (gx2, gy2) = to_grid(segment.x2, segment.y2);
    if !(gx1.is_finite() && gy1.is_finite() && gx2.is_finite() && gy2.is_finite()) {
        return;
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "the span is a finite grid distance; the clamp bounds the result either way"
    )]
    let steps = ((gx2 - gx1).abs().max((gy2 - gy1).abs()).ceil() as i64).clamp(1, 1 << 20);
    // Sample densely enough that consecutive samples land in adjacent tiles,
    // then dedupe by only emitting on change (plus the 4-neighbourhood the
    // stroke half-width can bleed into is left to the next level's coverage —
    // strokes are 1-2 px against a 256 px tile).
    let mut last: Option<(u32, u32)> = None;
    for step in 0..=steps {
        #[expect(
            clippy::cast_precision_loss,
            reason = "steps is bounded by 2^20; f64 represents it exactly"
        )]
        let t = step as f64 / steps as f64;
        let gx = gx1 + (gx2 - gx1) * t;
        let gy = gy1 + (gy2 - gy1) * t;
        let Some(tile) = tile_index(gx, gy, cols, rows) else {
            continue;
        };
        if last != Some(tile) {
            visit(tile);
            last = Some(tile);
        }
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "negative and out-of-grid values are rejected before the cast"
)]
fn tile_index(gx: f64, gy: f64, cols: u32, rows: u32) -> Option<(u32, u32)> {
    if gx < 0.0 || gy < 0.0 {
        return None;
    }
    let tx = gx.floor() as u32;
    let ty = gy.floor() as u32;
    // A point exactly on the far edge belongs to the last tile, not one past it.
    let tx = tx.min(cols.saturating_sub(1));
    let ty = ty.min(rows.saturating_sub(1));
    if tx >= cols || ty >= rows {
        return None;
    }
    Some((tx, ty))
}

/// Render one tile, or `None` when nothing actually landed on it.
fn render_tile(
    segments: &[PlacedSegment],
    members: &[usize],
    extent: &Extent,
    zoom: u32,
    tile_x: u32,
    tile_y: u32,
) -> Option<Vec<u8>> {
    let resolution = resolution_at(extent, zoom);
    let span = resolution * f64::from(TILE_SIZE);
    let origin_x = extent.min_x + f64::from(tile_x) * span;
    let origin_y = extent.max_y - f64::from(tile_y) * span;

    let mut pixmap = Pixmap::new(TILE_SIZE, TILE_SIZE)?;

    // Two passes so structure always strokes over drawing linework regardless
    // of the order the segments appear in the source file.
    for (semantic, color, width) in [
        (LayerSemantic::Drawing, DRAWING_COLOR, DRAWING_WIDTH),
        (LayerSemantic::Structure, STRUCTURE_COLOR, STRUCTURE_WIDTH),
    ] {
        let mut builder = PathBuilder::new();
        let mut any = false;
        for index in members {
            let Some(segment) = segments.get(*index) else {
                continue;
            };
            if segment.semantic != semantic {
                continue;
            }
            let (px1, py1) = to_pixels(segment.x1, segment.y1, origin_x, origin_y, resolution);
            let (px2, py2) = to_pixels(segment.x2, segment.y2, origin_x, origin_y, resolution);
            builder.move_to(px1, py1);
            builder.line_to(px2, py2);
            any = true;
        }
        if !any {
            continue;
        }
        let Some(path) = builder.finish() else {
            continue;
        };
        let mut paint = Paint::default();
        paint.set_color_rgba8(color.0, color.1, color.2, color.3);
        paint.anti_alias = true;
        let stroke = Stroke {
            width,
            line_cap: LineCap::Round,
            ..Stroke::default()
        };
        pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }

    // Grid traversal is conservative — a segment can clip a tile's corner
    // without painting a single pixel. Those tiles must not be stored, or the
    // "sparse" pyramid quietly fills up with blanks.
    if pixmap.pixels().iter().all(|pixel| pixel.alpha() == 0) {
        return None;
    }
    pixmap.encode_png().ok()
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "tile-local pixel coordinates; f32 is the rasterizer's own precision"
)]
fn to_pixels(x: f64, y: f64, origin_x: f64, origin_y: f64, resolution: f64) -> (f32, f32) {
    (
        ((x - origin_x) / resolution) as f32,
        ((origin_y - y) / resolution) as f32,
    )
}

#[cfg(test)]
mod tests {
    use super::{
        Extent, LayerSemantic, MAX_ZOOM, PlacedSegment, TILE_SIZE, base_resolution, render_pyramid,
        resolution_at, target_max_zoom,
    };

    /// Depth used by tests that only care about structure, not ground detail —
    /// a full-depth pyramid is a rendering benchmark, not a unit test.
    const TEST_ZOOM: u32 = 3;

    fn square_site() -> Extent {
        Extent {
            min_x: 0.0,
            min_y: 0.0,
            max_x: 256.0,
            max_y: 256.0,
        }
    }

    fn wall(x1: f64, y1: f64, x2: f64, y2: f64) -> PlacedSegment {
        PlacedSegment {
            semantic: LayerSemantic::Structure,
            x1,
            y1,
            x2,
            y2,
        }
    }

    #[test]
    fn resolution_ladder_matches_the_client_derivation() {
        // client/src/features/layout/mapProjection.ts: base = max(w,h)/256,
        // halving per level. A mismatch here would misalign tiles and view.
        let extent = square_site();
        assert!((base_resolution(&extent) - 1.0).abs() < 1e-12);
        assert!((resolution_at(&extent, 0) - 1.0).abs() < 1e-12);
        assert!((resolution_at(&extent, 3) - 0.125).abs() < 1e-12);
    }

    #[test]
    fn z0_holds_the_whole_site_in_one_tile() {
        let pyramid = render_pyramid(&[wall(10.0, 10.0, 200.0, 200.0)], &square_site(), TEST_ZOOM);
        let z0: Vec<_> = pyramid.tiles.iter().filter(|t| t.z == 0).collect();
        assert_eq!(z0.len(), 1);
        assert_eq!((z0[0].x, z0[0].y), (0, 0));
        assert_eq!(pyramid.max_zoom, TEST_ZOOM);
    }

    #[test]
    fn pyramid_is_sparse_not_dense() {
        // A single diagonal at z3 spans an 8x8 grid = 64 possible tiles, but a
        // line only crosses the diagonal band. A dense pyramid would be the
        // bug this assertion guards against.
        let pyramid = render_pyramid(&[wall(0.0, 0.0, 256.0, 256.0)], &square_site(), TEST_ZOOM);
        let z3 = pyramid.tiles.iter().filter(|t| t.z == 3).count();
        assert!(z3 > 0 && z3 < 32, "expected a sparse band, got {z3} tiles");
    }

    #[test]
    fn depth_follows_site_size_not_a_fixed_cost() {
        // 256 m site: base 1 m/px -> ~7 halvings to reach 1 cm/px.
        assert_eq!(target_max_zoom(&square_site()), 7);
        // A 10 m cell needs far less depth...
        let small = Extent {
            min_x: 0.0,
            min_y: 0.0,
            max_x: 10.0,
            max_y: 10.0,
        };
        assert_eq!(target_max_zoom(&small), 2);
        // ...and a full plant saturates the ladder rather than exceeding it.
        let plant = Extent {
            min_x: 0.0,
            min_y: 0.0,
            max_x: 8000.0,
            max_y: 6000.0,
        };
        assert_eq!(target_max_zoom(&plant), MAX_ZOOM);
    }

    #[test]
    fn tiles_are_emitted_in_deterministic_order() {
        let segments = [
            wall(0.0, 0.0, 256.0, 256.0),
            wall(0.0, 256.0, 256.0, 0.0),
            PlacedSegment {
                semantic: LayerSemantic::Drawing,
                x1: 20.0,
                y1: 30.0,
                x2: 200.0,
                y2: 30.0,
            },
        ];
        let first = render_pyramid(&segments, &square_site(), TEST_ZOOM);
        let second = render_pyramid(&segments, &square_site(), TEST_ZOOM);
        let key = |p: &super::Pyramid| -> Vec<(u32, u32, u32)> {
            p.tiles.iter().map(|t| (t.z, t.x, t.y)).collect()
        };
        assert!(!first.tiles.is_empty(), "the fixture must render tiles");
        assert_eq!(key(&first), key(&second));
        for (a, b) in first.tiles.iter().zip(&second.tiles) {
            assert!(
                a.png == b.png,
                "tile {}/{}/{} differs between renders: byte-identical rendering is the \
                 premise of the content hash",
                a.z,
                a.x,
                a.y
            );
        }
    }

    #[test]
    fn excluded_segments_render_nothing() {
        let excluded = PlacedSegment {
            semantic: LayerSemantic::Excluded,
            x1: 0.0,
            y1: 0.0,
            x2: 256.0,
            y2: 256.0,
        };
        let pyramid = render_pyramid(&[excluded], &square_site(), TEST_ZOOM);
        assert!(pyramid.tiles.is_empty());
    }

    #[test]
    fn tiles_are_png_of_the_declared_size() {
        let pyramid = render_pyramid(&[wall(10.0, 10.0, 200.0, 200.0)], &square_site(), TEST_ZOOM);
        let tile = pyramid.tiles.first().expect("at least one tile");
        assert_eq!(&tile.png[1..4], b"PNG");
        let decoded = tiny_skia::Pixmap::decode_png(&tile.png).expect("valid png");
        assert_eq!(decoded.width(), TILE_SIZE);
        assert_eq!(decoded.height(), TILE_SIZE);
    }
}
