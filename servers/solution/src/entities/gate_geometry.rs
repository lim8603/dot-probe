//! Promotion gate, geometry: does the widest assigned robot actually fit the
//! route drawing?
//!
//! Pure over the enriched overlay, the assigned models' envelopes and the pinned
//! background's structure (wall) segments. The robot envelope is the model's
//! `width_mm` × `depth_mm` (converted to metres by the caller), grown by what the
//! solution declares it carries (`loaded`): a payload on board fills its slots
//! side by side, a pallet on forks rides in front of the body. Nothing here
//! invents a number: a missing dimension, an unknown corridor width or an
//! undeclared drive records `skipped` with the reason.

use std::collections::{BTreeSet, HashMap};

use serde_json::{Value, json};
use uuid::Uuid;

use super::gate_catalog::{self as cat, CheckResult, detail_codes as code};
use super::gate_checks::{
    DeclaredPayload, FORK_STACKED, FORKLIFT, Layout, Link, overlay_unchecked,
};
use super::gate_doors::{self, PlacementSize};
use super::gate_node_pairs;
use crate::message_codes::{Item, Message, listed};

/// One assigned robot model, in metres.
pub(crate) struct RobotEnvelope {
    /// The model as a verdict names it: with the payload it is judged loaded
    /// with, once [`loaded`] widened it.
    pub name: Item,
    pub width_m: Option<f64>,
    pub depth_m: Option<f64>,
    /// Drive type from the robot model's kind family; `None` = not declared.
    pub drive: Option<String>,
    /// Minimum turning radius — meaningful for `steering` drives only.
    pub turning_radius_m: Option<f64>,
    /// Tightest radius a curved link may bend to for this model, whatever its
    /// drive; always set.
    pub curve_radius_floor_m: f64,
    /// `robot_kind`: a forklift carries in front, everything else on board.
    pub kind: String,
    /// `payload_slots` grid: cells across (`cols`) and along (`rows`) the body.
    pub slot_rows: u32,
    pub slot_cols: u32,
    /// Payload ids its slots take; `None` = any declared payload.
    pub accepts: Option<BTreeSet<Uuid>>,
    /// PIO modules (`pio_rf` · `pio_ir`) an assigned unit of this model
    /// carries, its own list or else the model's: the doors it drives through.
    pub pio: BTreeSet<String>,
    /// How far its safety fields reach past the body's sides.
    pub side_margin_m: f64,
    /// How far the fields of one slowing to stand on a node reach past its
    /// body the way it comes in (see [`probe_world::ModelOutline::front_margin_m`]).
    pub front_margin_m: f64,
}

/// The envelopes once loaded with the declared payload that gives each model
/// its largest footprint.
///
/// A forklift takes `fork_stacked` payloads on its forks: width grows to the
/// pallet, depth grows by the pallet's length. A model with slots takes the other
/// kinds on board, `cols` payloads across and `rows` along, with the payload's
/// `width` across the body and its `length` along it (the footprint is a bound,
/// not a placement). A payload without dimensions cannot widen anything and leaves
/// the robot-only envelope in place; a model that carries nothing declared keeps
/// its own, and a payload its slots do not take does not load it (ADR-086).
pub(crate) fn loaded(
    robots: Vec<RobotEnvelope>,
    payloads: &[DeclaredPayload],
) -> Vec<RobotEnvelope> {
    robots
        .into_iter()
        .map(|mut r| {
            let (Some(w), Some(d)) = (r.width_m, r.depth_m) else {
                return r;
            };
            let mut widest: Option<(f64, f64, &str)> = None;
            for p in payloads {
                if r.accepts.as_ref().is_some_and(|ids| !ids.contains(&p.id)) {
                    continue;
                }
                let (Some(pw), Some(pl)) = (p.width_m, p.length_m) else {
                    continue;
                };
                let fork = p.handling.as_deref() == Some(FORK_STACKED);
                let (lw, ld) = if fork && r.kind == FORKLIFT {
                    (w.max(pw), d + pl)
                } else if !fork && r.slot_rows > 0 && r.slot_cols > 0 {
                    (
                        w.max(f64::from(r.slot_cols) * pw),
                        d.max(f64::from(r.slot_rows) * pl),
                    )
                } else {
                    continue;
                };
                if widest.is_none_or(|(bw, bd, _)| lw * ld > bw * bd) {
                    widest = Some((lw, ld, p.name.as_str()));
                }
            }
            if let Some((lw, ld, name)) = widest
                && (lw > w || ld > d)
            {
                r.width_m = Some(lw);
                r.depth_m = Some(ld);
                r.name = Item::Message(Message::new(
                    code::LOADED_MODEL,
                    json!({ "model": r.name, "payload": name }),
                    format!("{} carrying {name}", r.name),
                ));
            }
            r
        })
        .collect()
}

/// What the geometry checks read.
pub(crate) struct Inputs<'a> {
    pub overlay: Option<&'a Value>,
    pub robots: &'a [RobotEnvelope],
    /// Structure segments of the pinned background in site metres. `None` means
    /// the background could not be read: walls unknown, not absent.
    pub walls: Option<&'a [[[f64; 2]; 2]]>,
    /// Placement id → its unit's type envelope; a placement with no unit is
    /// absent.
    pub sizes: &'a HashMap<String, PlacementSize>,
}

/// Why a size check records `skipped` when the assigned models have no size.
pub(crate) fn no_dimensions() -> Message {
    Message::new(
        code::NO_DIMENSIONS,
        json!({}),
        "the assigned robot models have no width and depth — enter them in the robot model \
         master data",
    )
}

/// Links within this angle of each other count as parallel lanes.
const PARALLEL_DEG: f64 = 15.0;
/// A bend smaller than this is a straight run.
const STRAIGHT_DEG: f64 = 5.0;
pub(crate) const STEERING: &str = "steering";

/// The geometry checks. Without an overlay that passed structural validation
/// every one records `skipped`.
pub(crate) fn evaluate(inputs: &Inputs<'_>) -> Vec<CheckResult> {
    let Some(obj) = inputs.overlay.and_then(Value::as_object) else {
        return [
            cat::PARALLEL_LINKS_SPACED,
            cat::TWO_WAY_LINK_WIDE,
            cat::TURNING_RADIUS_FITS,
            cat::LINKS_AVOID_WALLS,
        ]
        .into_iter()
        .chain(gate_node_pairs::KEYS)
        .chain(gate_doors::KEYS)
        .map(|key| CheckResult::skipped_as(key, overlay_unchecked()))
        .collect();
    };
    let layout = Layout::read(obj);
    let segments: Vec<Seg<'_>> = layout
        .links
        .iter()
        .filter_map(|link| {
            let a = (*layout.nodes.get(link.from)?)?;
            let b = (*layout.nodes.get(link.to)?)?;
            Some(Seg::new(link, a, b))
        })
        .collect();
    let mut out = gate_node_pairs::evaluate(&layout, inputs.robots);
    out.extend([
        parallel_links_spaced(&segments, inputs.robots),
        two_way_link_wide(&segments, inputs.robots, inputs.walls),
        turning_radius_fits(&segments, inputs.robots),
        curves_above_radius_floor(&segments, inputs.robots),
        links_avoid_walls(&segments, inputs.walls),
    ]);
    out.extend(gate_doors::evaluate(
        obj,
        &layout,
        inputs.robots,
        inputs.sizes,
    ));
    out
}

/// A curved link that bends tighter than an assigned model can follow anywhere
/// along it cannot be driven by that model: a hairpin where the curve nearly
/// stops and turns. See ADR-096.
///
/// The floor is the largest among the assigned models, whatever they drive: a
/// robot turning in place follows a sharp corner at a node, not a curve that
/// turns within millimetres. Every model has one, so the check always runs.
/// The tightest radius is the kernel's true one, not a sampled one. A dock's
/// links are drawn straight and judged by `dock_shape`.
fn curves_above_radius_floor(segments: &[Seg<'_>], robots: &[RobotEnvelope]) -> CheckResult {
    let Some((floor, model)) = robots
        .iter()
        .map(|r| (r.curve_radius_floor_m, &r.name))
        .max_by(|a, b| a.0.total_cmp(&b.0))
    else {
        return CheckResult::passed(cat::CURVES_ABOVE_RADIUS_FLOOR);
    };
    let mut tight = curves_tighter_than(segments, floor);
    if tight.is_empty() {
        return CheckResult::passed(cat::CURVES_ABOVE_RADIUS_FLOOR);
    }
    tight.sort_by(|a, b| a.text.cmp(&b.text));
    let curves = listed(&tight);
    let radius = format!("{:.0}", floor * 1000.0);
    CheckResult::failed_with_code(
        cat::CURVES_ABOVE_RADIUS_FLOOR,
        code::CURVES_TOO_TIGHT,
        json!({ "model": model, "radius": radius, "count": tight.len(), "curves": curves.value }),
        format!(
            "{} curve(s) bend tighter than the {radius} mm floor of {model}: {} — split the link \
             with a node at the bend or straighten the curve",
            tight.len(),
            curves.text
        ),
    )
}

/// A link drawn through a wall is a route nobody can drive. See ADR-020.
///
/// A wall the link merely touches at a node is not crossed; the link, a curve
/// along its polyline, crosses it as [`polyline_crosses`] tells. Unknown walls
/// (background unreadable) record `skipped`; a background with no structure
/// layer has no walls to cross and passes.
fn links_avoid_walls(segments: &[Seg<'_>], walls: Option<&[[[f64; 2]; 2]]>) -> CheckResult {
    let Some(walls) = walls else {
        return CheckResult::skipped_with_code(
            cat::LINKS_AVOID_WALLS,
            code::WALLS_UNREADABLE,
            json!({}),
            "the walls of the pinned background cannot be read — publish the background \
             version again",
        );
    };
    let through: Vec<Message> = segments
        .iter()
        .filter_map(|s| {
            let hits = walls
                .iter()
                .filter(|[w1, w2]| polyline_crosses(&s.points, *w1, *w2))
                .count();
            (hits > 0).then(|| {
                Message::new(
                    code::LINK_WALLS,
                    json!({ "link": s.link.id, "walls": hits }),
                    format!("{} ({hits} wall(s))", s.link.id),
                )
            })
        })
        .collect();
    if through.is_empty() {
        CheckResult::passed(cat::LINKS_AVOID_WALLS)
    } else {
        let links = listed(&through);
        CheckResult::failed_with_code(
            cat::LINKS_AVOID_WALLS,
            code::LINKS_THROUGH_WALLS,
            json!({ "count": through.len(), "links": links.value }),
            format!(
                "{} link(s) cross a wall: {} — move the nodes, or waive the check where it is \
                 a door",
                through.len(),
                links.text
            ),
        )
    }
}

/// Whether a link's polyline crosses the wall `c`–`d`.
///
/// A piece may cross it properly. Or the line may meet the wall at inner
/// vertices, one or a run of them: there each piece only touches the wall, the
/// one before ending on it and the one after starting from it, and neither
/// piece crosses. The line crosses there when it leaves on the other side from
/// the one it came from, and its run along the wall's line meets the wall
/// between the wall's ends: at a vertex, or over a piece that runs past the
/// whole wall. Only the link's own ends, its nodes, may touch a wall uncrossed.
fn polyline_crosses(points: &[[f64; 2]], c: [f64; 2], d: [f64; 2]) -> bool {
    if points.windows(2).any(|w| crosses(w[0], w[1], c, d)) {
        return true;
    }
    let wall = sub(d, c);
    let side = |p: [f64; 2]| cross(wall, sub(p, c));
    // The run's reach along the wall, against the wall's own `0..|wall|²`.
    let meets = |run: &[[f64; 2]]| {
        let along = run.iter().map(|&p| dot(sub(p, c), wall));
        let low = along.clone().fold(f64::INFINITY, f64::min);
        let high = along.fold(f64::NEG_INFINITY, f64::max);
        low < dot(wall, wall) && high > 0.0
    };
    let last = points.len().saturating_sub(1);
    let mut k = 1;
    while k < last {
        if side(points[k]) != 0.0 {
            k += 1;
            continue;
        }
        let run = k;
        while k < last && side(points[k]) == 0.0 {
            k += 1;
        }
        let (before, after) = (side(points[run - 1]), side(points[k]));
        if before * after < 0.0 && meets(&points[run..k]) {
            return true;
        }
    }
    false
}

/// Proper crossing of `ab` and `cd`: each segment's endpoints lie strictly on
/// opposite sides of the other. Touching or collinear is not a crossing.
fn crosses(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> bool {
    let ab = sub(b, a);
    let cd = sub(d, c);
    let d1 = cross(ab, sub(c, a));
    let d2 = cross(ab, sub(d, a));
    let d3 = cross(cd, sub(a, c));
    let d4 = cross(cd, sub(b, c));
    d1 * d2 < 0.0 && d3 * d4 < 0.0
}

/// A drawn link with both node positions known, read as a robot drives it: a
/// curve along its polyline, its length along the curve and its headings at the
/// ends. A straight link is one piece from node to node. See ADR-096 D7.
struct Seg<'a> {
    link: &'a Link<'a>,
    /// From the `from` node to the `to` node.
    points: Vec<[f64; 2]>,
    /// Metres along the link.
    length: f64,
}

impl<'a> Seg<'a> {
    fn new(link: &'a Link<'a>, a: [f64; 2], b: [f64; 2]) -> Self {
        let length = link.curve.as_ref().map_or_else(
            || (b[0] - a[0]).hypot(b[1] - a[1]),
            probe_world::nurbs::Nurbs::length,
        );
        Self {
            points: link.points(a, b),
            link,
            length,
        }
    }

    fn len(&self) -> f64 {
        self.length
    }

    /// The pieces of the link in order, each from one point to the next.
    fn pieces(&self) -> impl Iterator<Item = ([f64; 2], [f64; 2])> + '_ {
        self.points.windows(2).map(|w| (w[0], w[1]))
    }

    /// Unit direction the link leaves its `from` node with; `None` for a link of
    /// no length.
    fn start_dir(&self) -> Option<[f64; 2]> {
        match &self.link.curve {
            Some(curve) => Some(unit_of(curve.start_heading())),
            None => self.pieces().next().and_then(|(p, q)| dir_of(p, q)),
        }
    }

    /// Unit direction the link arrives at its `to` node with.
    fn end_dir(&self) -> Option<[f64; 2]> {
        match &self.link.curve {
            Some(curve) => Some(unit_of(curve.end_heading())),
            None => self.pieces().last().and_then(|(p, q)| dir_of(p, q)),
        }
    }

    fn shares_node(&self, other: &Self) -> bool {
        self.link.from == other.link.from
            || self.link.from == other.link.to
            || self.link.to == other.link.from
            || self.link.to == other.link.to
    }
}

/// Unit direction `p` → `q`; `None` when they are one point.
fn dir_of(p: [f64; 2], q: [f64; 2]) -> Option<[f64; 2]> {
    let len = (q[0] - p[0]).hypot(q[1] - p[1]);
    (len > 1e-9).then(|| [(q[0] - p[0]) / len, (q[1] - p[1]) / len])
}

/// Distance from `p` to the nearest point of the piece `a`–`b`.
fn distance_to_piece(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let ab = sub(b, a);
    let len2 = dot(ab, ab);
    let t = if len2 == 0.0 {
        0.0
    } else {
        (dot(sub(p, a), ab) / len2).clamp(0.0, 1.0)
    };
    let foot = [t.mul_add(ab[0], a[0]), t.mul_add(ab[1], a[1])];
    (p[0] - foot[0]).hypot(p[1] - foot[1])
}

fn unit_of(heading: f64) -> [f64; 2] {
    let (s, c) = heading.sin_cos();
    [c, s]
}

fn dot(u: [f64; 2], v: [f64; 2]) -> f64 {
    u[0].mul_add(v[0], u[1] * v[1])
}

fn cross(u: [f64; 2], v: [f64; 2]) -> f64 {
    u[0].mul_add(v[1], -(u[1] * v[0]))
}

fn sub(p: [f64; 2], q: [f64; 2]) -> [f64; 2] {
    [p[0] - q[0], p[1] - q[1]]
}

fn widest_width(robots: &[RobotEnvelope]) -> Option<(f64, &Item)> {
    robots
        .iter()
        .filter_map(|r| Some((r.width_m?, &r.name)))
        .max_by(|a, b| a.0.total_cmp(&b.0))
}

/// Two lanes side by side closer than the widest robot cannot be used at the
/// same time: passing robots would meet. Links sharing a node are not lanes.
///
/// Read piece by piece, so two curves bending side by side are lanes where they
/// run alongside each other; the gap reported is the narrowest. Two straight
/// links are one piece each.
fn parallel_links_spaced(segments: &[Seg<'_>], robots: &[RobotEnvelope]) -> CheckResult {
    let Some((width, model)) = widest_width(robots) else {
        return CheckResult::skipped_as(cat::PARALLEL_LINKS_SPACED, no_dimensions());
    };
    let sin_limit = PARALLEL_DEG.to_radians().sin();
    let mut tight = Vec::new();
    for (i, first) in segments.iter().enumerate() {
        for second in &segments[i + 1..] {
            if first.shares_node(second) {
                continue;
            }
            let gap = first
                .pieces()
                .flat_map(|p| {
                    second
                        .pieces()
                        .filter_map(move |q| alongside(p, q, sin_limit))
                })
                .min_by(f64::total_cmp);
            if let Some(gap) = gap.filter(|gap| *gap < width) {
                tight.push(format!(
                    "{} ∥ {} ({gap:.2} m)",
                    first.link.id, second.link.id
                ));
            }
        }
    }
    if tight.is_empty() {
        CheckResult::passed(cat::PARALLEL_LINKS_SPACED)
    } else {
        let pairs = listed(&tight);
        let width = format!("{width:.2}");
        CheckResult::failed_with_code(
            cat::PARALLEL_LINKS_SPACED,
            code::LINKS_PARALLEL_CLOSE,
            json!({ "model": model, "width": width, "count": tight.len(), "pairs": pairs.value }),
            format!(
                "{} pair(s) of parallel links closer than the {width} m width of {model}: {} — \
                 move one of each pair or waive the check",
                tight.len(),
                pairs.text
            ),
        )
    }
}

/// How far apart two pieces run where the second runs alongside the first: both
/// within [`PARALLEL_DEG`] of each other and overlapping along the first. `None`
/// when they are not side by side.
fn alongside(
    (a1, a2): ([f64; 2], [f64; 2]),
    (b1, b2): ([f64; 2], [f64; 2]),
    sin_limit: f64,
) -> Option<f64> {
    let u = dir_of(a1, a2)?;
    let v = dir_of(b1, b2)?;
    if cross(u, v).abs() > sin_limit {
        return None;
    }
    let len = (a2[0] - a1[0]).hypot(a2[1] - a1[1]);
    let t1 = dot(sub(b1, a1), u);
    let t2 = dot(sub(b2, a1), u);
    let overlap = t1.max(t2).min(len) - t1.min(t2).max(0.0);
    (overlap > 1e-6)
        .then(|| f64::midpoint(cross(u, sub(b1, a1)).abs(), cross(u, sub(b2, a1)).abs()))
}

/// A reverse pair (`a→b` · `b→a`) is a two-way lane and needs room for two of
/// the widest robot to pass. The way into and out of a dock is not a lane: one
/// robot works the dock at a time. See ADR-094.
///
/// The lane's width is the link card's `width` when someone measured it on either
/// link, else the corridor the background's walls leave around the link, since
/// nobody should type a width the server can derive. With neither the pair is
/// unknown, and unknown is `skipped`.
///
/// The two links of a pair are one lane, so they must be one shape driven
/// either way: a pair whose shapes differ fails (ADR-096 D7).
fn two_way_link_wide(
    segments: &[Seg<'_>],
    robots: &[RobotEnvelope],
    walls: Option<&[[[f64; 2]; 2]]>,
) -> CheckResult {
    let Some((width, model)) = widest_width(robots) else {
        return CheckResult::skipped_as(cat::TWO_WAY_LINK_WIDE, no_dimensions());
    };
    let need = 2.0 * width;
    let mut narrow = Vec::new();
    let mut unknown = Vec::new();
    let mut unlike = Vec::new();
    for (i, first) in segments.iter().enumerate() {
        for second in &segments[i + 1..] {
            if !(first.link.from == second.link.to && first.link.to == second.link.from) {
                continue;
            }
            let pair = format!("{} ⇄ {}", first.link.id, second.link.id);
            if !same_shape(first, second) {
                unlike.push(pair.clone());
            }
            if first.link.touches_dock {
                continue;
            }
            let lane = first
                .link
                .width
                .or(second.link.width)
                .or_else(|| walls.and_then(|walls| corridor_width(first, walls)));
            match lane {
                Some(w) if w < need => narrow.push(format!("{pair} ({w:.2} m)")),
                Some(_) => {}
                None => unknown.push(pair),
            }
        }
    }
    if !unlike.is_empty() {
        let pairs = listed(&unlike);
        CheckResult::failed_with_code(
            cat::TWO_WAY_LINK_WIDE,
            code::TWO_WAY_SHAPES_DIFFER,
            json!({ "count": unlike.len(), "pairs": pairs.value }),
            format!(
                "{} two-way link pair(s) whose ways differ in shape: {} — one lane has one \
                 shape; delete one way and draw it again as the reverse",
                unlike.len(),
                pairs.text
            ),
        )
    } else if !narrow.is_empty() {
        let pairs = listed(&narrow);
        let need = format!("{need:.2}");
        CheckResult::failed_with_code(
            cat::TWO_WAY_LINK_WIDE,
            code::TWO_WAY_NARROW,
            json!({ "model": model, "need": need, "count": narrow.len(), "pairs": pairs.value }),
            format!(
                "{} two-way link pair(s) too narrow for two {model} to pass ({need} m needed): \
                 {} — enter the measured width on the link card or waive the check",
                narrow.len(),
                pairs.text
            ),
        )
    } else if !unknown.is_empty() {
        let pairs = listed(&unknown);
        CheckResult::skipped_with_code(
            cat::TWO_WAY_LINK_WIDE,
            code::TWO_WAY_WIDTH_UNKNOWN,
            json!({ "count": unknown.len(), "pairs": pairs.value }),
            format!(
                "{} two-way link pair(s) of unknown width: {} — the background has no walls on \
                 both sides and the link card's width is empty",
                unknown.len(),
                pairs.text
            ),
        )
    } else {
        CheckResult::passed(cat::TWO_WAY_LINK_WIDE)
    }
}

/// Whether two links are one shape driven either way: every point of each lies
/// within twice the polyline tolerance of the other. A straight link and a curve
/// drawn straight are one shape; how either is written does not matter.
fn same_shape(first: &Seg<'_>, second: &Seg<'_>) -> bool {
    const TOLERANCE_M: f64 = 2.0 * probe_world::nurbs::DEFAULT_POLYLINE_TOLERANCE_M;
    let near = |points: &[[f64; 2]], other: &Seg<'_>| {
        points.iter().all(|p| {
            other
                .pieces()
                .map(|(a, b)| distance_to_piece(*p, a, b))
                .fold(f64::INFINITY, f64::min)
                <= TOLERANCE_M
        })
    };
    near(&first.points, second) && near(&second.points, first)
}

/// The corridor the walls leave around a link: on each piece, nearest wall on
/// the left plus nearest on the right, among walls that run alongside that piece
/// (their projection overlaps it); the narrowest piece measured. A wall that
/// crosses a piece's line is not a side wall there. A piece missing either side
/// is not measured; no piece measured = unknown.
fn corridor_width(seg: &Seg<'_>, walls: &[[[f64; 2]; 2]]) -> Option<f64> {
    seg.pieces()
        .filter_map(|piece| piece_corridor(piece, walls))
        .min_by(f64::total_cmp)
}

fn piece_corridor((a, b): ([f64; 2], [f64; 2]), walls: &[[[f64; 2]; 2]]) -> Option<f64> {
    let u = dir_of(a, b)?;
    let len = (b[0] - a[0]).hypot(b[1] - a[1]);
    let mut left: Option<f64> = None;
    let mut right: Option<f64> = None;
    for [w1, w2] in walls {
        let (s1, s2) = (dot(sub(*w1, a), u), dot(sub(*w2, a), u));
        if s1.max(s2) < 0.0 || s1.min(s2) > len {
            continue;
        }
        let (d1, d2) = (cross(u, sub(*w1, a)), cross(u, sub(*w2, a)));
        if d1 * d2 < 0.0 {
            continue;
        }
        let d = d1.abs().min(d2.abs());
        if d < 1e-9 {
            continue;
        }
        let side = if d1 + d2 > 0.0 { &mut left } else { &mut right };
        *side = Some(side.map_or(d, |best: f64| best.min(d)));
    }
    Some(left? + right?)
}

/// A steering robot needs `R · tan(θ/2)` of straight run on both sides of a
/// bend of angle θ, and a link shorter than that cannot host the turn. The bend
/// at a node is between the headings the links arrive and leave with, so a curve
/// that joins its neighbours smoothly makes none; and a curved link bending
/// tighter than `R` cannot be driven at all (ADR-096 D7). Drives that turn in
/// place have nothing to check; an undeclared drive is unknown.
///
/// A bend into or out of a dock is left out: the entry link sets the heading a
/// robot docks with, and whether a model can drive it is judged by its
/// kinematics against that heading, not by a radius along the links. See
/// ADR-094.
fn turning_radius_fits(segments: &[Seg<'_>], robots: &[RobotEnvelope]) -> CheckResult {
    let undeclared: Vec<Item> = robots
        .iter()
        .filter(|r| r.drive.is_none())
        .map(|r| r.name.clone())
        .collect();
    if !undeclared.is_empty() {
        let names = listed(&undeclared);
        return CheckResult::skipped_with_code(
            cat::TURNING_RADIUS_FITS,
            code::DRIVE_MISSING,
            json!({ "count": undeclared.len(), "names": names.value }),
            format!(
                "{} robot model(s) with no drive type: {} — for a steering drive enter the \
                 turning radius too",
                undeclared.len(),
                names.text
            ),
        );
    }
    let steering: Vec<&RobotEnvelope> = robots
        .iter()
        .filter(|r| r.drive.as_deref() == Some(STEERING))
        .collect();
    let no_radius: Vec<Item> = steering
        .iter()
        .filter(|r| r.turning_radius_m.is_none())
        .map(|r| r.name.clone())
        .collect();
    if !no_radius.is_empty() {
        let names = listed(&no_radius);
        return CheckResult::skipped_with_code(
            cat::TURNING_RADIUS_FITS,
            code::TURNING_RADIUS_MISSING,
            json!({ "count": no_radius.len(), "names": names.value }),
            format!(
                "{} steering robot model(s) with no turning radius: {} — enter it in the robot \
                 model master data",
                no_radius.len(),
                names.text
            ),
        );
    }
    let Some((radius, model)) = steering
        .iter()
        .filter_map(|r| Some((r.turning_radius_m?, &r.name)))
        .max_by(|a, b| a.0.total_cmp(&b.0))
    else {
        return CheckResult::passed(cat::TURNING_RADIUS_FITS);
    };
    let mut tight = tight_turns(segments, radius);
    tight.extend(curves_tighter_than(segments, radius));
    if tight.is_empty() {
        CheckResult::passed(cat::TURNING_RADIUS_FITS)
    } else {
        tight.sort_by(|a, b| a.text.cmp(&b.text));
        let turns = listed(&tight);
        let radius = format!("{radius:.2}");
        CheckResult::failed_with_code(
            cat::TURNING_RADIUS_FITS,
            code::TURNS_TOO_TIGHT,
            json!({ "model": model, "radius": radius, "count": tight.len(), "turns": turns.value }),
            format!(
                "{} bend(s) or curve(s) the {radius} m turning radius of {model} cannot follow: \
                 {} — lengthen the links at the bend, straighten the curve or waive the check",
                tight.len(),
                turns.text
            ),
        )
    }
}

/// The bends, docks apart, whose links are too short for a steering robot of
/// `radius` to turn in.
fn tight_turns(segments: &[Seg<'_>], radius: f64) -> Vec<Message> {
    let mut inbound: HashMap<&str, Vec<&Seg<'_>>> = HashMap::new();
    let mut outbound: HashMap<&str, Vec<&Seg<'_>>> = HashMap::new();
    for seg in segments {
        inbound.entry(seg.link.to).or_default().push(seg);
        outbound.entry(seg.link.from).or_default().push(seg);
    }
    let straight = STRAIGHT_DEG.to_radians();
    let mut tight = Vec::new();
    for (node, ins) in &inbound {
        let Some(outs) = outbound.get(node) else {
            continue;
        };
        for arrive in ins {
            for leave in outs {
                // Going straight back is a reversal, not a turn.
                if arrive.link.from == leave.link.to
                    || arrive.link.touches_dock
                    || leave.link.touches_dock
                {
                    continue;
                }
                let (Some(u), Some(v)) = (arrive.end_dir(), leave.start_dir()) else {
                    continue;
                };
                let theta = dot(u, v).clamp(-1.0, 1.0).acos();
                if theta < straight {
                    continue;
                }
                let need = radius * (theta / 2.0).tan();
                let budget = arrive.len().min(leave.len());
                if need > budget {
                    let (from, to) = (arrive.link.from, leave.link.to);
                    let angle = format!("{:.0}", theta.to_degrees());
                    let need = format!("{need:.2}");
                    let budget = format!("{budget:.2}");
                    let text = format!(
                        "{node} ({from}→{node}→{to}) turns {angle}°: {need} m needed > {budget} m \
                         of link"
                    );
                    tight.push(Message::new(
                        code::TIGHT_TURN,
                        json!({
                            "node": node, "from": from, "to": to,
                            "angle": angle, "need": need, "budget": budget,
                        }),
                        text,
                    ));
                }
            }
        }
    }
    tight
}

/// The curved links, docks apart, that bend tighter than `radius` somewhere.
fn curves_tighter_than(segments: &[Seg<'_>], radius: f64) -> Vec<Message> {
    segments
        .iter()
        .filter(|s| !s.link.touches_dock)
        .filter_map(|s| {
            let bend = s.link.curve.as_ref()?.min_radius();
            (bend < radius).then(|| {
                let bend = format!("{bend:.2}");
                Message::new(
                    code::CURVE_MIN_RADIUS,
                    json!({ "link": s.link.id, "radius": bend }),
                    format!("{} curves down to a radius of {bend} m", s.link.id),
                )
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entities::gate_catalog::CheckStatus;
    use serde_json::json;

    fn node(id: &str, x: f64, y: f64) -> Value {
        json!({ "id": id, "position": { "x": x, "y": y, "theta": 0.0 } })
    }

    fn link(id: &str, from: &str, to: &str) -> Value {
        json!({ "id": id, "from": from, "to": to })
    }

    fn robot(
        name: &str,
        w: f64,
        d: f64,
        drive: Option<&str>,
        radius: Option<f64>,
    ) -> RobotEnvelope {
        RobotEnvelope {
            name: name.into(),
            width_m: Some(w),
            depth_m: Some(d),
            drive: drive.map(str::to_owned),
            turning_radius_m: radius,
            curve_radius_floor_m: 0.05,
            kind: "amr".to_owned(),
            slot_rows: 1,
            slot_cols: 1,
            accepts: None,
            pio: BTreeSet::new(),
            side_margin_m: 0.3,
            front_margin_m: 0.3,
        }
    }

    fn payload(name: &str, handling: &str, length: f64, width: f64) -> DeclaredPayload {
        DeclaredPayload {
            id: Uuid::new_v4(),
            name: name.to_owned(),
            handling: Some(handling.to_owned()),
            length_m: Some(length),
            width_m: Some(width),
            weight_kg: Some(40.0),
            height_m: Some(0.15),
            cog_height_m: None,
            on_mismatch: None,
            is_read: false,
        }
    }

    /// A quarter turn left of radius 10 from (0, 0) heading +x to (10, 10), as
    /// a link's `trajectory`: 15.71 m along, 14.14 m across, passing (7.07, 2.93).
    fn quarter() -> Value {
        serde_json::to_value(
            probe_world::nurbs::Nurbs::arc([0.0, 0.0], 0.0, [10.0, 10.0]).expect("an arc"),
        )
        .unwrap()
    }

    /// `z → a`, then `a → b` along [`quarter`] when `curved`, else straight.
    fn bend(curved: bool, z: [f64; 2]) -> Value {
        let mut ab = link("ab", "a", "b");
        if curved {
            ab["trajectory"] = quarter();
        }
        json!({
            "nodes": [node("z", z[0], z[1]), node("a", 0.0, 0.0), node("b", 10.0, 10.0)],
            "links": [link("za", "z", "a"), ab]
        })
    }

    /// The geometry checks read a curved link as it is driven: its length along
    /// the curve, its pieces against walls, its headings at its nodes and its
    /// tightest bend. Each case is one the chord would judge the other way.
    /// See ADR-096 D7.
    #[test]
    fn a_curved_link_is_judged_along_its_curve() {
        let status = |overlay: &Value, robots: &[RobotEnvelope], walls, key| {
            find(&run(overlay, robots, walls), key).status
        };
        // A wall the curve runs through and the chord passes by.
        let wall: &[[[f64; 2]; 2]] = &[[[5.0, 2.5], [9.0, 2.5]]];
        let small = [robot("small", 0.5, 0.5, Some("differential"), None)];
        for (curved, want) in [(true, CheckStatus::Failed), (false, CheckStatus::Passed)] {
            assert_eq!(
                status(
                    &bend(curved, [-20.0, 0.0]),
                    &small,
                    Some(wall),
                    cat::LINKS_AVOID_WALLS
                ),
                want,
                "curved {curved}"
            );
        }
        // Arriving along +x at `a` and leaving along the curve's own +x: no bend,
        // though the chord leaves at 45° and the 2 m link in could not host it.
        let steer = |radius| [robot("steer", 0.5, 0.5, Some("steering"), Some(radius))];
        for (curved, want) in [(true, CheckStatus::Passed), (false, CheckStatus::Failed)] {
            assert_eq!(
                status(
                    &bend(curved, [-2.0, 0.0]),
                    &steer(8.0),
                    None,
                    cat::TURNING_RADIUS_FITS
                ),
                want,
                "curved {curved}"
            );
        }
        // A curve bending tighter than the model turns.
        let tight = run(&bend(true, [-20.0, 0.0]), &steer(12.0), None);
        let tight = find(&tight, cat::TURNING_RADIUS_FITS);
        assert_eq!(tight.status, CheckStatus::Failed);
        assert!(
            entries(tight, "turns").contains(&(
                code::CURVE_MIN_RADIUS,
                json!({ "link": "ab", "radius": "10.00" })
            )),
            "{tight:?}"
        );
    }

    /// Curved lanes are side by side where they run alongside each other: a
    /// straight lane under the start of the quarter turn, where the curve still
    /// runs nearly along it, is too close, though the chord is at 45° to it.
    #[test]
    fn a_curve_runs_alongside_a_lane_where_it_bends_along_it() {
        let lane = |curved: bool| {
            let mut overlay = bend(curved, [-20.0, 0.0]);
            overlay["nodes"]
                .as_array_mut()
                .unwrap()
                .extend([node("p", 1.0, -0.6), node("q", 4.0, -0.6)]);
            overlay["links"]
                .as_array_mut()
                .unwrap()
                .push(link("pq", "p", "q"));
            overlay
        };
        let wide = [robot("wide", 1.0, 1.0, Some("differential"), None)];
        let curved = run(&lane(true), &wide, None);
        let spaced = find(&curved, cat::PARALLEL_LINKS_SPACED);
        assert_eq!(spaced.status, CheckStatus::Failed, "{spaced:?}");
        assert!(spaced.detail.as_deref().unwrap_or("").contains("ab ∥ pq"));
        assert_eq!(
            find(&run(&lane(false), &wide, None), cat::PARALLEL_LINKS_SPACED).status,
            CheckStatus::Passed
        );
    }

    /// The two links of a two-way lane are one shape driven either way: the
    /// curve and its reverse pass, a curve and a straight link back fail.
    #[test]
    fn a_two_way_lane_is_one_shape() {
        let pair = |back: Option<Value>| {
            let mut ba = json!({ "id": "ba", "from": "b", "to": "a", "width": 9.0 });
            if let Some(back) = back {
                ba["trajectory"] = back;
            }
            json!({
                "nodes": [node("a", 0.0, 0.0), node("b", 10.0, 10.0)],
                "links": [{ "id": "ab", "from": "a", "to": "b", "width": 9.0, "trajectory": quarter() }, ba]
            })
        };
        let reversed = serde_json::to_value(
            probe_world::nurbs::Nurbs::arc([0.0, 0.0], 0.0, [10.0, 10.0])
                .unwrap()
                .reversed(),
        )
        .unwrap();
        let small = [robot("small", 0.5, 0.5, Some("differential"), None)];
        let same = run(&pair(Some(reversed)), &small, None);
        assert_eq!(
            find(&same, cat::TWO_WAY_LINK_WIDE).status,
            CheckStatus::Passed
        );
        let unlike = run(&pair(None), &small, None);
        let unlike = find(&unlike, cat::TWO_WAY_LINK_WIDE);
        assert_eq!(unlike.status, CheckStatus::Failed);
        assert_eq!(
            unlike.detail_code.as_deref(),
            Some(code::TWO_WAY_SHAPES_DIFFER),
            "{unlike:?}"
        );
    }

    /// A 1 m square loop.
    fn square() -> Value {
        json!({
            "nodes": [node("a", 0.0, 0.0), node("b", 1.0, 0.0), node("c", 1.0, 1.0), node("d", 0.0, 1.0)],
            "links": [link("ab", "a", "b"), link("bc", "b", "c"), link("cd", "c", "d"), link("da", "d", "a")]
        })
    }

    fn run(
        overlay: &Value,
        robots: &[RobotEnvelope],
        walls: Option<&[[[f64; 2]; 2]]>,
    ) -> Vec<CheckResult> {
        evaluate(&Inputs {
            overlay: Some(overlay),
            robots,
            walls,
            sizes: &HashMap::new(),
        })
    }

    /// The code and params of each message under `list` of a check's params.
    fn entries(check: &CheckResult, list: &str) -> Vec<(&'static str, Value)> {
        let found = check
            .detail_params
            .as_ref()
            .and_then(|p| p[list].as_array());
        found
            .into_iter()
            .flatten()
            .filter_map(|e| {
                let code = code::ALL.iter().find(|c| e["code"] == **c)?;
                Some((*code, e["params"].clone()))
            })
            .collect()
    }

    fn find<'a>(checks: &'a [CheckResult], key: &str) -> &'a CheckResult {
        checks.iter().find(|c| c.key == key).expect(key)
    }

    /// The way into and out of a dock is neither a passing lane nor a bend a
    /// steering robot rounds: a 1 m wide pair into a dock, entered at a right
    /// angle off the aisle, fails neither check, while the same pair between two
    /// aisle nodes still does. A `dock` mark on a node robots drive through is no
    /// dock and excuses nothing. See ADR-094.
    #[test]
    fn a_dock_is_no_lane_and_no_bend() {
        let aisle_and_dock = |dock: bool, through: bool| {
            let mut contact = node("c", 10.0, 1.5);
            if dock {
                contact["constraints"] = json!(["dock", "no-rotation"]);
            }
            let mut overlay = json!({
                "nodes": [node("a", 0.0, 0.0), node("e", 10.0, 0.0), contact],
                "links": [
                    { "id": "ae", "from": "a", "to": "e", "width": 3.0 },
                    { "id": "ea", "from": "e", "to": "a", "width": 3.0 },
                    { "id": "in", "from": "e", "to": "c", "width": 1.0,
                      "drive": { "orientation": std::f64::consts::PI, "precise": true } },
                    { "id": "out", "from": "c", "to": "e", "width": 1.0,
                      "drive": { "precise": true } }
                ]
            });
            if through {
                overlay["nodes"]
                    .as_array_mut()
                    .unwrap()
                    .push(node("z", 20.0, 1.5));
                let links = overlay["links"].as_array_mut().unwrap();
                links.push(json!({ "id": "cz", "from": "c", "to": "z", "width": 3.0 }));
                links.push(json!({ "id": "zc", "from": "z", "to": "c", "width": 3.0 }));
            }
            overlay
        };
        let robots = [robot("steer", 0.9, 1.0, Some(STEERING), Some(3.0))];
        for (dock, through, expected) in [
            (true, false, CheckStatus::Passed),
            (false, false, CheckStatus::Failed),
            (true, true, CheckStatus::Failed),
        ] {
            let overlay = aisle_and_dock(dock, through);
            let checks = run(&overlay, &robots, Some(&[]));
            assert_eq!(
                find(&checks, cat::TWO_WAY_LINK_WIDE).status,
                expected,
                "lane, dock {dock}, through {through}"
            );
            assert_eq!(
                find(&checks, cat::TURNING_RADIUS_FITS).status,
                expected,
                "bend, dock {dock}, through {through}"
            );
        }
    }

    #[test]
    fn without_dimensions_every_geometry_check_is_skipped_not_passed() {
        let overlay = square();
        let checks = run(
            &overlay,
            &[robot("bare", 0.0, 0.0, Some("differential"), None)],
            None,
        );
        let robots_without = [RobotEnvelope {
            name: "bare".into(),
            width_m: None,
            depth_m: None,
            drive: None,
            turning_radius_m: None,
            curve_radius_floor_m: 0.05,
            kind: "amr".to_owned(),
            slot_rows: 0,
            slot_cols: 0,
            accepts: None,
            pio: BTreeSet::new(),
            side_margin_m: 0.3,
            front_margin_m: 0.3,
        }];
        let checks_none = run(&overlay, &robots_without, None);
        for key in [
            cat::NODE_PAIRS_SETTLED,
            cat::NODE_PAIRS_HELD_TOGETHER,
            cat::PARALLEL_LINKS_SPACED,
            cat::TWO_WAY_LINK_WIDE,
        ] {
            assert_eq!(
                find(&checks_none, key).status,
                CheckStatus::Skipped,
                "{key}"
            );
        }
        assert_eq!(
            find(&checks_none, cat::TURNING_RADIUS_FITS).status,
            CheckStatus::Skipped
        );
        // A declared in-place drive passes the turning check outright.
        assert_eq!(
            find(&checks, cat::TURNING_RADIUS_FITS).status,
            CheckStatus::Passed
        );
    }

    #[test]
    fn parallel_lanes_closer_than_the_robot_width_fail_and_shared_nodes_are_not_lanes() {
        let lanes = json!({
            "nodes": [node("a", 0.0, 0.0), node("b", 2.0, 0.0), node("c", 0.0, 0.4), node("d", 2.0, 0.4), node("e", 2.0, 3.0)],
            "links": [link("ab", "a", "b"), link("cd", "c", "d"), link("be", "b", "e")]
        });
        let wide = [robot("w", 0.5, 0.5, Some("omni"), None)];
        let c = find(&run(&lanes, &wide, None), cat::PARALLEL_LINKS_SPACED).clone();
        assert_eq!(c.status, CheckStatus::Failed);
        assert!(
            c.detail
                .as_deref()
                .unwrap_or("")
                .contains("ab ∥ cd (0.40 m)"),
            "{c:?}"
        );
        let slim = [robot("s", 0.3, 0.5, Some("omni"), None)];
        assert_eq!(
            find(&run(&lanes, &slim, None), cat::PARALLEL_LINKS_SPACED).status,
            CheckStatus::Passed
        );
    }

    #[test]
    fn a_two_way_lane_reads_its_width_from_the_card_then_the_walls_else_is_unknown() {
        let mut lane = json!({
            "nodes": [node("a", 0.0, 0.0), node("b", 4.0, 0.0)],
            "links": [link("ab", "a", "b"), link("ba", "b", "a")]
        });
        let robots = [robot("r", 0.6, 0.8, Some("differential"), None)];
        // No walls, no card width: unknown.
        let c = find(&run(&lane, &robots, Some(&[])), cat::TWO_WAY_LINK_WIDE).clone();
        assert_eq!(c.status, CheckStatus::Skipped);
        assert!(
            c.detail.as_deref().unwrap_or("").contains("ab ⇄ ba"),
            "{c:?}"
        );
        // Walls 1 m each side: 2.0 m ≥ 2 × 0.6.
        let walls = [[[-1.0, 1.0], [5.0, 1.0]], [[-1.0, -1.0], [5.0, -1.0]]];
        assert_eq!(
            find(&run(&lane, &robots, Some(&walls)), cat::TWO_WAY_LINK_WIDE).status,
            CheckStatus::Passed
        );
        // Closer walls: 1.0 m < 1.2 m. A wall crossing the lane is not a side wall.
        let tight = [
            [[-1.0, 0.5], [5.0, 0.5]],
            [[-1.0, -0.5], [5.0, -0.5]],
            [[2.0, -3.0], [2.0, 3.0]],
        ];
        let c = find(&run(&lane, &robots, Some(&tight)), cat::TWO_WAY_LINK_WIDE).clone();
        assert_eq!(c.status, CheckStatus::Failed);
        assert!(
            c.detail.as_deref().unwrap_or("").contains("(1.00 m)"),
            "{c:?}"
        );
        // The card overrides the drawing.
        lane["links"][0]["width"] = json!(3.0);
        assert_eq!(
            find(&run(&lane, &robots, Some(&tight)), cat::TWO_WAY_LINK_WIDE).status,
            CheckStatus::Passed
        );
    }

    #[test]
    fn a_steering_robot_needs_straight_run_around_a_bend() {
        // Right angle at b with 1 m legs: R·tan(45°) = R.
        let overlay = square();
        let fits = [robot("s", 0.5, 0.8, Some("steering"), Some(1.0))];
        assert_eq!(
            find(&run(&overlay, &fits, None), cat::TURNING_RADIUS_FITS).status,
            CheckStatus::Passed
        );
        let wide = [robot("truck", 0.5, 0.8, Some("steering"), Some(1.5))];
        let c = find(&run(&overlay, &wide, None), cat::TURNING_RADIUS_FITS).clone();
        assert_eq!(c.status, CheckStatus::Failed);
        assert!(
            entries(&c, "turns")
                .iter()
                .any(|(why, p)| *why == code::TIGHT_TURN
                    && p["angle"] == "90"
                    && p["need"] == "1.50"
                    && p["budget"] == "1.00"),
            "{c:?}"
        );
        // A steering model without a radius is unknown, not fine.
        let blank = [robot("s", 0.5, 0.8, Some("steering"), None)];
        let c = find(&run(&overlay, &blank, None), cat::TURNING_RADIUS_FITS).clone();
        assert_eq!(c.status, CheckStatus::Skipped);
        assert_eq!(
            c.detail_code.as_deref(),
            Some(code::TURNING_RADIUS_MISSING),
            "{c:?}"
        );
    }

    #[test]
    fn a_loaded_robot_is_as_wide_as_what_it_carries() {
        // 0.5 × 0.5 AMR with a 1 × 2 slot grid carrying 0.6 × 0.4 boxes:
        // two across = 0.8 wide, one along = 0.6 deep.
        let mut amr = robot("amr", 0.5, 0.5, Some("differential"), None);
        amr.slot_rows = 1;
        amr.slot_cols = 2;
        let boxes = [payload("box", "standard_single", 0.6, 0.4)];
        let out = loaded(vec![amr], &boxes);
        assert!(
            (out[0].width_m.unwrap_or(0.0) - 0.8).abs() < 1e-9,
            "{:?}",
            out[0].width_m
        );
        assert!(
            (out[0].depth_m.unwrap_or(0.0) - 0.6).abs() < 1e-9,
            "{:?}",
            out[0].depth_m
        );
        let loaded_name = Item::Message(Message::new(
            code::LOADED_MODEL,
            json!({ "model": "amr", "payload": "box" }),
            "amr carrying box",
        ));
        assert_eq!(out[0].name, loaded_name);
        // A forklift takes the pallet in front: depth grows by the pallet length.
        let mut fork = robot("fork", 1.0, 2.0, Some("steering"), Some(1.5));
        fork.kind = "forklift".to_owned();
        fork.slot_rows = 0;
        fork.slot_cols = 0;
        let pallet = [payload("pallet", "fork_stacked", 1.2, 1.0)];
        let out = loaded(vec![fork], &pallet);
        assert!(
            (out[0].depth_m.unwrap_or(0.0) - 3.2).abs() < 1e-9,
            "{:?}",
            out[0].depth_m
        );
        assert!((out[0].width_m.unwrap_or(0.0) - 1.0).abs() < 1e-9);
        // The AMR cannot carry the pallet and the forklift has no slots for the
        // box — neither envelope moves for the other's payload.
        let amr = robot("amr", 0.5, 0.5, Some("differential"), None);
        let out = loaded(vec![amr], &pallet);
        assert_eq!(out[0].name, Item::from("amr"));
        assert!((out[0].width_m.unwrap_or(0.0) - 0.5).abs() < 1e-9);
    }

    /// A model is loaded only with what its slots take: a larger payload
    /// another model carries does not widen it.
    #[test]
    fn a_robot_is_loaded_only_with_what_its_slots_take() {
        let small = payload("tray", "standard_single", 0.6, 0.4);
        let large = payload("module", "standard_single", 2.0, 1.2);
        let mut amr = robot("amr", 0.5, 0.5, Some("differential"), None);
        amr.accepts = Some(BTreeSet::from([small.id]));
        let out = loaded(vec![amr], &[small, large]);
        assert_eq!(out[0].name.to_string(), "amr carrying tray");
        assert!((out[0].depth_m.unwrap_or(0.0) - 0.6).abs() < 1e-9);
        assert!((out[0].width_m.unwrap_or(0.0) - 0.5).abs() < 1e-9);
    }

    #[test]
    fn a_link_through_a_wall_fails_and_a_wall_touched_at_a_node_does_not() {
        let overlay = square();
        let robots = [robot("r", 0.3, 0.3, Some("differential"), None)];
        assert_eq!(
            find(&run(&overlay, &robots, None), cat::LINKS_AVOID_WALLS).status,
            CheckStatus::Skipped
        );
        assert_eq!(
            find(&run(&overlay, &robots, Some(&[])), cat::LINKS_AVOID_WALLS).status,
            CheckStatus::Passed
        );
        // A wall across `ab` (x = 0.5) and one ending exactly on node `c`.
        let walls = [[[0.5, -1.0], [0.5, 1.0]], [[1.0, 1.0], [2.0, 2.0]]];
        let c = find(
            &run(&overlay, &robots, Some(&walls)),
            cat::LINKS_AVOID_WALLS,
        )
        .clone();
        assert_eq!(c.status, CheckStatus::Failed);
        assert_eq!(
            entries(&c, "links"),
            [(code::LINK_WALLS, json!({ "link": "ab", "walls": 1 }))]
        );
    }

    /// A curve tighter than the largest floor among the assigned models fails,
    /// whatever they drive; under every floor it passes.
    #[test]
    fn a_curve_tighter_than_the_largest_floor_fails() {
        // A quarter turn of radius 30 mm.
        let mut overlay = json!({
            "nodes": [node("a", 0.0, 0.0), node("b", 0.03, 0.03)],
            "links": [link("ab", "a", "b")],
        });
        overlay["links"][0]["trajectory"] = serde_json::to_value(
            probe_world::nurbs::Nurbs::arc([0.0, 0.0], 0.0, [0.03, 0.03]).expect("an arc"),
        )
        .expect("a curve");
        let with_floor = |name: &str, floor: f64| RobotEnvelope {
            curve_radius_floor_m: floor,
            ..robot(name, 0.02, 0.02, Some("differential"), None)
        };
        let check = |robots: &[RobotEnvelope]| {
            find(
                &run(&overlay, robots, Some(&[])),
                cat::CURVES_ABOVE_RADIUS_FLOOR,
            )
            .clone()
        };

        let fine = [with_floor("fine", 0.02)];
        assert_eq!(check(&fine).status, CheckStatus::Passed);
        let mixed = [with_floor("fine", 0.02), with_floor("coarse", 0.05)];
        let failed = check(&mixed);
        assert_eq!(failed.status, CheckStatus::Failed);
        let params = failed.detail_params.as_ref().expect("params");
        assert_eq!(params["model"], "coarse");
        assert_eq!(params["radius"], "50");
        assert_eq!(
            entries(&failed, "curves"),
            [(
                code::CURVE_MIN_RADIUS,
                json!({ "link": "ab", "radius": "0.03" })
            )]
        );
        assert_eq!(check(&[]).status, CheckStatus::Passed);
    }

    /// A wall through one of a curve's inner polyline vertices is crossed as
    /// the straight link of the same shape crosses it; a wall touching only the
    /// link's node, or ending on an inner vertex, is not.
    #[test]
    fn a_wall_through_an_inner_vertex_of_a_curve_is_crossed() {
        let robots = [robot("small", 0.5, 0.5, Some("differential"), None)];
        let status = |curved: bool, walls: &[[[f64; 2]; 2]]| {
            let mut overlay = json!({
                "nodes": [node("a", 0.0, 0.0), node("b", 10.0, 0.0)],
                "links": [link("ab", "a", "b")],
            });
            if curved {
                // Its polyline's vertices are x = 0, 2.5, 5, 7.5 and 10.
                overlay["links"][0]["trajectory"] =
                    serde_json::to_value(probe_world::nurbs::Nurbs::line([0.0, 0.0], [10.0, 0.0]))
                        .expect("a curve");
            }
            find(&run(&overlay, &robots, Some(walls)), cat::LINKS_AVOID_WALLS).status
        };
        for curved in [false, true] {
            let through = [[[5.0, -1.0], [5.0, 1.0]]];
            assert_eq!(
                status(curved, &through),
                CheckStatus::Failed,
                "curved {curved}"
            );
            let at_node = [[[0.0, -1.0], [0.0, 1.0]]];
            assert_eq!(
                status(curved, &at_node),
                CheckStatus::Passed,
                "curved {curved}"
            );
            let ending_on_it = [[[5.0, 0.0], [5.0, 1.0]]];
            assert_eq!(
                status(curved, &ending_on_it),
                CheckStatus::Passed,
                "curved {curved}"
            );
        }
    }

    /// A line that runs along a wall's line past the whole wall and leaves on
    /// the other side crosses it, though no vertex lies on the wall; running up
    /// to a wall's end only and turning back does not.
    #[test]
    fn a_curve_running_along_a_whole_wall_and_out_the_other_side_crosses_it() {
        let wall = ([0.0, 0.2], [0.0, 0.8]);
        let along = [[-1.0, -3.0], [0.0, -2.0], [0.0, 2.0], [1.0, 3.0]];
        assert!(polyline_crosses(&along, wall.0, wall.1));
        let short_of_it = [[-1.0, -3.0], [0.0, -2.0], [0.0, 0.2], [1.0, 3.0]];
        assert!(!polyline_crosses(&short_of_it, wall.0, wall.1));
        let back_the_same_side = [[-1.0, -3.0], [0.0, -2.0], [0.0, 2.0], [-1.0, 3.0]];
        assert!(!polyline_crosses(&back_the_same_side, wall.0, wall.1));

        // Three Bezier pieces meeting with vertical tangents, the middle one
        // straight along x = 0 from y = −2 to 2: its samples fall at whole y.
        let curve = probe_world::nurbs::Nurbs {
            degree: 3,
            knot_vector: vec![
                0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 2.0, 2.0, 2.0, 3.0, 3.0, 3.0, 3.0,
            ],
            control_points: [
                [-1.0, -4.0],
                [-1.0, -3.0],
                [0.0, -3.0],
                [0.0, -2.0],
                [0.0, -2.0 / 3.0],
                [0.0, 2.0 / 3.0],
                [0.0, 2.0],
                [0.0, 3.0],
                [1.0, 3.0],
                [1.0, 4.0],
            ]
            .map(|[x, y]| probe_world::nurbs::ControlPoint::new(x, y))
            .to_vec(),
        };
        assert_eq!(curve.validate(), Ok(()));
        let mut overlay = json!({
            "nodes": [node("a", -1.0, -4.0), node("b", 1.0, 4.0)],
            "links": [link("ab", "a", "b")],
        });
        overlay["links"][0]["trajectory"] = serde_json::to_value(curve).expect("a curve");
        let robots = [robot("small", 0.5, 0.5, Some("differential"), None)];
        let walls = [[wall.0, wall.1]];
        assert_eq!(
            find(
                &run(&overlay, &robots, Some(&walls)),
                cat::LINKS_AVOID_WALLS
            )
            .status,
            CheckStatus::Failed
        );
    }

    /// A bend of 30 mm radius fails a 50 mm floor however little it strays
    /// from a line: here by under a ten-thousandth of a nanometre.
    #[test]
    fn a_bend_far_smaller_than_its_curve_fails_the_floor() {
        let (r, e, d) = (0.375_f64, 2.0_f64.powi(-20), 2.0_f64.powi(-44));
        let a = r.mul_add(r, e);
        let end = [a - r + 1.0 / 3.0, d];
        let curve = probe_world::nurbs::Nurbs {
            degree: 3,
            knot_vector: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
            control_points: [
                [0.0, 0.0],
                [a / 3.0, d / 3.0],
                [2.0_f64.mul_add(a, -r) / 3.0, 2.0 * d / 3.0],
                end,
            ]
            .map(|[x, y]| probe_world::nurbs::ControlPoint::new(x, y))
            .to_vec(),
        };
        assert_eq!(curve.validate(), Ok(()));
        let mut overlay = json!({
            "nodes": [node("a", 0.0, 0.0), node("b", end[0], end[1])],
            "links": [link("ab", "a", "b")],
        });
        overlay["links"][0]["trajectory"] = serde_json::to_value(curve).expect("a curve");
        let robots = [RobotEnvelope {
            curve_radius_floor_m: 0.05,
            ..robot("r", 0.02, 0.02, Some("differential"), None)
        }];
        assert_eq!(
            find(
                &run(&overlay, &robots, Some(&[])),
                cat::CURVES_ABOVE_RADIUS_FLOOR
            )
            .status,
            CheckStatus::Failed
        );
    }
}
