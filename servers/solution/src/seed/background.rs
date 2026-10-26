//! A seed's background drawing: the building's walls, its column grid and
//! the equipment outlines, written as the DXF a person would import, then
//! read back by the import's own parser so the gate sees the walls a
//! published background would give it.
//!
//! Walls and columns are structure, outlines are drawing, labels are left
//! out: the semantics a person picks in the import wizard. A column standing
//! where a robot's body passes or inside equipment is left out of the grid,
//! since a real plant is laid out around its columns. Layer names are the
//! product's own, not a published standard's. See ADR-100.

use dxf::entities::{Entity, EntityType, LwPolyline, Text};
use dxf::enums::{AcadVersion, Units};
use dxf::{Drawing, LwPolylineVertex, Point};

use super::layout::{PlacedKind, Site};
use super::net::xy;
use crate::cad::LayerSemantic;
use crate::cad::parse::parse_dxf;
use probe_world::nurbs::DEFAULT_POLYLINE_TOLERANCE_M;

/// Walls of the building.
pub const WALL: &str = "PRB-WALL";
/// Structural columns.
pub const COLUMN: &str = "PRB-COLUMN";
/// Equipment and block outlines.
pub const OUTLINE: &str = "PRB-OUTLINE";
/// Names of zones and equipment.
pub const LABEL: &str = "PRB-LABEL";

/// The semantic each layer is imported with.
pub const SEMANTICS: [(&str, LayerSemantic); 4] = [
    (WALL, LayerSemantic::Structure),
    (COLUMN, LayerSemantic::Structure),
    (OUTLINE, LayerSemantic::Drawing),
    (LABEL, LayerSemantic::Excluded),
];

/// The drawing's fingerprint and version ids: the same for every seed, as its
/// bytes must be.
const FINGERPRINT: u128 = 0x5eed_0000_0000_4000_8000_0000_0000_0dfa;
/// The header's dates, as a Julian day: 2026-01-01.
const FIXED_DATE: &str = "2461041.5";
const DATE_VARIABLES: [&str; 4] = ["$TDCREATE", "$TDUCREATE", "$TDUPDATE", "$TDUUPDATE"];

/// What sets the building's frame out, in metres.
#[derive(Debug, Clone, Copy)]
pub struct Frame {
    /// Between columns along the building's length.
    pub column_pitch: f64,
    /// Between column lines across its width, nominally; the width is split
    /// into the nearest whole number of spans.
    pub column_span: f64,
    /// A column's side.
    pub column_size: f64,
    /// Kept between a column and an equipment outline.
    pub column_clearance: f64,
    pub wall_thickness: f64,
}

/// The drawing and what the import reads from it.
#[derive(Debug)]
pub struct Background {
    pub dxf: Vec<u8>,
    /// Structure segments in site metres, as the gate reads a published
    /// background's.
    pub walls: Vec<[[f64; 2]; 2]>,
    /// Drawing segments, as the import reads them.
    pub outlines: Vec<[[f64; 2]; 2]>,
    pub columns: usize,
    /// Where the columns stand, `[x0, y0, x1, y1]`.
    pub column_rects: Vec<[f64; 4]>,
    /// Grid places left empty because a robot passes or equipment stands there.
    pub columns_left_out: usize,
    /// Entities per layer, by name, as the import counts them.
    pub layers: Vec<(String, u32)>,
}

/// Draws the background of `site` and reads it back.
///
/// # Errors
/// The drawing could not be written, or the import could not read it back:
/// either is a defect of the generator, not of the spec.
#[allow(
    clippy::too_many_lines,
    reason = "one drawing, layer by layer, then read back"
)]
#[allow(
    clippy::many_single_char_names,
    reason = "the geometry reads as its formulas: `w` and `h` the building, `x` and `y` a column"
)]
pub fn draw(site: &Site, frame: Frame) -> Result<Background, String> {
    let mut drawing = Drawing::new();
    // `$INSUNITS` is written only from this version on.
    drawing.header.version = AcadVersion::R2013;
    drawing.header.default_drawing_units = Units::Meters;
    drawing.header.fingerprint_guid = uuid::Uuid::from_u128(FINGERPRINT);
    drawing.header.version_guid = uuid::Uuid::from_u128(FINGERPRINT);
    let (w, h) = (site.width, site.height);
    let t = frame.wall_thickness;
    let mut openings: Vec<[f64; 2]> = site
        .equipment
        .iter()
        .filter(|e| e.kind == PlacedKind::Exit)
        .map(|e| [e.rect[1], e.rect[3]])
        .collect();
    openings.sort_by(|a, b| a[0].total_cmp(&b[0]));
    wall(&mut drawing, [0.0, 0.0, w, h], &openings);
    wall(&mut drawing, [-t, -t, w + t, h + t], &openings);
    for &[y0, y1] in &openings {
        line(&mut drawing, WALL, [w, y0], [w + t, y0]);
        line(&mut drawing, WALL, [w, y1], [w + t, y1]);
    }

    // A robot's body reaches half the widest model's width from a link.
    let reach = site.models.iter().map(|m| m.width).fold(0.0, f64::max) / 2.0;
    let half = frame.column_size / 2.0;
    let links: Vec<Vec<[f64; 2]>> = site
        .graph
        .links
        .iter()
        .map(|((a, b), edge)| {
            edge.curve.as_ref().map_or_else(
                || vec![xy(*a), xy(*b)],
                |c| {
                    c.polyline(DEFAULT_POLYLINE_TOLERANCE_M)
                        .iter()
                        .map(|s| [s.x, s.y])
                        .collect()
                },
            )
        })
        .collect();
    let spans = (h / frame.column_span).round().max(1.0);
    let mut columns = 0;
    let mut column_rects = Vec::new();
    let mut left_out = 0;
    let mut k = 1.0;
    while k < spans {
        let y = h * k / spans;
        let mut x = frame.column_pitch;
        while x < w - half {
            let clear = links.iter().all(|line| {
                line.windows(2)
                    .all(|s| distance(x, y, s[0], s[1]) > reach + half * std::f64::consts::SQRT_2)
            }) && site.equipment.iter().all(|e| {
                let keep = half + frame.column_clearance;
                x + keep < e.rect[0]
                    || x - keep > e.rect[2]
                    || y + keep < e.rect[1]
                    || y - keep > e.rect[3]
            });
            if clear {
                rect(
                    &mut drawing,
                    COLUMN,
                    [x - half, y - half, x + half, y + half],
                );
                columns += 1;
                column_rects.push([x - half, y - half, x + half, y + half]);
            } else {
                left_out += 1;
            }
            x += frame.column_pitch;
        }
        k += 1.0;
    }

    for e in &site.equipment {
        rect(&mut drawing, OUTLINE, e.rect);
        if e.kind != PlacedKind::Charger {
            label(&mut drawing, e.rect, &e.id);
        }
    }
    for block in &site.blocks {
        rect(&mut drawing, OUTLINE, block.rect);
    }
    for strip in &site.strips {
        label(
            &mut drawing,
            [strip.x0, h - 3.0, strip.x1, h - 1.0],
            &strip.code,
        );
    }

    let mut dxf = Vec::new();
    drawing
        .save(&mut dxf)
        .map_err(|e| format!("the background could not be written: {e}"))?;
    let dxf = fix_dates(&dxf)?;
    let doc = parse_dxf(&dxf).map_err(|e| format!("the import cannot read the background: {e}"))?;
    let semantic: Vec<LayerSemantic> = doc
        .layers
        .iter()
        .map(|layer| {
            SEMANTICS
                .iter()
                .find(|(name, _)| *name == layer.name)
                .map_or(LayerSemantic::default_for_unmapped(), |(_, s)| *s)
        })
        .collect();
    let on = |kind: LayerSemantic| -> Vec<[[f64; 2]; 2]> {
        doc.segments
            .iter()
            .filter(|s| semantic.get(s.layer as usize) == Some(&kind))
            .map(|s| [[s.x1, s.y1], [s.x2, s.y2]])
            .collect()
    };
    let walls = on(LayerSemantic::Structure);
    let outlines = on(LayerSemantic::Drawing);
    Ok(Background {
        dxf,
        walls,
        outlines,
        columns,
        column_rects,
        columns_left_out: left_out,
        layers: doc
            .layers
            .iter()
            .filter(|l| l.entity_count > 0)
            .map(|l| (l.name.clone(), l.entity_count))
            .collect(),
    })
}

/// Sets the header's creation and update dates to [`FIXED_DATE`]. The writer
/// takes them from the clock, and the local ones from the machine's time
/// zone history, so neither a second run nor another machine would give the
/// same bytes.
fn fix_dates(dxf: &[u8]) -> Result<Vec<u8>, String> {
    let text = std::str::from_utf8(dxf).map_err(|e| format!("the background is not text: {e}"))?;
    let mut lines: Vec<&str> = text.split("\r\n").collect();
    let mut fixed = 0;
    // A variable's name, its group code, then its value.
    for i in 0..lines.len().saturating_sub(2) {
        if DATE_VARIABLES.contains(&lines[i]) {
            lines[i + 2] = FIXED_DATE;
            fixed += 1;
        }
    }
    if fixed != DATE_VARIABLES.len() {
        return Err(format!(
            "the background's header has {fixed} of its {} dates",
            DATE_VARIABLES.len()
        ));
    }
    Ok(lines.join("\r\n").into_bytes())
}

fn add(drawing: &mut Drawing, layer: &str, specific: EntityType) {
    let mut entity = Entity::new(specific);
    layer.clone_into(&mut entity.common.layer);
    drawing.add_entity(entity);
}

/// A closed axis-aligned rectangle `[x0, y0, x1, y1]`.
fn rect(drawing: &mut Drawing, layer: &str, r: [f64; 4]) {
    let mut polyline = LwPolyline::default();
    for (x, y) in [(r[0], r[1]), (r[2], r[1]), (r[2], r[3]), (r[0], r[3])] {
        polyline.vertices.push(LwPolylineVertex {
            x,
            y,
            ..Default::default()
        });
    }
    polyline.set_is_closed(true);
    add(drawing, layer, EntityType::LwPolyline(polyline));
}

/// One face of the building's wall around `r`, open on its east side across
/// each of `openings` (`[y0, y1]`, sorted): closed when there are none.
fn wall(drawing: &mut Drawing, r: [f64; 4], openings: &[[f64; 2]]) {
    let (Some(first), Some(last)) = (openings.first(), openings.last()) else {
        rect(drawing, WALL, r);
        return;
    };
    let mut polyline = LwPolyline::default();
    for (x, y) in [
        (r[2], last[1]),
        (r[2], r[3]),
        (r[0], r[3]),
        (r[0], r[1]),
        (r[2], r[1]),
        (r[2], first[0]),
    ] {
        polyline.vertices.push(LwPolylineVertex {
            x,
            y,
            ..Default::default()
        });
    }
    add(drawing, WALL, EntityType::LwPolyline(polyline));
    for pair in openings.windows(2) {
        line(drawing, WALL, [r[2], pair[0][1]], [r[2], pair[1][0]]);
    }
}

/// An open two-point polyline from `a` to `b`.
fn line(drawing: &mut Drawing, layer: &str, a: [f64; 2], b: [f64; 2]) {
    let mut polyline = LwPolyline::default();
    for [x, y] in [a, b] {
        polyline.vertices.push(LwPolylineVertex {
            x,
            y,
            ..Default::default()
        });
    }
    add(drawing, layer, EntityType::LwPolyline(polyline));
}

/// A name in the middle of `r`, sized to the box.
fn label(drawing: &mut Drawing, r: [f64; 4], value: &str) {
    let height = ((r[3] - r[1]) / 4.0).clamp(0.5, 1.5);
    let text = Text {
        value: value.to_owned(),
        location: Point::new(r[0] + 0.5, f64::midpoint(r[1], r[3]), 0.0),
        text_height: height,
        ..Default::default()
    };
    add(drawing, LABEL, EntityType::Text(text));
}

/// Distance from `(x, y)` to the piece `a`–`b`.
#[allow(
    clippy::many_single_char_names,
    reason = "the point, the piece's ends and the foot of the perpendicular"
)]
fn distance(x: f64, y: f64, a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx.mul_add(dx, dy * dy);
    let t = if len2 == 0.0 {
        0.0
    } else {
        ((x - a[0]).mul_add(dx, (y - a[1]) * dy) / len2).clamp(0.0, 1.0)
    };
    let (fx, fy) = (t.mul_add(dx, a[0]), t.mul_add(dy, a[1]));
    (x - fx).hypot(y - fy)
}
