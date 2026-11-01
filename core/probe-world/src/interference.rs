//! Nodes that interfere: two nodes where robots standing or turning on them
//! would reach into each other's safety fields.
//!
//! A robot stands on any node but one it only passes, facing the way it comes
//! in or leaves by, and turns on the spot where it leaves on a heading other
//! than the one it came in with. Its outline there is its body grown by its
//! fields' side margin, and where it turns also the circle its corners sweep,
//! grown the same. On each node the outlines are those of the models that
//! drive a link it is on. Two nodes whose outlines overlap interfere: the
//! layout spaces them apart, or traffic holds them as one. The fleet and the
//! promotion gate read this one table. See ADR-105.

use std::collections::HashMap;
use std::f64::consts::{PI, TAU};

use probe_math::OrientedRect;
use probe_math::nurbs::Nurbs;

use crate::entity::{LinkDrive, OrientationType, RouteLink, RouteNode, node_constraint};

/// A robot model as the table reads it, m.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelOutline {
    pub id: String,
    /// Along its heading.
    pub length_m: f64,
    pub width_m: f64,
    /// How far its safety fields reach past the body's sides.
    pub side_margin_m: f64,
    /// Whether it turns on the spot; a steering robot does not.
    pub turns_on_spot: bool,
}

impl ModelOutline {
    /// The radius of the circle its corners sweep turning on the spot, grown by
    /// the margin.
    #[must_use]
    pub fn sweep_m(&self) -> f64 {
        (0.5 * self.length_m).hypot(0.5 * self.width_m) + self.side_margin_m
    }
}

/// An enabled node as the table reads it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SiteNode<'a> {
    pub id: &'a str,
    pub x: f64,
    pub y: f64,
    /// Whether a robot may stand on it: not a node it only passes.
    pub stands: bool,
    /// Whether a robot may turn on the spot on it.
    pub turns: bool,
}

impl<'a> SiteNode<'a> {
    #[must_use]
    pub fn of(node: &'a RouteNode) -> Self {
        Self {
            id: &node.id,
            x: node.position.x,
            y: node.position.y,
            stands: !node.has_constraint(node_constraint::NO_STOP),
            turns: !node.has_constraint(node_constraint::NO_ROTATION),
        }
    }
}

/// An enabled link between two enabled nodes as the table reads it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SiteLink<'a> {
    pub from: &'a str,
    pub to: &'a str,
    /// `None` = straight.
    pub curve: Option<&'a Nurbs>,
    pub drive: LinkDrive,
}

impl<'a> SiteLink<'a> {
    #[must_use]
    pub fn of(link: &'a RouteLink) -> Self {
        Self {
            from: &link.from,
            to: &link.to,
            curve: link.trajectory.as_ref(),
            drive: link.drive.unwrap_or_default(),
        }
    }
}

/// Two nodes that interfere, `a` before `b` by id.
#[derive(Debug, Clone, PartialEq)]
pub struct InterferingPair {
    pub a: String,
    pub b: String,
    /// Between the two nodes.
    pub distance_m: f64,
    /// The models whose outlines on `a` and on `b` overlap, the farthest
    /// reaching such two.
    pub models: (String, String),
    /// Whether a robot turns on the spot on `a`, on `b`.
    pub turns: (bool, bool),
}

/// A heading this close to another is the same one: a robot does not turn for
/// it.
const SAME_HEADING_RAD: f64 = 5.0 * PI / 180.0;

/// The pairs of `nodes` that interfere, in id order, by the `links` each of
/// `models` drives: `drives(model, i)` says whether it drives `links[i]`. A
/// link to a node not among `nodes` is not driven.
pub fn interfering_pairs(
    nodes: &[SiteNode<'_>],
    links: &[SiteLink<'_>],
    models: &[ModelOutline],
    drives: impl Fn(&ModelOutline, usize) -> bool,
) -> Vec<InterferingPair> {
    let at: HashMap<&str, usize> = nodes.iter().enumerate().map(|(i, n)| (n.id, i)).collect();
    let mut ends = vec![Ends::default(); nodes.len()];
    for (i, link) in links.iter().enumerate() {
        let (Some(&from), Some(&to)) = (at.get(link.from), at.get(link.to)) else {
            continue;
        };
        let Some((leave, arrive)) = travel_headings(link, &nodes[from], &nodes[to]) else {
            continue;
        };
        let facing = |travel: f64| match link.drive.orientation_type {
            OrientationType::Tangential => travel + link.drive.orientation,
            OrientationType::Global => link.drive.orientation,
        };
        for (m, model) in models.iter().enumerate() {
            if drives(model, i) {
                ends[from]
                    .leave
                    .push((m, facing(leave), link.drive.rotation_allowed));
                ends[to].arrive.push((m, facing(arrive)));
            }
        }
    }
    let mut outlines: Vec<NodeOutline<'_>> = nodes
        .iter()
        .zip(&ends)
        .filter_map(|(node, ends)| NodeOutline::new(node, ends, models))
        .collect();
    outlines.sort_by(|a, b| a.id.cmp(b.id));
    pairs(&outlines, models)
}

/// The headings a robot travelling `link` leaves its `from` node and arrives at
/// its `to` node with; `None` for a straight link of no length.
fn travel_headings(
    link: &SiteLink<'_>,
    from: &SiteNode<'_>,
    to: &SiteNode<'_>,
) -> Option<(f64, f64)> {
    if let Some(curve) = link.curve {
        return Some((curve.start_heading(), curve.end_heading()));
    }
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    (dx.hypot(dy) > 1e-9).then(|| {
        let heading = dy.atan2(dx);
        (heading, heading)
    })
}

/// What the models do at a node, by model index: the headings they leave it by,
/// each with whether its link lets them turn to take it, and those they arrive
/// with.
#[derive(Debug, Clone, Default)]
struct Ends {
    leave: Vec<(usize, f64, bool)>,
    arrive: Vec<(usize, f64)>,
}

/// What a robot covers on a node: its grown body facing one way, or the grown
/// circle its corners sweep turning there.
#[derive(Debug, Clone, Copy)]
enum Shape {
    Body(OrientedRect),
    Sweep { x: f64, y: f64, r: f64 },
}

impl Shape {
    fn overlaps(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Body(a), Self::Body(b)) => a.overlaps(b),
            (Self::Sweep { x, y, r }, Self::Body(rect))
            | (Self::Body(rect), Self::Sweep { x, y, r }) => rect_distance(rect, *x, *y) <= *r,
            (
                Self::Sweep { x, y, r },
                Self::Sweep {
                    x: x2,
                    y: y2,
                    r: r2,
                },
            ) => (x2 - x).hypot(y2 - y) <= r + r2,
        }
    }
}

/// How far `(x, y)` lies from `rect`; 0 inside it.
fn rect_distance(rect: &OrientedRect, x: f64, y: f64) -> f64 {
    let (sin, cos) = rect.heading.sin_cos();
    let (dx, dy) = (x - rect.cx, y - rect.cy);
    let along = dx.mul_add(cos, dy * sin).abs() - rect.half_length;
    let across = (-dx).mul_add(sin, dy * cos).abs() - rect.half_width;
    along.max(0.0).hypot(across.max(0.0))
}

/// The outlines on one node, each with the index of its model.
struct NodeOutline<'a> {
    id: &'a str,
    x: f64,
    y: f64,
    /// The farthest any of its outlines reaches from the node.
    reach: f64,
    shapes: Vec<(usize, Shape)>,
    turns: bool,
}

impl<'a> NodeOutline<'a> {
    fn new(node: &SiteNode<'a>, ends: &Ends, models: &[ModelOutline]) -> Option<Self> {
        let (x, y) = (node.x, node.y);
        let mut outline = Self {
            id: node.id,
            x,
            y,
            reach: 0.0,
            shapes: Vec::new(),
            turns: false,
        };
        for (m, model) in models.iter().enumerate() {
            let arrive: Vec<f64> = ends
                .arrive
                .iter()
                .filter(|e| e.0 == m)
                .map(|e| e.1)
                .collect();
            let leave: Vec<(f64, bool)> = ends
                .leave
                .iter()
                .filter(|e| e.0 == m)
                .map(|e| (e.1, e.2))
                .collect();
            let turning = model.turns_on_spot
                && node.turns
                && arrive.iter().any(|a| {
                    leave
                        .iter()
                        .any(|(l, may_turn)| *may_turn && angle_between(*a, *l) > SAME_HEADING_RAD)
                });
            if turning {
                let r = model.sweep_m();
                outline.push(m, Shape::Sweep { x, y, r }, r);
                outline.turns = true;
            }
            if !node.stands {
                continue;
            }
            let (l, w) = (
                0.5f64.mul_add(model.length_m, model.side_margin_m),
                0.5f64.mul_add(model.width_m, model.side_margin_m),
            );
            let mut faced: Vec<f64> = Vec::new();
            for heading in arrive.iter().copied().chain(leave.iter().map(|e| e.0)) {
                // A body faced either way round is the same rectangle.
                if faced.iter().any(|f| {
                    angle_between(*f, heading).min(angle_between(*f + PI, heading))
                        <= SAME_HEADING_RAD
                }) {
                    continue;
                }
                faced.push(heading);
                let body = OrientedRect::in_frame(x, y, heading, -l, l, -w, w);
                outline.push(m, Shape::Body(body), l.hypot(w));
            }
        }
        (!outline.shapes.is_empty()).then_some(outline)
    }

    fn push(&mut self, model: usize, shape: Shape, reach: f64) {
        self.shapes.push((model, shape));
        self.reach = self.reach.max(reach);
    }
}

/// The angle between two headings, 0 to π.
fn angle_between(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(TAU);
    d.min(TAU - d)
}

/// The overlapping pairs of `outlines` (sorted by id), found through a grid of
/// cells twice the farthest reach wide, so a pair lies in neighbouring cells.
fn pairs(outlines: &[NodeOutline<'_>], models: &[ModelOutline]) -> Vec<InterferingPair> {
    let cell = 2.0 * outlines.iter().map(|o| o.reach).fold(0.0, f64::max);
    if cell <= 0.0 {
        return Vec::new();
    }
    #[allow(clippy::cast_possible_truncation)]
    let key = |o: &NodeOutline<'_>| ((o.x / cell).floor() as i64, (o.y / cell).floor() as i64);
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, o) in outlines.iter().enumerate() {
        grid.entry(key(o)).or_default().push(i);
    }
    let mut found = Vec::new();
    for (i, a) in outlines.iter().enumerate() {
        let (cx, cy) = key(a);
        for (dx, dy) in (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (dx, dy))) {
            for &j in grid.get(&(cx + dx, cy + dy)).into_iter().flatten() {
                if j <= i {
                    continue;
                }
                let b = &outlines[j];
                let distance = (b.x - a.x).hypot(b.y - a.y);
                if distance > a.reach + b.reach {
                    continue;
                }
                let reach = |m: usize, n: usize| models[m].sweep_m() + models[n].sweep_m();
                let hit = a
                    .shapes
                    .iter()
                    .flat_map(|sa| b.shapes.iter().map(move |sb| (sa, sb)))
                    .filter(|(sa, sb)| sa.1.overlaps(&sb.1))
                    .max_by(|p, q| reach(p.0.0, p.1.0).total_cmp(&reach(q.0.0, q.1.0)));
                if let Some((sa, sb)) = hit {
                    found.push(InterferingPair {
                        a: a.id.to_owned(),
                        b: b.id.to_owned(),
                        distance_m: distance,
                        models: (models[sa.0].id.clone(), models[sb.0].id.clone()),
                        turns: (a.turns, b.turns),
                    });
                }
            }
        }
    }
    found.sort_by(|p, q| (&p.a, &p.b).cmp(&(&q.a, &q.b)));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A body 2.1 m long and 1.3 m wide with a 0.3 m margin: 2.7 × 1.9 m
    /// standing, a 1.53 m sweep turning.
    fn carrier() -> ModelOutline {
        ModelOutline {
            id: "carrier".to_owned(),
            length_m: 2.1,
            width_m: 1.3,
            side_margin_m: 0.3,
            turns_on_spot: true,
        }
    }

    fn small() -> ModelOutline {
        ModelOutline {
            id: "small".to_owned(),
            length_m: 0.8,
            width_m: 0.6,
            side_margin_m: 0.3,
            turns_on_spot: true,
        }
    }

    fn node(id: &str, x: f64, y: f64) -> SiteNode<'_> {
        SiteNode {
            id,
            x,
            y,
            stands: true,
            turns: true,
        }
    }

    fn link<'a>(from: &'a str, to: &'a str) -> SiteLink<'a> {
        SiteLink {
            from,
            to,
            curve: None,
            drive: LinkDrive::default(),
        }
    }

    fn every(_: &ModelOutline, _: usize) -> bool {
        true
    }

    fn ids(pairs: &[InterferingPair]) -> Vec<(&str, &str)> {
        pairs.iter().map(|p| (p.a.as_str(), p.b.as_str())).collect()
    }

    fn pair<'p>(pairs: &'p [InterferingPair], a: &str, b: &str) -> Option<&'p InterferingPair> {
        pairs.iter().find(|p| p.a == a && p.b == b)
    }

    /// One robot behind another on a lane: grown bodies 2.7 m long, so nodes
    /// 2.5 m apart interfere and 2.8 m apart do not.
    #[test]
    fn nodes_in_a_row_closer_than_two_grown_half_bodies_interfere() {
        for (gap, expected) in [(2.5, true), (2.8, false)] {
            let nodes = [
                node("a", 0.0, 0.0),
                node("b", gap, 0.0),
                node("c", 2.0 * gap, 0.0),
            ];
            let links = [link("a", "b"), link("b", "c")];
            let pairs = interfering_pairs(&nodes, &links, &[carrier()], every);
            assert_eq!(!pairs.is_empty(), expected, "gap {gap}");
            if expected {
                assert_eq!(ids(&pairs), [("a", "b"), ("b", "c")]);
                assert_eq!(
                    pairs[0].turns,
                    (false, false),
                    "a straight lane turns nobody"
                );
                assert!((pairs[0].distance_m - gap).abs() < 1e-9);
            }
        }
    }

    /// Lanes side by side, not linked: grown bodies 1.9 m wide.
    #[test]
    fn nodes_on_lanes_side_by_side_interfere_across_the_grown_width() {
        for (gap, expected) in [(1.8, true), (2.0, false)] {
            let nodes = [
                node("a1", 0.0, 0.0),
                node("a2", 10.0, 0.0),
                node("b1", 0.0, gap),
                node("b2", 10.0, gap),
            ];
            let links = [link("a1", "a2"), link("b1", "b2")];
            let pairs = interfering_pairs(&nodes, &links, &[carrier()], every);
            assert_eq!(pair(&pairs, "a1", "b1").is_some(), expected, "gap {gap}");
        }
    }

    /// A robot turning at a corner sweeps 1.53 m round it, so a robot standing
    /// beside the corner clear of the corner robot's body is still inside.
    #[test]
    fn a_corner_a_robot_turns_on_reaches_round_to_the_side() {
        // Corner `c`: in from the west, out to the north. `s` stands 2.4 m east
        // of it on a lane running north, its grown body 0.95 m to either side.
        let nodes = [
            node("w", -5.0, 0.0),
            node("c", 0.0, 0.0),
            node("n", 0.0, 5.0),
            node("s", 2.4, 0.0),
            node("s2", 2.4, -5.0),
        ];
        let links = [link("w", "c"), link("c", "n"), link("s2", "s")];
        let pairs = interfering_pairs(&nodes, &links, &[carrier()], every);
        assert_eq!(pair(&pairs, "c", "s").map(|p| p.turns), Some((true, false)));

        // Neither link lets it turn: 2.4 m apart, the bodies alone (1.35 m
        // ahead of `c`, 0.95 m beside `s`) do not meet.
        let no_turn = links.map(|mut l| {
            l.drive.rotation_allowed = false;
            l
        });
        let pairs = interfering_pairs(&nodes, &no_turn, &[carrier()], every);
        assert!(pair(&pairs, "c", "s").is_none(), "{pairs:?}");
    }

    /// The outline on a node is of the models that drive a link it is on.
    #[test]
    fn a_node_only_a_small_model_drives_to_takes_the_small_outline() {
        let nodes = [
            node("a", 0.0, 0.0),
            node("b", 2.0, 0.0),
            node("c", 4.0, 0.0),
        ];
        let links = [link("a", "b"), link("b", "c")];
        let models = [carrier(), small()];
        let pairs = interfering_pairs(&nodes, &links, &models, |m, _| m.id == "small");
        assert!(
            pairs.is_empty(),
            "two small robots 2 m apart clear: {pairs:?}"
        );
        let pairs = interfering_pairs(&nodes, &links, &models, every);
        assert_eq!(ids(&pairs), [("a", "b"), ("b", "c")]);
        assert_eq!(
            pairs[0].models,
            ("carrier".to_owned(), "carrier".to_owned())
        );
    }

    /// Nobody stands on a node it only passes.
    #[test]
    fn a_node_robots_only_pass_has_no_robot_standing_on_it() {
        let mut nodes = [
            node("a", 0.0, 0.0),
            node("b", 2.5, 0.0),
            node("c", 5.0, 0.0),
        ];
        nodes[1].stands = false;
        let links = [link("a", "b"), link("b", "c")];
        let pairs = interfering_pairs(&nodes, &links, &[carrier()], every);
        assert!(pairs.is_empty(), "{pairs:?}");
    }

    /// A dock's contact, driven into forward and backed out of, faces one way
    /// and never turns; a dead end left forward is turned on. A lane 1.8 m
    /// beside the contact meets its grown body either way.
    #[test]
    fn a_contact_backed_out_of_is_not_turned_on_and_a_dead_end_is() {
        let contact = |turns| {
            [
                node("e", 0.0, 0.0),
                SiteNode {
                    turns,
                    ..node("k", 0.0, 2.5)
                },
                node("l", 1.8, 2.5),
                node("l2", 1.8, 10.0),
            ]
        };
        let out = |orientation| SiteLink {
            drive: LinkDrive {
                orientation,
                ..LinkDrive::default()
            },
            ..link("k", "e")
        };
        let nodes = contact(false);
        let links = [link("e", "k"), out(PI), link("l2", "l")];
        let pairs = interfering_pairs(&nodes, &links, &[carrier()], every);
        assert_eq!(
            pair(&pairs, "k", "l").map(|p| p.turns),
            Some((false, false)),
            "{pairs:?}"
        );

        let nodes = contact(true);
        let links = [link("e", "k"), out(0.0), link("l2", "l")];
        let pairs = interfering_pairs(&nodes, &links, &[carrier()], every);
        assert_eq!(
            pair(&pairs, "k", "l").map(|p| p.turns),
            Some((true, false)),
            "{pairs:?}"
        );
    }

    #[test]
    fn a_steering_robot_does_not_turn_on_the_spot() {
        let steering = ModelOutline {
            turns_on_spot: false,
            ..carrier()
        };
        let nodes = [
            node("w", -5.0, 0.0),
            node("c", 0.0, 0.0),
            node("n", 0.0, 5.0),
            node("s", 2.4, 0.0),
            node("s2", 2.4, -5.0),
        ];
        let links = [link("w", "c"), link("c", "n"), link("s2", "s")];
        let pairs = interfering_pairs(&nodes, &links, &[steering], every);
        assert!(pair(&pairs, "c", "s").is_none(), "{pairs:?}");
    }
}
