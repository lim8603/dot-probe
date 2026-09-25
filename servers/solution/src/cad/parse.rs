//! DXF parsing — layer inventory + drawable line segments (ADR-028).
//!
//! Scope is deliberately narrow: the background is a **visual bottom layer plus
//! a wall/structure classification**, not a full CAD kernel. We extract the
//! entity kinds that carry site outline information (lines, polylines, circles,
//! arcs) and count everything else so the operator can still see and classify
//! the layer it lives on.
//!
//! Determinism (ADR-026): layers are reported in name order and curves are
//! tessellated at a fixed angular step, so the same file always yields the same
//! segment list — which is what makes the published content hash stable.

use std::collections::HashMap;
use std::f64::consts::PI;

use dxf::Drawing;
use dxf::entities::EntityType;
use dxf::enums::Units;

use super::{CrsParams, Extent, LayerSemantic};

/// Angular step for tessellating circles and arcs, in degrees. Fixed (not
/// adaptive) so tessellation cannot vary with viewport, zoom, or crate version.
const ARC_STEP_DEGREES: f64 = 5.0;

/// Failure modes of [`parse_dxf`].
#[derive(Debug, thiserror::Error)]
pub enum CadError {
    /// The bytes are not a DXF the parser accepts.
    #[error("DXF parse failed: {0}")]
    Parse(String),
    /// Parsed, but carries no geometry we can place on a plane.
    #[error("drawing contains no drawable geometry (lines, polylines, circles or arcs)")]
    NoGeometry,
}

/// One source layer as reported to the import wizard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayerInfo {
    pub name: String,
    /// Every entity on the layer, drawable or not — a layer of pure text still
    /// has to be visible in the mapping table so it can be excluded.
    pub entity_count: u32,
    /// `#RRGGBB` swatch for the mapping table, from the layer's ACI colour.
    pub color: String,
}

/// Approximate an `AutoCAD` Color Index as `#RRGGBB` for the wizard swatch.
///
/// 1–9 are the well-known fixed entries. 10–249 follow ACI's own structure —
/// 24 hues of 10 shades — so deriving them from the index reproduces the
/// drawing's colour *families* without shipping the full 256-entry table. The
/// swatch is a visual aid for telling layers apart, not a colour-managed
/// rendition, and the published tiles never use it.
fn aci_to_hex(index: Option<u8>) -> String {
    let Some(index) = index else {
        return "#9e9e9e".to_owned();
    };
    let fixed = match index {
        0 | 7 => Some("#d0d0d0"), // by-block / white-or-black
        1 => Some("#ff0000"),
        2 => Some("#ffff00"),
        3 => Some("#00ff00"),
        4 => Some("#00ffff"),
        5 => Some("#0000ff"),
        6 => Some("#ff00ff"),
        8 => Some("#808080"),
        9 => Some("#c0c0c0"),
        250..=255 => Some("#787878"),
        _ => None,
    };
    if let Some(hex) = fixed {
        return hex.to_owned();
    }
    let offset = u32::from(index) - 10;
    let hue = (offset / 10) * 15; // 24 hue families, 15° apart
    let shade = offset % 10;
    // Even shades are the saturated pair, odd ones the lighter tint; value
    // steps down across the family the way the ACI ramp does.
    let value = 1.0 - f64::from(shade / 2) * 0.16;
    let saturation = if shade % 2 == 0 { 1.0 } else { 0.45 };
    hsv_to_hex(f64::from(hue), saturation, value)
}

fn hsv_to_hex(hue: f64, saturation: f64, value: f64) -> String {
    let position = hue / 60.0;
    let frac = position - position.floor();
    let dim = value * (1.0 - saturation);
    let falling = value * saturation.mul_add(-frac, 1.0);
    let rising = value * saturation.mul_add(frac - 1.0, 1.0);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "components are clamped to 0.0..=1.0 before scaling to a byte"
    )]
    let byte = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "hue is a small non-negative multiple of 15 derived from a u8"
    )]
    let sector = position.floor() as u32 % 6;
    let (red, green, blue) = match sector {
        0 => (value, rising, dim),
        1 => (falling, value, dim),
        2 => (dim, value, rising),
        3 => (dim, falling, value),
        4 => (rising, dim, value),
        _ => (value, dim, falling),
    };
    format!("#{:02x}{:02x}{:02x}", byte(red), byte(green), byte(blue))
}

/// A drawable straight segment in **source drawing units**.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Segment {
    /// Index into [`DxfDocument::layers`].
    pub layer: u32,
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
}

/// Parsed drawing: the layer inventory plus flattened geometry.
#[derive(Debug, Clone)]
pub struct DxfDocument {
    /// Sorted by name — stable regardless of the order the file lists them in.
    pub layers: Vec<LayerInfo>,
    pub segments: Vec<Segment>,
    /// Metre factor implied by the drawing's `$INSUNITS` header, when it
    /// declares one. `None` = unitless drawing; the operator picks the scale.
    pub detected_unit_scale: Option<f64>,
}

impl DxfDocument {
    /// Extent of the selected layers after CRS transformation, in metres.
    ///
    /// Returns `None` when nothing is selected (every layer excluded, or no
    /// geometry at all) — the caller turns that into a validation error rather
    /// than publishing an empty background.
    #[must_use]
    pub fn extent_for(&self, semantics: &[LayerSemantic], crs: &CrsParams) -> Option<Extent> {
        let mut extent: Option<Extent> = None;
        for segment in &self.segments {
            let Some(semantic) = semantics.get(segment.layer as usize) else {
                continue;
            };
            if !semantic.is_rendered() {
                continue;
            }
            let (x1, y1) = crs.apply(segment.x1, segment.y1);
            let (x2, y2) = crs.apply(segment.x2, segment.y2);
            for (x, y) in [(x1, y1), (x2, y2)] {
                if !x.is_finite() || !y.is_finite() {
                    continue;
                }
                extent = Some(match extent {
                    None => Extent {
                        min_x: x,
                        min_y: y,
                        max_x: x,
                        max_y: y,
                    },
                    Some(current) => Extent {
                        min_x: current.min_x.min(x),
                        min_y: current.min_y.min(y),
                        max_x: current.max_x.max(x),
                        max_y: current.max_y.max(y),
                    },
                });
            }
        }
        extent
    }
}

/// Parse DXF bytes into a layer inventory and flattened segments.
///
/// # Errors
///
/// Returns [`CadError::Parse`] when the bytes are not readable as DXF, and
/// [`CadError::NoGeometry`] when the drawing holds nothing placeable.
pub fn parse_dxf(bytes: &[u8]) -> Result<DxfDocument, CadError> {
    let mut cursor = std::io::Cursor::new(bytes);
    let drawing = Drawing::load(&mut cursor).map_err(|e| CadError::Parse(e.to_string()))?;

    // Layers are interned in first-seen order, then remapped to name order at
    // the end. Table-declared layers are interned first so an empty (but
    // declared) layer still shows up in the wizard.
    let mut ids: HashMap<String, u32> = HashMap::new();
    let mut names: Vec<String> = Vec::new();
    let mut counts: Vec<u32> = Vec::new();
    let mut colors: Vec<String> = Vec::new();
    let mut segments: Vec<Segment> = Vec::new();

    for layer in drawing.layers() {
        let id = intern(&mut ids, &mut names, &mut counts, &mut colors, &layer.name);
        colors[id as usize] = aci_to_hex(layer.color.index());
    }

    for entity in drawing.entities() {
        let layer = intern(
            &mut ids,
            &mut names,
            &mut counts,
            &mut colors,
            &entity.common.layer,
        );
        counts[layer as usize] = counts[layer as usize].saturating_add(1);
        push_geometry(&entity.specific, layer, &mut segments);
    }

    if segments.is_empty() {
        return Err(CadError::NoGeometry);
    }

    // Remap interning order -> name order. Sorting the *report* rather than the
    // parse order keeps the wizard table (and therefore the content hash input)
    // independent of how the authoring tool ordered the file.
    let mut order: Vec<u32> = (0..u32::try_from(names.len()).unwrap_or(u32::MAX)).collect();
    order.sort_by(|a, b| names[*a as usize].cmp(&names[*b as usize]));
    let mut remap = vec![0u32; names.len()];
    for (sorted_index, original) in order.iter().enumerate() {
        remap[*original as usize] = u32::try_from(sorted_index).unwrap_or(u32::MAX);
    }
    for segment in &mut segments {
        segment.layer = remap[segment.layer as usize];
    }
    let layers = order
        .iter()
        .map(|original| LayerInfo {
            name: names[*original as usize].clone(),
            entity_count: counts[*original as usize],
            color: colors[*original as usize].clone(),
        })
        .collect();

    Ok(DxfDocument {
        layers,
        segments,
        detected_unit_scale: unit_scale(drawing.header.default_drawing_units),
    })
}

/// Metre factor for a `$INSUNITS` value. Only the units a site drawing
/// realistically uses are mapped; anything else is treated as "operator picks".
fn unit_scale(units: Units) -> Option<f64> {
    match units {
        Units::Millimeters => Some(0.001),
        Units::Centimeters => Some(0.01),
        Units::Decimeters => Some(0.1),
        Units::Meters => Some(1.0),
        Units::Inches => Some(0.0254),
        Units::Feet => Some(0.3048),
        _ => None,
    }
}

fn intern(
    ids: &mut HashMap<String, u32>,
    names: &mut Vec<String>,
    counts: &mut Vec<u32>,
    colors: &mut Vec<String>,
    name: &str,
) -> u32 {
    if let Some(existing) = ids.get(name) {
        return *existing;
    }
    let id = u32::try_from(names.len()).unwrap_or(u32::MAX);
    ids.insert(name.to_owned(), id);
    names.push(name.to_owned());
    counts.push(0);
    // Layers that only appear on entities (never declared in the table) have no
    // colour of their own — neutral grey rather than a fabricated hue.
    colors.push("#9e9e9e".to_owned());
    id
}

/// Flatten one entity into straight segments. Unsupported kinds (text,
/// dimensions, hatches, splines, block inserts) contribute no geometry but were
/// already counted against their layer by the caller.
fn push_geometry(specific: &EntityType, layer: u32, out: &mut Vec<Segment>) {
    match specific {
        EntityType::Line(line) => {
            push_segment(out, layer, line.p1.x, line.p1.y, line.p2.x, line.p2.y);
        }
        EntityType::LwPolyline(polyline) => {
            let points: Vec<(f64, f64)> = polyline.vertices.iter().map(|v| (v.x, v.y)).collect();
            push_polyline(out, layer, &points, polyline.is_closed());
        }
        EntityType::Polyline(polyline) => {
            let points: Vec<(f64, f64)> = polyline
                .vertices()
                .map(|v| (v.location.x, v.location.y))
                .collect();
            push_polyline(out, layer, &points, polyline.is_closed());
        }
        EntityType::Circle(circle) => {
            push_arc(
                out,
                layer,
                circle.center.x,
                circle.center.y,
                circle.radius,
                0.0,
                360.0,
            );
        }
        EntityType::Arc(arc) => {
            push_arc(
                out,
                layer,
                arc.center.x,
                arc.center.y,
                arc.radius,
                arc.start_angle,
                arc.end_angle,
            );
        }
        _ => {}
    }
}

fn push_polyline(out: &mut Vec<Segment>, layer: u32, points: &[(f64, f64)], closed: bool) {
    for pair in points.windows(2) {
        push_segment(out, layer, pair[0].0, pair[0].1, pair[1].0, pair[1].1);
    }
    if closed && points.len() > 2 {
        let first = points[0];
        let last = points[points.len() - 1];
        push_segment(out, layer, last.0, last.1, first.0, first.1);
    }
}

/// Tessellate an arc (a circle is the 0°..360° case) at [`ARC_STEP_DEGREES`].
fn push_arc(
    out: &mut Vec<Segment>,
    layer: u32,
    cx: f64,
    cy: f64,
    radius: f64,
    start_deg: f64,
    end_deg: f64,
) {
    if !radius.is_finite() || radius <= 0.0 || !start_deg.is_finite() || !end_deg.is_finite() {
        return;
    }
    // DXF arcs run counter-clockwise from start to end, wrapping through 360°.
    // Folding into one turn bounds the chord count whatever angles a file
    // carries; a full turn (the circle's 0°..360°) stays a full turn.
    let sweep = match (end_deg - start_deg).rem_euclid(360.0) {
        s if s > 0.0 => s,
        _ if (end_deg - start_deg).abs() > 0.0 => 360.0,
        _ => 0.0,
    };
    let steps = (sweep / ARC_STEP_DEGREES).ceil().max(1.0);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "steps is a positive count of at most 360 / ARC_STEP_DEGREES"
    )]
    let steps = steps as u32;
    let mut previous: Option<(f64, f64)> = None;
    for step in 0..=steps {
        let angle = (start_deg + sweep * f64::from(step) / f64::from(steps)) * PI / 180.0;
        let point = (
            radius.mul_add(angle.cos(), cx),
            radius.mul_add(angle.sin(), cy),
        );
        if let Some((px, py)) = previous {
            push_segment(out, layer, px, py, point.0, point.1);
        }
        previous = Some(point);
    }
}

/// Push a segment, dropping non-finite and zero-length input. A degenerate
/// segment would contribute a NaN to the extent or an empty stroke to a tile.
fn push_segment(out: &mut Vec<Segment>, layer: u32, x1: f64, y1: f64, x2: f64, y2: f64) {
    if !(x1.is_finite() && y1.is_finite() && x2.is_finite() && y2.is_finite()) {
        return;
    }
    if (x1 - x2).abs() < f64::EPSILON && (y1 - y2).abs() < f64::EPSILON {
        return;
    }
    out.push(Segment {
        layer,
        x1,
        y1,
        x2,
        y2,
    });
}

#[cfg(test)]
mod tests {
    use super::{CadError, DxfDocument, parse_dxf};
    use crate::cad::{CrsParams, LayerSemantic};
    use dxf::entities::{Circle, Entity, EntityType, Line};
    use dxf::{Drawing, Point};

    /// Build a DXF in memory so the fixture is readable in the test itself
    /// rather than an opaque committed binary.
    fn fixture(entities: Vec<(&str, EntityType)>) -> Vec<u8> {
        let mut drawing = Drawing::new();
        for (layer, specific) in entities {
            let mut entity = Entity::new(specific);
            entity.common.layer = layer.to_owned();
            drawing.add_entity(entity);
        }
        let mut bytes = Vec::new();
        drawing.save(&mut bytes).expect("in-memory DXF save");
        bytes
    }

    fn line(x1: f64, y1: f64, x2: f64, y2: f64) -> EntityType {
        EntityType::Line(Line::new(Point::new(x1, y1, 0.0), Point::new(x2, y2, 0.0)))
    }

    fn parsed() -> DxfDocument {
        let bytes = fixture(vec![
            ("WALLS", line(0.0, 0.0, 1000.0, 0.0)),
            ("WALLS", line(1000.0, 0.0, 1000.0, 500.0)),
            ("A-DOOR", line(200.0, 0.0, 400.0, 0.0)),
            (
                "EQUIP",
                EntityType::Circle(Circle::new(Point::new(500.0, 250.0, 0.0), 50.0)),
            ),
        ]);
        parse_dxf(&bytes).expect("fixture parses")
    }

    #[test]
    fn layers_are_reported_in_name_order_with_entity_counts() {
        let doc = parsed();
        let names: Vec<&str> = doc.layers.iter().map(|l| l.name.as_str()).collect();
        // Sorted, not file order (WALLS was written first).
        assert_eq!(&names[..3], &["0", "A-DOOR", "EQUIP"]);
        let walls = doc
            .layers
            .iter()
            .find(|l| l.name == "WALLS")
            .expect("WALLS layer");
        assert_eq!(walls.entity_count, 2);
    }

    #[test]
    fn segment_layer_indices_follow_the_sorted_report() {
        let doc = parsed();
        let walls_index = doc
            .layers
            .iter()
            .position(|l| l.name == "WALLS")
            .and_then(|index| u32::try_from(index).ok())
            .expect("WALLS layer");
        let wall_segments = doc
            .segments
            .iter()
            .filter(|s| s.layer == walls_index)
            .count();
        assert_eq!(wall_segments, 2, "both wall lines keep their layer");
    }

    #[test]
    fn circles_are_tessellated_at_a_fixed_step() {
        let doc = parsed();
        let equip = doc
            .layers
            .iter()
            .position(|l| l.name == "EQUIP")
            .and_then(|index| u32::try_from(index).ok())
            .expect("EQUIP layer");
        let count = doc.segments.iter().filter(|s| s.layer == equip).count();
        // 360° / 5° = 72 chords — fixed, so the content hash cannot drift with
        // viewport or zoom.
        assert_eq!(count, 72);
    }

    /// Chords `push_arc` emits for one arc on layer 0.
    fn arc_chords(start_deg: f64, end_deg: f64) -> usize {
        let mut out = Vec::new();
        super::push_arc(&mut out, 0, 0.0, 0.0, 10.0, start_deg, end_deg);
        out.len()
    }

    #[test]
    fn an_arc_never_sweeps_more_than_one_turn() {
        // A malformed file can carry any angle; tessellation stays bounded.
        assert_eq!(arc_chords(0.0, 36_000.0), 72);
        assert_eq!(arc_chords(10.0, 500.0), 26); // 130° at 5°
        assert_eq!(arc_chords(0.0, 1e12), arc_chords(0.0, 1e12 % 360.0));
    }

    #[test]
    fn an_arc_with_a_non_finite_angle_is_dropped() {
        assert_eq!(arc_chords(0.0, f64::INFINITY), 0);
        assert_eq!(arc_chords(f64::NAN, 90.0), 0);
    }

    #[test]
    fn wrapping_and_empty_arcs_keep_their_shape() {
        assert_eq!(arc_chords(0.0, 360.0), 72);
        assert_eq!(arc_chords(350.0, 10.0), 4); // 20° through 0°
        assert_eq!(arc_chords(45.0, 45.0), 0);
    }

    #[test]
    fn parsing_is_reproducible() {
        // Same bytes -> same geometry, the premise of content addressing.
        let bytes = fixture(vec![("WALLS", line(0.0, 0.0, 10.0, 10.0))]);
        let first = parse_dxf(&bytes).expect("parses");
        let second = parse_dxf(&bytes).expect("parses");
        assert_eq!(first.segments, second.segments);
        assert_eq!(first.layers, second.layers);
    }

    #[test]
    fn geometry_free_drawing_is_rejected() {
        let bytes = fixture(vec![]);
        assert!(matches!(
            parse_dxf(&bytes),
            Err(CadError::NoGeometry | CadError::Parse(_))
        ));
    }

    #[test]
    fn checked_in_example_drawing_stays_parseable() {
        // `deploy/examples/auto-assembly-60x40.dxf` is a repo artifact
        // (regenerated by `--example gen_example_dxf`) — this pins the
        // asset and the parser to each other so neither drifts silently.
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../deploy/examples/auto-assembly-60x40.dxf"
        );
        let bytes = std::fs::read(path).expect("example drawing is checked in");
        let doc = parse_dxf(&bytes).expect("example drawing parses");

        // Drawn in metres — the wizard prefill must come out as ×1.0.
        assert_eq!(doc.detected_unit_scale, Some(1.0));

        // All three mapping buckets are represented; TEXT counts entities but
        // contributes no geometry (the wizard's "excluded" demonstration).
        for (name, has_geometry) in [("WALLS", true), ("EQUIP-FIX", true), ("TEXT", false)] {
            let index = doc
                .layers
                .iter()
                .position(|l| l.name == name)
                .unwrap_or_else(|| panic!("{name} layer present"));
            assert!(doc.layers[index].entity_count > 0, "{name} has entities");
            let with_geometry = doc.segments.iter().any(|s| s.layer as usize == index);
            assert_eq!(with_geometry, has_geometry, "{name} geometry");
        }

        // The outer wall fixes the extent at exactly 60 × 40 m.
        let (mut max_x, mut max_y) = (f64::MIN, f64::MIN);
        for s in &doc.segments {
            max_x = max_x.max(s.x1).max(s.x2);
            max_y = max_y.max(s.y1).max(s.y2);
        }
        assert!((max_x - 60.0).abs() < 1e-9 && (max_y - 40.0).abs() < 1e-9);
    }

    #[test]
    fn extent_covers_only_rendered_layers() {
        let doc = parsed();
        let crs = CrsParams {
            unit_scale: 0.001,
            origin_x: 0.0,
            origin_y: 0.0,
            y_axis_down: false,
            rotation_deg: 0.0,
        };
        // Everything in.
        let all: Vec<LayerSemantic> = doc
            .layers
            .iter()
            .map(|_| LayerSemantic::Structure)
            .collect();
        let full = doc.extent_for(&all, &crs).expect("has extent");
        assert!((full.max_x - 1.0).abs() < 1e-9, "1000 mm -> 1 m");

        // Excluding every layer leaves nothing to publish.
        let none: Vec<LayerSemantic> = doc.layers.iter().map(|_| LayerSemantic::Excluded).collect();
        assert!(doc.extent_for(&none, &crs).is_none());
    }
}
