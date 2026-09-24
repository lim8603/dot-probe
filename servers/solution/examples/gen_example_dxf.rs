//! Example-site DXF generator.
//!
//! Emits the repo's canonical background drawing: an anonymized automotive
//! parts/assembly floor, 60 × 40 m, drawn in metres (`$INSUNITS` = Meters so
//! the import wizard prefill is ×1.0). Generated instead of sourced: a real
//! site drawing can't be checked in (records must stay anonymous) and a
//! licensed sample pins us to someone else's units and extent. Regenerate any
//! time — same input, same file.
//!
//! ```bash
//! cargo run -p probe-solution-server --example gen_example_dxf
//! # or an explicit output path:
//! cargo run -p probe-solution-server --example gen_example_dxf -- out.dxf
//! ```
//!
//! Layers exercise all three import-mapping buckets (ADR-028 wizard):
//! - `WALLS`  → structure (not drivable): outer wall, partition + door gaps, columns
//! - `EQUIP-FIX` → drawing (visual only): conveyors + U-return arc, line-side
//!   stations, racks, charging docks, shipping-dock marks
//! - `TEXT`   → excluded: area labels (no geometry contribution, counted by layer)
//!
//! The floor plan leaves a perimeter corridor and cross aisles on purpose —
//! the editor's route graph goes on top as a **loop** (milk-run circulation),
//! so planned paths bend through nodes and cycles exist.
// Developer-run example binary, not shipped: a panic here is the tool telling
// the person who ran it that the input was wrong.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use dxf::entities::{Arc, Circle, Entity, EntityType, Line, LwPolyline, Text};
use dxf::enums::{AcadVersion, Units};
use dxf::{Drawing, LwPolylineVertex, Point};

const WALLS: &str = "WALLS";
const EQUIP: &str = "EQUIP-FIX";
const TEXT: &str = "TEXT";

fn add(drawing: &mut Drawing, layer: &str, specific: EntityType) {
    let mut entity = Entity::new(specific);
    layer.clone_into(&mut entity.common.layer);
    drawing.add_entity(entity);
}

fn line(drawing: &mut Drawing, layer: &str, x1: f64, y1: f64, x2: f64, y2: f64) {
    add(
        drawing,
        layer,
        EntityType::Line(Line::new(Point::new(x1, y1, 0.0), Point::new(x2, y2, 0.0))),
    );
}

/// Axis-aligned closed rectangle as an `LwPolyline`.
fn rect(drawing: &mut Drawing, layer: &str, x0: f64, y0: f64, x1: f64, y1: f64) {
    let mut polyline = LwPolyline::default();
    for (x, y) in [(x0, y0), (x1, y0), (x1, y1), (x0, y1)] {
        polyline.vertices.push(LwPolylineVertex {
            x,
            y,
            ..Default::default()
        });
    }
    polyline.set_is_closed(true);
    add(drawing, layer, EntityType::LwPolyline(polyline));
}

fn circle(drawing: &mut Drawing, layer: &str, cx: f64, cy: f64, r: f64) {
    add(
        drawing,
        layer,
        EntityType::Circle(Circle::new(Point::new(cx, cy, 0.0), r)),
    );
}

fn label(drawing: &mut Drawing, x: f64, y: f64, value: &str) {
    let mut text = Text {
        value: value.to_owned(),
        location: Point::new(x, y, 0.0),
        text_height: 1.2,
        ..Default::default()
    };
    text.location.z = 0.0;
    add(drawing, TEXT, EntityType::Text(text));
}

fn main() {
    let out = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "deploy/examples/auto-assembly-60x40.dxf".to_owned());

    let mut drawing = Drawing::new();
    // The crate's default version predates `$INSUNITS` — without a newer
    // version the units header is silently dropped and the import wizard
    // cannot prefill the ×1.0 scale.
    drawing.header.version = AcadVersion::R2013;
    drawing.header.default_drawing_units = Units::Meters;

    // ── WALLS — structure ───────────────────────────────────────────────
    // Outer wall, 60 × 40.
    rect(&mut drawing, WALLS, 0.0, 0.0, 60.0, 40.0);
    // Warehouse partition at x = 15 with two door gaps (y 8–12 and 28–32).
    line(&mut drawing, WALLS, 15.0, 0.0, 15.0, 8.0);
    line(&mut drawing, WALLS, 15.0, 12.0, 15.0, 28.0);
    line(&mut drawing, WALLS, 15.0, 32.0, 15.0, 40.0);
    // Column grid on the production side.
    for x in [25.0, 35.0, 45.0] {
        for y in [10.0, 20.0, 30.0] {
            circle(&mut drawing, WALLS, x, y, 0.3);
        }
    }

    // ── EQUIP-FIX — drawing (visual only) ───────────────────────────────
    // Two assembly conveyors joined by a U-return at the east end: the flow
    // itself is a loop, matching the route graph that goes on top.
    rect(&mut drawing, EQUIP, 22.0, 26.0, 52.0, 29.0); // assembly line A (west → east)
    rect(&mut drawing, EQUIP, 22.0, 12.0, 52.0, 15.0); // assembly line B (east → west)
    add(
        &mut drawing,
        EQUIP,
        EntityType::Arc(Arc::new(Point::new(52.0, 20.5, 0.0), 7.0, -90.0, 90.0)),
    );
    // Line-side stations (kitting buffers) along the central corridor.
    for x in [24.0, 30.0, 36.0, 42.0, 48.0] {
        rect(&mut drawing, EQUIP, x, 23.5, x + 1.5, 25.0); // line A side
        rect(&mut drawing, EQUIP, x, 16.5, x + 1.5, 18.0); // line B side
    }
    // Warehouse racks (supermarket), clear bands kept in front of both doors.
    for y in [2.0, 6.0, 20.0, 24.0, 34.0] {
        rect(&mut drawing, EQUIP, 2.0, y, 13.0, y + 1.2);
    }
    // Charging docks, bottom-right.
    for x in [44.0, 48.0, 52.0] {
        rect(&mut drawing, EQUIP, x, 1.0, x + 2.0, 3.0);
    }
    // Shipping-dock marks on the east wall.
    rect(&mut drawing, EQUIP, 57.5, 31.0, 59.5, 34.0);
    rect(&mut drawing, EQUIP, 57.5, 25.0, 59.5, 28.0);

    // ── TEXT — excluded (labels) ────────────────────────────────────────
    label(&mut drawing, 30.0, 27.3, "조립 라인 A");
    label(&mut drawing, 30.0, 13.3, "조립 라인 B");
    label(&mut drawing, 4.0, 14.0, "자재 창고");
    label(&mut drawing, 45.0, 4.5, "충전 스테이션");
    label(&mut drawing, 53.0, 36.5, "출하장");

    if let Some(parent) = std::path::Path::new(&out).parent() {
        std::fs::create_dir_all(parent).expect("create output directory");
    }
    drawing.save_file(&out).expect("write dxf");
    println!("wrote {out}");
}
