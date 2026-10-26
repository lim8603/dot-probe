//! A laid-out site drawn as SVG, in three sheets: the background as the
//! import reads it back (walls, columns, outlines), the layout (process
//! strips, equipment, zones, the route network and its stops), and the two
//! together; each with a legend and the counts a reader checks first.
//!
//! The drawing is deterministic like the seed itself, so the same spec draws
//! the same bytes and a drawing can sit beside the snapshot it shows. North
//! is up: the site's `y` grows upward and SVG's downward, so every `y` is
//! flipped against the building's height.

use std::fmt::Write as _;

use super::background::Background;
use super::layout::{PlacedKind, Site};
use super::net::{EdgeKind, LaneKind, NodeRole, xy};
use probe_world::nurbs::DEFAULT_POLYLINE_TOLERANCE_M;

/// Pixels per metre.
const SCALE: f64 = 4.0;
/// Room around the building and under it for the legend (px).
const MARGIN: f64 = 24.0;
const LEGEND: f64 = 140.0;
/// The least a column is drawn across (px), whatever the scale.
const COLUMN_MIN_PX: f64 = 5.0;
/// Legend entries per line.
const LEGEND_PER_LINE: usize = 5;

/// Which sheet to draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sheet {
    /// The background drawing alone, as the import reads it.
    Background,
    /// The layout alone.
    Layout,
    /// The layout over the background's walls and columns.
    Final,
}

/// The layout sheet of `site`, titled `title`.
#[must_use]
pub fn layout_svg(site: &Site, title: &str) -> String {
    sheet_svg(site, title, Sheet::Layout, None)
}

/// Sheet `sheet` of `site`, titled `title`. The background's lines come from
/// `background`; without it the background and final sheets draw none.
#[must_use]
#[allow(
    clippy::too_many_lines,
    reason = "one pass over the site, layer by layer"
)]
#[allow(
    clippy::many_single_char_names,
    reason = "the geometry reads as its formulas: `w` and `h` the building, `s` the drawing"
)]
pub fn sheet_svg(
    site: &Site,
    title: &str,
    sheet: Sheet,
    background: Option<&Background>,
) -> String {
    let (w, h) = (site.width, site.height);
    let layout = sheet != Sheet::Background;
    let px = |x: f64| MARGIN + x * SCALE;
    let py = |y: f64| MARGIN + (h - y) * SCALE;
    let rect = |r: [f64; 4]| {
        format!(
            r#"x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}""#,
            px(r[0]),
            py(r[3]),
            (r[2] - r[0]) * SCALE,
            (r[3] - r[1]) * SCALE
        )
    };
    let width_px = 2.0f64.mul_add(MARGIN, w * SCALE);
    let height_px = 2.0f64.mul_add(MARGIN, h * SCALE) + LEGEND;
    let mut s = String::new();
    let _ = writeln!(
        s,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width_px:.0}" height="{height_px:.0}" viewBox="0 0 {width_px:.0} {height_px:.0}" font-family="sans-serif">"#
    );
    let _ = writeln!(s, "<title>{}</title>", escape(title));
    let _ = writeln!(s, r##"<rect width="100%" height="100%" fill="#ffffff"/>"##);
    let _ = writeln!(
        s,
        r##"<rect {} fill="#fafafa" stroke="#333" stroke-width="2"/>"##,
        rect([0.0, 0.0, w, h])
    );

    let line = |s: &mut String, seg: &[[f64; 2]; 2], colour: &str, width: f64| {
        let _ = writeln!(
            s,
            r#"<line x1="{:.1}" y1="{:.1}" x2="{:.1}" y2="{:.1}" stroke="{colour}" stroke-width="{width}"/>"#,
            px(seg[0][0]),
            py(seg[0][1]),
            px(seg[1][0]),
            py(seg[1][1])
        );
    };
    if let Some(bg) = background.filter(|_| sheet == Sheet::Background) {
        for seg in &bg.outlines {
            line(&mut s, seg, "#757575", 0.8);
        }
    }
    if layout {
        // Process strips, alternating so neighbours read apart.
        for (i, strip) in site.strips.iter().enumerate() {
            let fill = if i % 2 == 0 { "#eef3fb" } else { "#f6f1e8" };
            let _ = writeln!(
                s,
                r#"<rect {} fill="{fill}"/>"#,
                rect([strip.x0, 0.0, strip.x1, h])
            );
            let _ = writeln!(
                s,
                r##"<text x="{:.1}" y="{:.1}" font-size="13" fill="#555">{}</text>"##,
                px(strip.x0) + 4.0,
                py(h) + 14.0,
                escape(&strip.name)
            );
        }
        for block in &site.blocks {
            let _ = writeln!(
                s,
                r##"<rect {} fill="#e0e0e0" stroke="#999" stroke-dasharray="4 2"/>"##,
                rect(block.rect)
            );
        }
        for zone in &site.zones {
            let (fill, stroke) = match zone.taxonomy {
                "restricted" => ("#ffcdd2", "#c62828"),
                _ => ("#fff59d", "#f9a825"),
            };
            let _ = writeln!(
                s,
                r#"<rect {} fill="{fill}" fill-opacity="0.45" stroke="{stroke}" stroke-width="0.6"/>"#,
                rect(zone.rect)
            );
        }
        for e in &site.equipment {
            let (fill, stroke) = match e.kind {
                PlacedKind::Process => ("#cfd8dc", "#455a64"),
                PlacedKind::Stocker => ("#d1c4e9", "#4527a0"),
                PlacedKind::Charger => ("#c8e6c9", "#2e7d32"),
                PlacedKind::Exit => ("#ffe0b2", "#e65100"),
            };
            let _ = writeln!(
                s,
                r#"<rect {} fill="{fill}" stroke="{stroke}"><title>{} · {}</title></rect>"#,
                rect(e.rect),
                escape(&e.id),
                escape(&e.name)
            );
            if e.kind != PlacedKind::Charger {
                // A narrow unit takes its name in smaller type.
                let type_px = if (e.rect[2] - e.rect[0]) * SCALE > 60.0 {
                    9
                } else {
                    6
                };
                let _ = writeln!(
                    s,
                    r##"<text x="{:.1}" y="{:.1}" font-size="{type_px}" fill="#263238" text-anchor="middle">{}</text>"##,
                    px(f64::midpoint(e.rect[0], e.rect[2])),
                    py(f64::midpoint(e.rect[1], e.rect[3])) + 3.0,
                    escape(&e.id)
                );
            }
        }

        // The route network: lanes by kind, arcs as their polylines.
        for ((a, b), edge) in &site.graph.links {
            let (colour, width) = match edge.kind {
                EdgeKind::Lane(LaneKind::Perimeter | LaneKind::Spine) => ("#1565c0", 1.4),
                EdgeKind::Lane(LaneKind::Cross) => ("#1e88e5", 1.2),
                EdgeKind::Lane(LaneKind::Band) => ("#42a5f5", 1.0),
                EdgeKind::Lane(LaneKind::Local) => ("#7e57c2", 1.0),
                EdgeKind::Turn => ("#00897b", 1.0),
                EdgeKind::UTurn => ("#8d6e63", 1.0),
                EdgeKind::Connector => ("#90a4ae", 0.8),
                EdgeKind::DockIn | EdgeKind::DockOut => ("#ef6c00", 1.0),
                EdgeKind::Pocket => ("#9e9e9e", 1.0),
            };
            let points: Vec<[f64; 2]> = edge.curve.as_ref().map_or_else(
                || vec![xy(*a), xy(*b)],
                |c| {
                    c.polyline(DEFAULT_POLYLINE_TOLERANCE_M)
                        .iter()
                        .map(|p| [p.x, p.y])
                        .collect()
                },
            );
            let path: Vec<String> = points
                .iter()
                .map(|p| format!("{:.1},{:.1}", px(p[0]), py(p[1])))
                .collect();
            let _ = writeln!(
                s,
                r#"<polyline points="{}" fill="none" stroke="{colour}" stroke-width="{width}"/>"#,
                path.join(" ")
            );
        }
        for (p, role) in &site.graph.nodes {
            let [x, y] = xy(*p);
            match role {
                NodeRole::Path => {}
                NodeRole::Contact(id) => {
                    let _ = writeln!(
                        s,
                        r##"<rect x="{:.1}" y="{:.1}" width="4" height="4" fill="#ef6c00"><title>{}</title></rect>"##,
                        px(x) - 2.0,
                        py(y) - 2.0,
                        escape(id)
                    );
                }
                NodeRole::Charger(id) => {
                    let _ = writeln!(
                        s,
                        r##"<polygon points="{:.1},{:.1} {:.1},{:.1} {:.1},{:.1}" fill="#2e7d32"><title>{}</title></polygon>"##,
                        px(x),
                        py(y) - 3.5,
                        px(x) - 3.0,
                        py(y) + 2.5,
                        px(x) + 3.0,
                        py(y) + 2.5,
                        escape(id)
                    );
                }
                NodeRole::Wait(id) => {
                    let _ = writeln!(
                        s,
                        r##"<circle cx="{:.1}" cy="{:.1}" r="2.5" fill="#fff" stroke="#616161"><title>{}</title></circle>"##,
                        px(x),
                        py(y),
                        escape(id)
                    );
                }
            }
        }
    }
    // Walls and columns over everything, as they stand in the plant.
    if let Some(bg) = background.filter(|_| sheet != Sheet::Layout) {
        for seg in &bg.walls {
            line(&mut s, seg, "#212121", 1.6);
        }
        // A column is a square; at this scale it would read as a dot.
        for c in &bg.column_rects {
            let across = ((c[2] - c[0]) * SCALE).max(COLUMN_MIN_PX);
            let _ = writeln!(
                s,
                r##"<rect x="{:.1}" y="{:.1}" width="{across:.1}" height="{across:.1}" fill="#212121"/>"##,
                px(f64::midpoint(c[0], c[2])) - across / 2.0,
                py(f64::midpoint(c[1], c[3])) - across / 2.0
            );
        }
    }

    // Legend and counts.
    let top = 2.0f64.mul_add(MARGIN, h * SCALE) + 8.0;
    let ports: usize = site.equipment.iter().map(|e| e.ports.len()).sum();
    let robots: usize = site.models.iter().map(|m| m.count).sum();
    #[allow(
        clippy::cast_precision_loss,
        reason = "a fleet of a few hundred robots"
    )]
    let per_robot = w * h / robots.max(1) as f64;
    let mut lines = vec![
        format!(
            "{w} × {h} m · {per_robot:.0} m2 per robot · robots {robots} · equipment {} · ports {ports} · chargers {} · wait spots {} · U-turns {} · nodes {} · links {} · shortest link {:.1} m",
            site.equipment
                .iter()
                .filter(|e| e.kind != PlacedKind::Charger)
                .count(),
            site.chargers,
            site.waits,
            site.uturns,
            site.graph.nodes.len(),
            site.graph.links.len(),
            site.min_link
        ),
        site.models
            .iter()
            .map(|m| format!("{} {}", m.name, m.count))
            .collect::<Vec<_>>()
            .join(" · "),
    ];
    if let Some(bg) = background.filter(|_| sheet != Sheet::Layout) {
        lines.push(format!(
            "background: columns {} (left out where robots pass or equipment stands {}) · {}",
            bg.columns,
            bg.columns_left_out,
            bg.layers
                .iter()
                .map(|(name, n)| format!("{name} {n}"))
                .collect::<Vec<_>>()
                .join(" · ")
        ));
    }
    if sheet == Sheet::Background {
        lines.drain(..2);
    }
    #[allow(clippy::cast_precision_loss, reason = "three lines")]
    for (i, line) in lines.iter().enumerate() {
        let _ = writeln!(
            s,
            r##"<text x="{MARGIN}" y="{:.1}" font-size="13" fill="#212121">{}</text>"##,
            top + 16.0 * (i as f64 + 1.0),
            escape(line)
        );
    }
    let legend: &[(&str, &str)] = if layout {
        &[
            ("#1565c0", "spine · perimeter"),
            ("#1e88e5", "cross aisle"),
            ("#42a5f5", "band aisle"),
            ("#7e57c2", "one-way lane"),
            ("#00897b", "right-turn arc"),
            ("#8d6e63", "U-turn"),
            ("#90a4ae", "two-lane entry"),
            ("#ef6c00", "dock · port"),
            ("#9e9e9e", "wait pocket"),
            ("#2e7d32", "charger"),
        ]
    } else {
        &[
            ("#212121", "wall · column (structure)"),
            ("#757575", "outline (drawing)"),
        ]
    };
    for (i, (colour, label)) in legend.iter().enumerate() {
        #[allow(clippy::cast_precision_loss, reason = "ten entries")]
        let (x, y) = (
            MARGIN + 170.0 * (i % LEGEND_PER_LINE) as f64,
            top + 60.0 + 22.0 * (i / LEGEND_PER_LINE) as f64,
        );
        let _ = writeln!(
            s,
            r#"<line x1="{x:.1}" y1="{y:.1}" x2="{:.1}" y2="{y:.1}" stroke="{colour}" stroke-width="3"/>"#,
            x + 22.0
        );
        let _ = writeln!(
            s,
            r##"<text x="{:.1}" y="{:.1}" font-size="12" fill="#424242">{label}</text>"##,
            x + 28.0,
            y + 4.0
        );
    }
    s.push_str("</svg>\n");
    s
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
