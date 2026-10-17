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

use std::collections::HashMap;

use serde_json::Value;

use super::gate_catalog::{self as cat, CheckResult};
use super::gate_checks::{DeclaredPayload, FORK_STACKED, FORKLIFT, Layout, Link};

/// One assigned robot model, in metres.
pub(crate) struct RobotEnvelope {
    pub name: String,
    pub width_m: Option<f64>,
    pub depth_m: Option<f64>,
    /// Drive type from the robot model's kind family; `None` = not declared.
    pub drive: Option<String>,
    /// Minimum turning radius — meaningful for `steering` drives only.
    pub turning_radius_m: Option<f64>,
    /// `robot_kind`: a forklift carries in front, everything else on board.
    pub kind: String,
    /// `payload_slots` grid: cells across (`cols`) and along (`rows`) the body.
    pub slot_rows: u32,
    pub slot_cols: u32,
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
/// its own.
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
                r.name = format!("{} · 「{name}」 적재", r.name);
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
}

const NO_OVERLAY: &str = "오버레이가 먼저 구조 검증을 통과해야 합니다";
const NO_DIMENSIONS: &str =
    "배정 로봇 모델에 폭 · 깊이 치수가 없습니다 — 로봇 모델 기준정보에 입력하세요";
const IDS_SHOWN: usize = 5;
/// Links within this angle of each other count as parallel lanes.
const PARALLEL_DEG: f64 = 15.0;
/// A bend smaller than this is a straight run.
const STRAIGHT_DEG: f64 = 5.0;
const STEERING: &str = "steering";

/// The geometry checks. Without an overlay that passed structural validation
/// every one records `skipped`.
pub(crate) fn evaluate(inputs: &Inputs<'_>) -> Vec<CheckResult> {
    let Some(obj) = inputs.overlay.and_then(Value::as_object) else {
        return [
            cat::LINK_FITS_TWO_ROBOTS,
            cat::PARALLEL_LINKS_SPACED,
            cat::TWO_WAY_LINK_WIDE,
            cat::TURNING_RADIUS_FITS,
            cat::LINKS_AVOID_WALLS,
        ]
        .into_iter()
        .map(|key| CheckResult::skipped(key, NO_OVERLAY))
        .collect();
    };
    let layout = Layout::read(obj);
    let segments: Vec<Seg<'_>> = layout
        .links
        .iter()
        .filter_map(|link| {
            let a = (*layout.nodes.get(link.from)?)?;
            let b = (*layout.nodes.get(link.to)?)?;
            Some(Seg { link, a, b })
        })
        .collect();
    vec![
        link_fits_two_robots(&segments, inputs.robots),
        parallel_links_spaced(&segments, inputs.robots),
        two_way_link_wide(&segments, inputs.robots, inputs.walls),
        turning_radius_fits(&segments, inputs.robots),
        links_avoid_walls(&segments, inputs.walls),
    ]
}

/// A link drawn through a wall is a route nobody can drive. See ADR-020.
///
/// A wall the link merely touches at a node is not crossed: the test is a proper
/// crossing of the two segments. Unknown walls (background unreadable) record
/// `skipped`; a background with no structure layer has no walls to cross and
/// passes.
fn links_avoid_walls(segments: &[Seg<'_>], walls: Option<&[[[f64; 2]; 2]]>) -> CheckResult {
    let Some(walls) = walls else {
        return CheckResult::skipped(
            cat::LINKS_AVOID_WALLS,
            "핀된 배경의 벽을 읽을 수 없습니다 — 배경 버전을 다시 발행하세요",
        );
    };
    let through: Vec<String> = segments
        .iter()
        .filter_map(|s| {
            let hits = walls
                .iter()
                .filter(|[w1, w2]| crosses(s.a, s.b, *w1, *w2))
                .count();
            (hits > 0).then(|| format!("{} (벽 {hits}곳)", s.link.id))
        })
        .collect();
    if through.is_empty() {
        CheckResult::passed(cat::LINKS_AVOID_WALLS)
    } else {
        CheckResult::failed(
            cat::LINKS_AVOID_WALLS,
            format!(
                "벽을 가로지르는 링크 {}개: {} — 노드를 옮기거나 문이면 예외로 두세요",
                through.len(),
                summarise(&through)
            ),
        )
    }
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

/// A drawn link with both node positions known.
struct Seg<'a> {
    link: &'a Link<'a>,
    a: [f64; 2],
    b: [f64; 2],
}

impl Seg<'_> {
    fn len(&self) -> f64 {
        (self.b[0] - self.a[0]).hypot(self.b[1] - self.a[1])
    }

    /// Unit direction a → b; `None` for a zero-length link.
    fn dir(&self) -> Option<[f64; 2]> {
        let len = self.len();
        (len > 1e-9).then(|| [(self.b[0] - self.a[0]) / len, (self.b[1] - self.a[1]) / len])
    }

    fn shares_node(&self, other: &Self) -> bool {
        self.link.from == other.link.from
            || self.link.from == other.link.to
            || self.link.to == other.link.from
            || self.link.to == other.link.to
    }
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

fn summarise(items: &[String]) -> String {
    let head = items
        .iter()
        .take(IDS_SHOWN)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    if items.len() > IDS_SHOWN {
        format!("{head} 외 {}개", items.len() - IDS_SHOWN)
    } else {
        head
    }
}

/// The largest circumscribed radius among the assigned models (what a robot
/// turning in place at a node sweeps) and whose it is.
fn widest_radius(robots: &[RobotEnvelope]) -> Option<(f64, &str)> {
    robots
        .iter()
        .filter_map(|r| Some((r.width_m?.hypot(r.depth_m?) / 2.0, r.name.as_str())))
        .max_by(|a, b| a.0.total_cmp(&b.0))
}

fn widest_width(robots: &[RobotEnvelope]) -> Option<(f64, &str)> {
    robots
        .iter()
        .filter_map(|r| Some((r.width_m?, r.name.as_str())))
        .max_by(|a, b| a.0.total_cmp(&b.0))
}

/// Two of the widest robot standing on a link's two nodes must not touch: link
/// length ≥ 2 × the largest circumscribed radius.
fn link_fits_two_robots(segments: &[Seg<'_>], robots: &[RobotEnvelope]) -> CheckResult {
    let Some((radius, model)) = widest_radius(robots) else {
        return CheckResult::skipped(cat::LINK_FITS_TWO_ROBOTS, NO_DIMENSIONS);
    };
    let need = 2.0 * radius;
    let short: Vec<String> = segments
        .iter()
        .filter(|s| s.len() < need)
        .map(|s| format!("{} ({:.2} m)", s.link.id, s.len()))
        .collect();
    if short.is_empty() {
        CheckResult::passed(cat::LINK_FITS_TWO_ROBOTS)
    } else {
        CheckResult::failed(
            cat::LINK_FITS_TWO_ROBOTS,
            format!(
                "「{model}」 두 대가 양 끝에 서기엔 짧은 링크 {}개 (필요 {need:.2} m): {} — 노드를 벌리거나 예외로 두세요",
                short.len(),
                summarise(&short)
            ),
        )
    }
}

/// Two lanes side by side closer than the widest robot cannot be used at the
/// same time: passing robots would meet. Links sharing a node are not lanes.
fn parallel_links_spaced(segments: &[Seg<'_>], robots: &[RobotEnvelope]) -> CheckResult {
    let Some((width, model)) = widest_width(robots) else {
        return CheckResult::skipped(cat::PARALLEL_LINKS_SPACED, NO_DIMENSIONS);
    };
    let sin_limit = PARALLEL_DEG.to_radians().sin();
    let mut tight = Vec::new();
    for (i, first) in segments.iter().enumerate() {
        let Some(u) = first.dir() else { continue };
        for second in &segments[i + 1..] {
            if first.shares_node(second) {
                continue;
            }
            let Some(v) = second.dir() else { continue };
            if cross(u, v).abs() > sin_limit {
                continue;
            }
            // Where the second lane runs alongside the first.
            let t1 = dot(sub(second.a, first.a), u);
            let t2 = dot(sub(second.b, first.a), u);
            let overlap = t1.max(t2).min(first.len()) - t1.min(t2).max(0.0);
            if overlap <= 1e-6 {
                continue;
            }
            let gap = f64::midpoint(
                cross(u, sub(second.a, first.a)).abs(),
                cross(u, sub(second.b, first.a)).abs(),
            );
            if gap < width {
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
        CheckResult::failed(
            cat::PARALLEL_LINKS_SPACED,
            format!(
                "「{model}」 폭 {width:.2} m 보다 좁게 나란한 링크 {}쌍: {} — 한쪽을 옮기거나 예외로 두세요",
                tight.len(),
                summarise(&tight)
            ),
        )
    }
}

/// A reverse pair (`a→b` · `b→a`) is a two-way lane and needs room for two of
/// the widest robot to pass. The way into and out of a dock is not a lane: one
/// robot works the dock at a time. See ADR-094.
///
/// The lane's width is the link card's `width` when someone measured it on either
/// link, else the corridor the background's walls leave around the link, since
/// nobody should type a width the server can derive. With neither the pair is
/// unknown, and unknown is `skipped`.
fn two_way_link_wide(
    segments: &[Seg<'_>],
    robots: &[RobotEnvelope],
    walls: Option<&[[[f64; 2]; 2]]>,
) -> CheckResult {
    let Some((width, model)) = widest_width(robots) else {
        return CheckResult::skipped(cat::TWO_WAY_LINK_WIDE, NO_DIMENSIONS);
    };
    let need = 2.0 * width;
    let mut narrow = Vec::new();
    let mut unknown = Vec::new();
    for (i, first) in segments.iter().enumerate() {
        for second in &segments[i + 1..] {
            if !(first.link.from == second.link.to && first.link.to == second.link.from)
                || first.link.touches_dock
            {
                continue;
            }
            let pair = format!("{} ⇄ {}", first.link.id, second.link.id);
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
    if !narrow.is_empty() {
        CheckResult::failed(
            cat::TWO_WAY_LINK_WIDE,
            format!(
                "「{model}」 두 대가 교행하기엔 좁은 양방향 링크 {}쌍 (필요 {need:.2} m): {} — 링크 카드 「폭」으로 실측을 적거나 예외로 두세요",
                narrow.len(),
                summarise(&narrow)
            ),
        )
    } else if !unknown.is_empty() {
        CheckResult::skipped(
            cat::TWO_WAY_LINK_WIDE,
            format!(
                "폭을 알 수 없는 양방향 링크 {}쌍: {} — 배경에 양쪽 벽이 없고 링크 카드 「폭」도 비어 있습니다",
                unknown.len(),
                summarise(&unknown)
            ),
        )
    } else {
        CheckResult::passed(cat::TWO_WAY_LINK_WIDE)
    }
}

/// The corridor the walls leave around a link: nearest wall on the left plus
/// nearest on the right, among walls that run alongside the link (their
/// projection overlaps it). A wall that crosses the link's line is not a side
/// wall and does not count. Either side missing = unknown.
fn corridor_width(seg: &Seg<'_>, walls: &[[[f64; 2]; 2]]) -> Option<f64> {
    let u = seg.dir()?;
    let len = seg.len();
    let mut left: Option<f64> = None;
    let mut right: Option<f64> = None;
    for [w1, w2] in walls {
        let (s1, s2) = (dot(sub(*w1, seg.a), u), dot(sub(*w2, seg.a), u));
        if s1.max(s2) < 0.0 || s1.min(s2) > len {
            continue;
        }
        let (d1, d2) = (cross(u, sub(*w1, seg.a)), cross(u, sub(*w2, seg.a)));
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
/// bend of angle θ, and a link shorter than that cannot host the turn. Drives
/// that turn in place have nothing to check; an undeclared drive is unknown.
///
/// A bend into or out of a dock is left out: the entry link sets the heading a
/// robot docks with, and whether a model can drive it is judged by its
/// kinematics against that heading, not by a radius along the links. See
/// ADR-094.
fn turning_radius_fits(segments: &[Seg<'_>], robots: &[RobotEnvelope]) -> CheckResult {
    let undeclared: Vec<String> = robots
        .iter()
        .filter(|r| r.drive.is_none())
        .map(|r| r.name.clone())
        .collect();
    if !undeclared.is_empty() {
        return CheckResult::skipped(
            cat::TURNING_RADIUS_FITS,
            format!(
                "구동방식이 없는 로봇 모델 {}개: {} — 조향식이면 회전 반경도 함께 입력하세요",
                undeclared.len(),
                summarise(&undeclared)
            ),
        );
    }
    let steering: Vec<&RobotEnvelope> = robots
        .iter()
        .filter(|r| r.drive.as_deref() == Some(STEERING))
        .collect();
    let no_radius: Vec<String> = steering
        .iter()
        .filter(|r| r.turning_radius_m.is_none())
        .map(|r| r.name.clone())
        .collect();
    if !no_radius.is_empty() {
        return CheckResult::skipped(
            cat::TURNING_RADIUS_FITS,
            format!(
                "회전 반경이 없는 조향식 로봇 모델 {}개: {} — 로봇 모델 기준정보에 입력하세요",
                no_radius.len(),
                summarise(&no_radius)
            ),
        );
    }
    let Some((radius, model)) = steering
        .iter()
        .filter_map(|r| Some((r.turning_radius_m?, r.name.as_str())))
        .max_by(|a, b| a.0.total_cmp(&b.0))
    else {
        return CheckResult::passed(cat::TURNING_RADIUS_FITS);
    };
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
                let (Some(u), Some(v)) = (arrive.dir(), leave.dir()) else {
                    continue;
                };
                let theta = dot(u, v).clamp(-1.0, 1.0).acos();
                if theta < straight {
                    continue;
                }
                let need = radius * (theta / 2.0).tan();
                let budget = arrive.len().min(leave.len());
                if need > budget {
                    tight.push(format!(
                        "{node} ({}→{}→{}) 꺾임 {:.0}° · 필요 {need:.2} m > 링크 {budget:.2} m",
                        arrive.link.from,
                        node,
                        leave.link.to,
                        theta.to_degrees()
                    ));
                }
            }
        }
    }
    if tight.is_empty() {
        CheckResult::passed(cat::TURNING_RADIUS_FITS)
    } else {
        tight.sort();
        CheckResult::failed(
            cat::TURNING_RADIUS_FITS,
            format!(
                "「{model}」 회전 반경 {radius:.2} m 가 돌지 못하는 꺾임 {}곳: {} — 꺾임 앞뒤 링크를 늘리거나 예외로 두세요",
                tight.len(),
                summarise(&tight)
            ),
        )
    }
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
            name: name.to_owned(),
            width_m: Some(w),
            depth_m: Some(d),
            drive: drive.map(str::to_owned),
            turning_radius_m: radius,
            kind: "amr".to_owned(),
            slot_rows: 1,
            slot_cols: 1,
        }
    }

    fn payload(name: &str, handling: &str, length: f64, width: f64) -> DeclaredPayload {
        DeclaredPayload {
            name: name.to_owned(),
            handling: Some(handling.to_owned()),
            length_m: Some(length),
            width_m: Some(width),
        }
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
        })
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

    /// A dock's entry link is held to the two-robot length like any other: robots
    /// pass behind the entry node while one stands in the dock, so the two must
    /// not touch. See ADR-094.
    #[test]
    fn a_dock_entry_link_must_fit_two_robots() {
        let docked = |depth: f64| {
            json!({
                "nodes": [
                    node("a", 0.0, 0.0), node("e", 10.0, 0.0),
                    { "id": "c", "position": { "x": 10.0, "y": depth, "theta": 0.0 },
                      "constraints": ["dock", "no-rotation"] }
                ],
                "links": [
                    link("ae", "a", "e"), link("ea", "e", "a"),
                    { "id": "in", "from": "e", "to": "c", "drive": { "precise": true } },
                    { "id": "out", "from": "c", "to": "e",
                      "drive": { "orientation": std::f64::consts::PI, "precise": true } }
                ]
            })
        };
        // Circumscribed diameter of 0.9 × 1.0 m = 1.35 m.
        let robots = [robot("steer", 0.9, 1.0, Some(STEERING), Some(3.0))];
        let long = run(&docked(1.5), &robots, Some(&[]));
        assert_eq!(
            find(&long, cat::LINK_FITS_TWO_ROBOTS).status,
            CheckStatus::Passed
        );
        let short = run(&docked(1.0), &robots, Some(&[]));
        let check = find(&short, cat::LINK_FITS_TWO_ROBOTS);
        assert_eq!(check.status, CheckStatus::Failed);
        let detail = check.detail.clone().unwrap_or_default();
        assert!(
            detail.contains("in (") && detail.contains("out ("),
            "{detail}"
        );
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
            name: "bare".to_owned(),
            width_m: None,
            depth_m: None,
            drive: None,
            turning_radius_m: None,
            kind: "amr".to_owned(),
            slot_rows: 0,
            slot_cols: 0,
        }];
        let checks_none = run(&overlay, &robots_without, None);
        for key in [
            cat::LINK_FITS_TWO_ROBOTS,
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
    fn a_link_shorter_than_two_robots_fails() {
        let overlay = square();
        let small = [robot("s", 0.5, 0.5, Some("differential"), None)];
        assert_eq!(
            find(&run(&overlay, &small, None), cat::LINK_FITS_TWO_ROBOTS).status,
            CheckStatus::Passed
        );
        let big = [robot("big", 1.0, 1.0, Some("differential"), None)];
        let checks = run(&overlay, &big, None);
        let c = find(&checks, cat::LINK_FITS_TWO_ROBOTS);
        assert_eq!(c.status, CheckStatus::Failed);
        assert!(
            c.detail.as_deref().unwrap_or("").contains("「big」"),
            "{c:?}"
        );
        assert!(
            c.detail.as_deref().unwrap_or("").contains("필요 1.41 m"),
            "{c:?}"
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
            c.detail.as_deref().unwrap_or("").contains("꺾임 90°"),
            "{c:?}"
        );
        assert!(
            c.detail
                .as_deref()
                .unwrap_or("")
                .contains("필요 1.50 m > 링크 1.00 m"),
            "{c:?}"
        );
        // A steering model without a radius is unknown, not fine.
        let blank = [robot("s", 0.5, 0.8, Some("steering"), None)];
        let c = find(&run(&overlay, &blank, None), cat::TURNING_RADIUS_FITS).clone();
        assert_eq!(c.status, CheckStatus::Skipped);
        assert!(
            c.detail
                .as_deref()
                .unwrap_or("")
                .contains("회전 반경이 없는"),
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
        assert_eq!(out[0].name, "amr · 「box」 적재");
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
        assert_eq!(out[0].name, "amr");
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
        let d = c.detail.as_deref().unwrap_or("");
        assert!(d.contains("ab (벽 1곳)"), "{d}");
        assert!(!d.contains("bc"), "{d}");
        assert!(!d.contains("cd"), "{d}");
    }
}
