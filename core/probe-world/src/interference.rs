//! Nodes that interfere: two nodes where a robot standing or turning on one
//! would reach with its safety fields into a robot on the other.
//!
//! A robot stands on any node but one it only passes, facing the way it comes
//! in or leaves by, and turns on the spot where it leaves on a heading other
//! than the one it came in with. Its body there is the rectangle it stands in
//! and, where it turns, the circle its corners sweep; its fields are that body
//! grown by their side margin, and by the front margin the way it comes in,
//! where it slows to stand with fields drawn for faster than it goes. Two
//! nodes interfere for two models when the
//! fields of one on its node touch the body of the other on the other node,
//! either way round: what a scanner stops a robot for, the margin counted once.
//! On each node the models are those that drive a link it is on. The layout
//! spaces such nodes apart, or traffic holds them as one. The fleet and the
//! promotion gate read this one table. See ADR-105.

use probe_math::float;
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
    /// How far the fields of one slowing to stand on a node reach past its
    /// body the way it comes in: further than its sides, as each field set
    /// is drawn for the top speed it allows and stays drawn while the robot
    /// slows through it. No less than [`side_margin_m`](Self::side_margin_m)
    /// counts. See ADR-105.
    pub front_margin_m: f64,
    /// Whether it turns on the spot; a steering robot does not.
    pub turns_on_spot: bool,
}

impl ModelOutline {
    /// The radius of the circle its corners sweep turning on the spot.
    #[must_use]
    pub fn sweep_m(&self) -> f64 {
        float::hypot(0.5 * self.length_m, 0.5 * self.width_m)
    }

    /// The farthest a corner of its side fields reaches from the centre.
    fn side_field_reach_m(&self) -> f64 {
        float::hypot(
            0.5 * self.length_m + self.side_margin_m,
            0.5 * self.width_m + self.side_margin_m,
        )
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
    /// Each two models, by index, one on `a` and the other on `b`, that
    /// interfere there, in order.
    pub models: Vec<(usize, usize)>,
    /// Whether a robot turns on the spot on `a`, on `b`.
    pub turns: (bool, bool),
}

/// A heading this close to another is the same one: a robot does not turn for
/// it.
const SAME_HEADING_RAD: f64 = 5.0 * PI / 180.0;

/// The pairs of `nodes` that interfere, in id order, by the `links` each of
/// `models` drives: `drives(m, i)` says whether `models[m]` drives `links[i]`.
/// A link to a node not among `nodes` is not driven.
pub fn interfering_pairs(
    nodes: &[SiteNode<'_>],
    links: &[SiteLink<'_>],
    models: &[ModelOutline],
    drives: impl Fn(usize, usize) -> bool,
) -> Vec<InterferingPair> {
    let mut outlines = node_outlines(nodes, links, models, &drives);
    outlines.sort_by(|a, b| a.id.cmp(b.id));
    pairs(&outlines)
}

/// A link and a node off it that interfere: a robot driving the link, `from`
/// to `to`, would reach with its safety fields into a robot standing or
/// turning on `node`, or that robot into it. Its ends are not counted: a
/// robot there is on the node, as [`interfering_pairs`] reads it.
#[derive(Debug, Clone, PartialEq)]
pub struct LinkNodePair {
    pub from: String,
    pub to: String,
    pub node: String,
    /// Each two models, by index, one driving the link and the other on the
    /// node, that interfere there, in order.
    pub models: Vec<(usize, usize)>,
    /// For each of `models`, the stretch of the link, m from its `from` end,
    /// that the driving robot's centre is within when the two interfere,
    /// to the end of the piece of the link it is read in, or on a curve to the
    /// readings either side, so a robot between two is not
    /// missed. A robot past it no longer reaches the node.
    pub along_m: Vec<(f64, f64)>,
}

/// How far apart (m), at most, a curved link is read along for the ground a
/// robot covers driving it.
const CURVE_STEP_M: f64 = 0.1;

/// The links and nodes off them that interfere (see [`LinkNodePair`]), by the
/// `links` each of `models` drives, in link order and then by node id.
///
/// Two nodes can lie far enough apart for robots standing on both, and the
/// way a link between others runs still bring a robot driving it into one of
/// them: a curve bulges out past its ends. What a robot covers driving a
/// straight link facing along it is one rectangle from end to end; on a curve,
/// or facing another way, it is read pose by pose.
pub fn interfering_link_nodes(
    nodes: &[SiteNode<'_>],
    links: &[SiteLink<'_>],
    models: &[ModelOutline],
    drives: impl Fn(usize, usize) -> bool,
) -> Vec<LinkNodePair> {
    let at: HashMap<&str, usize> = nodes.iter().enumerate().map(|(i, n)| (n.id, i)).collect();
    let outlines = node_outlines(nodes, links, models, &drives);
    let node_reach = outlines.iter().map(|o| o.reach).fold(0.0, f64::max);
    let field_reach = models
        .iter()
        .map(ModelOutline::side_field_reach_m)
        .fold(0.0, f64::max);
    let cell = node_reach + field_reach;
    if cell <= 0.0 {
        return Vec::new();
    }
    #[allow(clippy::cast_possible_truncation)]
    let key = |x: f64, y: f64| ((x / cell).floor() as i64, (y / cell).floor() as i64);
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, o) in outlines.iter().enumerate() {
        grid.entry(key(o.x, o.y)).or_default().push(i);
    }
    let mut found = Vec::new();
    for (i, link) in links.iter().enumerate() {
        let (Some(&from), Some(&to)) = (at.get(link.from), at.get(link.to)) else {
            continue;
        };
        let poses = link_poses(link, &nodes[from], &nodes[to]);
        let covers: Vec<(usize, Vec<CoverAlong>)> = models
            .iter()
            .enumerate()
            .filter(|(m, _)| drives(*m, i))
            .map(|(m, model)| (m, link_covers(&poses, link, model)))
            .collect();
        // Every cell the link's fields come within a node's reach of is looked
        // in once, along its whole length: a long straight cover spans many
        // cells, not only those round its middle.
        let fields = covers.iter().flat_map(|(_, list)| list);
        let bounds = fields.map(|(cover, _)| cover.fields.bounds());
        let Some((x0, y0, x1, y1)) =
            bounds.reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))
        else {
            continue;
        };
        let (lo, hi) = (
            key(x0 - node_reach, y0 - node_reach),
            key(x1 + node_reach, y1 + node_reach),
        );
        let near: Vec<usize> = (lo.0..=hi.0)
            .flat_map(|cx| (lo.1..=hi.1).map(move |cy| (cx, cy)))
            .flat_map(|k| grid.get(&k).into_iter().flatten().copied())
            .filter(|&j| outlines[j].id != link.from && outlines[j].id != link.to)
            .collect();
        let mut hits: HashMap<usize, Vec<MetAlong>> = HashMap::new();
        for (m, list) in &covers {
            for (cover, (lo, hi)) in list {
                let (cx, cy, reach) = cover.fields.circle();
                for &j in &near {
                    let node = &outlines[j];
                    // What a robot covers on a node lies within the node's
                    // reach, and its body within its fields: fields farther off
                    // than that meet neither. The circle round the fields is
                    // the cheaper test, so it goes first.
                    let (dx, dy, r) = (node.x - cx, node.y - cy, node.reach + reach);
                    if float::mul_add(dx, dx, dy * dy) > r * r
                        || cover.fields.distance_to(node.x, node.y) > node.reach
                    {
                        continue;
                    }
                    let pairs = hits.entry(j).or_default();
                    for on in &node.covers {
                        // Poses along a curve meet the same node over and over:
                        // a pair found already only widens its stretch, which
                        // a pose within it cannot.
                        let known = pairs.iter().position(|(p, _)| *p == (*m, on.model));
                        let within =
                            known.is_some_and(|i| pairs[i].1.0 <= *lo && *hi <= pairs[i].1.1);
                        if within
                            || !(cover.fields.overlaps(&on.body) || on.fields.overlaps(&cover.body))
                        {
                            continue;
                        }
                        // One cover alone holds the whole of a straight link.
                        let (lo, hi) = if list.len() == 1 {
                            met_along(cover, on, *hi)
                        } else {
                            (*lo, *hi)
                        };
                        if let Some(i) = known {
                            let along = &mut pairs[i].1;
                            *along = (along.0.min(lo), along.1.max(hi));
                        } else {
                            pairs.push(((*m, on.model), (lo, hi)));
                        }
                    }
                }
            }
        }
        let mut hits: Vec<(usize, Vec<MetAlong>)> = hits
            .into_iter()
            .filter(|(_, pairs)| !pairs.is_empty())
            .collect();
        hits.sort_by(|a, b| outlines[a.0].id.cmp(outlines[b.0].id));
        for (j, mut pairs) in hits {
            pairs.sort_unstable_by_key(|(models, _)| *models);
            let (models, along_m) = pairs.into_iter().unzip();
            found.push(LinkNodePair {
                from: link.from.to_owned(),
                to: link.to.to_owned(),
                node: outlines[j].id.to_owned(),
                models,
                along_m,
            });
        }
    }
    found
}

/// Two links whose robots interfere along part of each: a robot of model
/// `models.0` with its centre within `a_m` along `a` would reach with its
/// fields into a robot of model `models.1` with its centre within `b_m` along
/// `b`, or that one into it. Stretches are metres from each link's `from`
/// end. See [`interfering_link_spans`].
#[derive(Debug, Clone, PartialEq)]
pub struct LinkSpanPair {
    /// `(from, to)` of each link, `a` before `b` in link order.
    pub a: (String, String),
    pub b: (String, String),
    /// The models, by index, one driving `a` and the other `b`.
    pub models: (usize, usize),
    pub a_m: (f64, f64),
    pub b_m: (f64, f64),
}

/// How far apart (m), at most, a straight link is read along for where robots
/// on it meet robots on others.
const SPAN_STEP_M: f64 = 0.5;

/// How long (m), at most, one stretch runs along `a`.
///
/// Where two robots meet on lanes side by side is a band, each on its lane
/// beside the other, not every place on one against every place on the other:
/// a stretch is a box round its hits, so a long one would read robots at
/// opposite ends of the lanes as meeting.
const STRETCH_M: f64 = 1.0;

/// The stretches of two links where robots driving them interfere (see
/// [`LinkSpanPair`]), by the `links` each of `models` drives, in link order and
/// then by model.
///
/// Holds keep two robots off one link and off nodes that interfere; they do
/// not see two robots on different links passing too close, side by side or
/// across, nor a robot standing on a link with another passing by. A robot is
/// read every [`SPAN_STEP_M`] along a straight link, and every
/// [`CURVE_STEP_M`] along a curve, facing as the link has it; hits next to each
/// other along `a` make one stretch, no longer than [`STRETCH_M`], widened by
/// a step each way so a robot between two readings is not missed. A link is not paired with itself; two
/// links that share an end node are, as a robot just past the node and one
/// coming in to it are not kept apart by the node's hold. The drive shadow
/// reads this table. See ADR-103.
pub fn interfering_link_spans(
    nodes: &[SiteNode<'_>],
    links: &[SiteLink<'_>],
    models: &[ModelOutline],
    drives: impl Fn(usize, usize) -> bool,
) -> Vec<LinkSpanPair> {
    // Two robots meet only with their centres within the reach of one's fields
    // and the other's body, which is less than twice the farthest field reach.
    let cell = 2.0
        * models
            .iter()
            .map(ModelOutline::side_field_reach_m)
            .fold(0.0, f64::max);
    if cell <= 0.0 {
        return Vec::new();
    }
    let read = read_links(nodes, links, models, &drives);
    let mut meetings = meetings(&read.samples, cell);
    let mut keys: Vec<Meeting> = meetings.keys().copied().collect();
    keys.sort_unstable();
    let widen = |(lo, hi): (f64, f64), link: usize| {
        (
            (lo - read.steps[link]).max(0.0),
            (hi + read.steps[link]).min(read.lengths[link]),
        )
    };
    let mut found = Vec::new();
    for key in keys {
        let (a, b, model_a, model_b) = key;
        let mut hits = meetings.remove(&key).unwrap_or_default();
        hits.sort_by(|x, y| x.index.cmp(&y.index).then(x.on_b.total_cmp(&y.on_b)));
        let mut push = |stretch: Stretch| {
            found.push(span_pair(
                links,
                (a, b),
                (model_a, model_b),
                widen(stretch.along_a, a),
                widen(stretch.along_b, b),
            ));
        };
        let mut open: Option<Stretch> = None;
        for hit in hits {
            open = Some(match open {
                Some(stretch)
                    if hit.index <= stretch.last + 1
                        && hit.on_a - stretch.along_a.0 <= STRETCH_M =>
                {
                    stretch.with(&hit)
                }
                ended => {
                    if let Some(stretch) = ended {
                        push(stretch);
                    }
                    Stretch::at(&hit)
                }
            });
        }
        if let Some(stretch) = open {
            push(stretch);
        }
    }
    found
}

/// Two links and the model on each, by index: `(a, b, model on a, model on b)`
/// with `a` before `b`.
type Meeting = (usize, usize, usize, usize);

/// A reading on `a` that meets one on `b`: which reading along `a`, and each
/// robot's centre along its link, m.
#[derive(Debug, Clone, Copy)]
struct Hit {
    index: usize,
    on_a: f64,
    on_b: f64,
}

/// Hits next to each other along `a`: the last reading in it, and how far
/// along each link the robots' centres reach, m.
#[derive(Debug, Clone, Copy)]
struct Stretch {
    last: usize,
    along_a: (f64, f64),
    along_b: (f64, f64),
}

impl Stretch {
    const fn at(hit: &Hit) -> Self {
        Self {
            last: hit.index,
            along_a: (hit.on_a, hit.on_a),
            along_b: (hit.on_b, hit.on_b),
        }
    }

    fn with(self, hit: &Hit) -> Self {
        Self {
            last: hit.index,
            along_a: (self.along_a.0.min(hit.on_a), self.along_a.1.max(hit.on_a)),
            along_b: (self.along_b.0.min(hit.on_b), self.along_b.1.max(hit.on_b)),
        }
    }
}

/// Every robot read along every link a model drives, with each link's step
/// between readings and its length, m.
struct Readings {
    samples: Vec<Sample>,
    steps: Vec<f64>,
    lengths: Vec<f64>,
}

fn read_links(
    nodes: &[SiteNode<'_>],
    links: &[SiteLink<'_>],
    models: &[ModelOutline],
    drives: &impl Fn(usize, usize) -> bool,
) -> Readings {
    let at: HashMap<&str, usize> = nodes.iter().enumerate().map(|(i, n)| (n.id, i)).collect();
    let mut read = Readings {
        samples: Vec::new(),
        steps: vec![SPAN_STEP_M; links.len()],
        lengths: vec![0.0; links.len()],
    };
    for (i, link) in links.iter().enumerate() {
        let (Some(&from), Some(&to)) = (at.get(link.from), at.get(link.to)) else {
            continue;
        };
        let (along, step) = link_samples(link, &nodes[from], &nodes[to]);
        read.steps[i] = step;
        read.lengths[i] = along.last().map_or(0.0, |p| p.0);
        let facing = |travel: f64| match link.drive.orientation_type {
            OrientationType::Tangential => travel + link.drive.orientation,
            OrientationType::Global => link.drive.orientation,
        };
        for (m, model) in models.iter().enumerate() {
            if !drives(m, i) {
                continue;
            }
            let (l, w) = (0.5 * model.length_m, 0.5 * model.width_m);
            for (k, &(s, x, y, travel)) in along.iter().enumerate() {
                let face = facing(travel);
                let rect = |grow: f64| {
                    Shape::Rect(OrientedRect::in_frame(
                        x,
                        y,
                        face,
                        -(l + grow),
                        l + grow,
                        -(w + grow),
                        w + grow,
                    ))
                };
                read.samples.push(Sample {
                    link: i,
                    index: k,
                    s,
                    model: m,
                    x,
                    y,
                    fields: rect(model.side_margin_m),
                    body: rect(0.0),
                });
            }
        }
    }
    read
}

/// The readings of `samples` on two links that meet, by link and model pair,
/// looked for in a grid of `cell` (m) so each reading is tested only against
/// those in the cells round its own.
fn meetings(samples: &[Sample], cell: f64) -> HashMap<Meeting, Vec<Hit>> {
    #[allow(clippy::cast_possible_truncation)]
    let key = |x: f64, y: f64| ((x / cell).floor() as i64, (y / cell).floor() as i64);
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, p) in samples.iter().enumerate() {
        grid.entry(key(p.x, p.y)).or_default().push(i);
    }
    let mut found: HashMap<Meeting, Vec<Hit>> = HashMap::new();
    for p in samples {
        let (cx, cy) = key(p.x, p.y);
        for q in (cx - 1..=cx + 1)
            .flat_map(|gx| (cy - 1..=cy + 1).map(move |gy| (gx, gy)))
            .flat_map(|k| grid.get(&k).into_iter().flatten())
            .map(|&j| &samples[j])
            .filter(|q| q.link > p.link)
        {
            if p.fields.overlaps(&q.body) || q.fields.overlaps(&p.body) {
                found
                    .entry((p.link, q.link, p.model, q.model))
                    .or_default()
                    .push(Hit {
                        index: p.index,
                        on_a: p.s,
                        on_b: q.s,
                    });
            }
        }
    }
    found
}

/// One robot read on a link for [`interfering_link_spans`]: where its centre
/// is along the link and on the ground, and its fields and body there.
#[derive(Debug, Clone, Copy)]
struct Sample {
    link: usize,
    /// Which reading along the link, from its `from` end.
    index: usize,
    s: f64,
    model: usize,
    x: f64,
    y: f64,
    fields: Shape,
    body: Shape,
}

fn span_pair(
    links: &[SiteLink<'_>],
    (a, b): (usize, usize),
    models: (usize, usize),
    a_m: (f64, f64),
    b_m: (f64, f64),
) -> LinkSpanPair {
    let ends = |i: usize| (links[i].from.to_owned(), links[i].to.to_owned());
    LinkSpanPair {
        a: ends(a),
        b: ends(b),
        models,
        a_m,
        b_m,
    }
}

/// Where a robot driving `link` is read for [`interfering_link_spans`]: each
/// reading's distance along the link from its `from` end, position and the
/// heading it travels with, from end to end, and the step between readings.
/// A straight link of no length is read nowhere.
fn link_samples(
    link: &SiteLink<'_>,
    from: &SiteNode<'_>,
    to: &SiteNode<'_>,
) -> (Vec<(f64, f64, f64, f64)>, f64) {
    if link.curve.is_some() {
        let poses = link_poses(link, from, to);
        let mut s = 0.0;
        let mut out = Vec::with_capacity(poses.len());
        for (k, &(x, y, heading)) in poses.iter().enumerate() {
            if k > 0 {
                let (px, py, _) = poses[k - 1];
                s += float::hypot(x - px, y - py);
            }
            out.push((s, x, y, heading));
        }
        return (out, CURVE_STEP_M);
    }
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let length = float::hypot(dx, dy);
    if length <= 1e-9 {
        return (Vec::new(), SPAN_STEP_M);
    }
    let heading = float::atan2(dy, dx);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let steps = (length / SPAN_STEP_M).ceil().max(1.0) as usize;
    #[allow(clippy::cast_precision_loss)]
    let out = (0..=steps)
        .map(|k| {
            let t = k as f64 / steps as f64;
            (length * t, from.x + dx * t, from.y + dy * t, heading)
        })
        .collect();
    #[allow(clippy::cast_precision_loss)]
    let step = length / steps as f64;
    (out, step)
}

/// Where a robot driving `link` is, read along it: each pose's position and
/// the heading it travels with. A straight link is its two ends; one of no
/// length is none.
fn link_poses(link: &SiteLink<'_>, from: &SiteNode<'_>, to: &SiteNode<'_>) -> Vec<(f64, f64, f64)> {
    if let Some(curve) = link.curve {
        let (u0, u1) = curve.domain();
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let steps = (curve.length() / CURVE_STEP_M).ceil().max(1.0) as usize;
        return (0..=steps)
            .map(|k| {
                #[allow(clippy::cast_precision_loss)]
                let p = curve.at(u0 + (u1 - u0) * k as f64 / steps as f64);
                (p.x, p.y, p.heading)
            })
            .collect();
    }
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    if float::hypot(dx, dy) <= 1e-9 {
        return Vec::new();
    }
    let heading = float::atan2(dy, dx);
    vec![(from.x, from.y, heading), (to.x, to.y, heading)]
}

/// What `model` covers driving `link` through `poses` (see [`link_poses`]),
/// each cover with the stretch of the link, m from its `from` end, its centre
/// is within there: on a straight link, facing along it or within
/// [`SAME_HEADING_RAD`] of it, one rectangle from end to end wide enough for
/// the body as it faces, for the whole link; else its body at each pose, for
/// the way from the pose before to the pose after.
///
/// Its fields reach the side margin past its body, and the front margin the
/// way it travels: a robot that slows near another, as its warning fields
/// have it do, still drives with a field set longer ahead than its sides, and
/// one turning on the spot beside its way sweeps its corners into that set.
/// See ADR-105.
fn link_covers(
    poses: &[(f64, f64, f64)],
    link: &SiteLink<'_>,
    model: &ModelOutline,
) -> Vec<CoverAlong> {
    let facing = |travel: f64| match link.drive.orientation_type {
        OrientationType::Tangential => travel + link.drive.orientation,
        OrientationType::Global => link.drive.orientation,
    };
    let (l, w, margin) = (
        0.5 * model.length_m,
        0.5 * model.width_m,
        model.side_margin_m,
    );
    // Past the side margin, how much further its fields reach the way it
    // travels.
    let ahead = (model.front_margin_m - margin).max(0.0);
    let rect = |x: f64, y: f64, heading: f64, grow: f64, reach: [f64; 4]| {
        Shape::Rect(OrientedRect::in_frame(
            x,
            y,
            heading,
            -(l + grow + reach[0]),
            l + grow + reach[1],
            -(w + grow + reach[2]),
            w + grow + reach[3],
        ))
    };
    if let ([(x, y, travel), (x1, y1, _)], None) = (poses, link.curve) {
        let (face, run) = (facing(*travel), float::hypot(x1 - x, y1 - y));
        let off = angle_between(face, *travel).min(angle_between(face + PI, *travel));
        if off <= SAME_HEADING_RAD {
            // A body facing `off` its way reaches past its own width to the side
            // and past its own length ahead: the rectangle along the way is the
            // one that holds it.
            let (sin, cos) = float::sin_cos(off);
            let along_way = |grow: f64, further: f64| {
                let (half_length, half_width) = (l + grow, w + grow);
                let (reach, aside) = (
                    half_length * cos + half_width * sin,
                    half_length * sin + half_width * cos,
                );
                Shape::Rect(OrientedRect::in_frame(
                    *x,
                    *y,
                    *travel,
                    -reach,
                    run + reach + further,
                    -aside,
                    aside,
                ))
            };
            let cover = Cover {
                model: 0,
                fields: along_way(margin, ahead),
                body: along_way(0.0, 0.0),
            };
            return vec![(cover, (0.0, run))];
        }
        // Facing across its way, it is read pose by pose as on a curve.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let steps = (run / CURVE_STEP_M).ceil().max(1.0) as usize;
        #[allow(clippy::cast_precision_loss)]
        let step = run / steps as f64;
        return (0..=steps)
            .map(|k| {
                #[allow(clippy::cast_precision_loss)]
                let t = k as f64 / steps as f64;
                let (px, py) = (x + (x1 - x) * t, y + (y1 - y) * t);
                let cover = Cover {
                    model: 0,
                    fields: rect(px, py, face, margin, toward(*travel - face, ahead)),
                    body: rect(px, py, face, 0.0, [0.0; 4]),
                };
                let s = run * t;
                (cover, ((s - step).max(0.0), (s + step).min(run)))
            })
            .collect();
    }
    let mut along = Vec::with_capacity(poses.len());
    let mut s = 0.0;
    for (k, (x, y, _)) in poses.iter().enumerate() {
        if let Some((px, py, _)) = k.checked_sub(1).map(|j| poses[j]) {
            s += float::hypot(x - px, y - py);
        }
        along.push(s);
    }
    poses
        .iter()
        .enumerate()
        .map(|(k, (x, y, travel))| {
            let face = facing(*travel);
            let cover = Cover {
                model: 0,
                fields: rect(*x, *y, face, margin, toward(*travel - face, ahead)),
                body: rect(*x, *y, face, 0.0, [0.0; 4]),
            };
            let before = along[k.saturating_sub(1)];
            let after = along[(k + 1).min(along.len() - 1)];
            (cover, (before, after))
        })
        .collect()
}

/// The stretch of a straight link of length `run`, m from its `from` end, that a robot
/// driving it has its centre within when it meets one `on` a node: of the pieces the link is
/// read in, no longer than [`SPAN_STEP_M`], the first to the last that meets it. `cover` is
/// what the robot covers over the whole link, and meets `on`; that is judged there, so that
/// how the link is cut says nothing of whether the two interfere.
fn met_along(cover: &Cover, on: &Cover, run: f64) -> (f64, f64) {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let pieces = (run / SPAN_STEP_M).ceil().max(1.0) as usize;
    #[allow(clippy::cast_precision_loss)]
    let end = |k: usize| run * (k as f64 / pieces as f64);
    let meets = |k: usize| {
        let (short, past) = (end(k), run - end(k + 1));
        cover.fields.cut(short, past).overlaps(&on.body)
            || on.fields.overlaps(&cover.body.cut(short, past))
    };
    let first = (0..pieces).find(|k| meets(*k));
    let last = (0..pieces).rev().find(|k| meets(*k));
    first
        .zip(last)
        .map_or((0.0, run), |(first, last)| (end(first), end(last + 1)))
}

/// The ways `models` are on each of `nodes`, by the `links` each drives (see
/// [`interfering_pairs`]); a node no model stands or turns on is left out.
fn node_outlines<'a>(
    nodes: &[SiteNode<'a>],
    links: &[SiteLink<'_>],
    models: &[ModelOutline],
    drives: &impl Fn(usize, usize) -> bool,
) -> Vec<NodeOutline<'a>> {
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
        for m in 0..models.len() {
            if drives(m, i) {
                ends[from]
                    .leave
                    .push((m, facing(leave), link.drive.rotation_allowed));
                ends[to].arrive.push((m, facing(arrive), arrive));
            }
        }
    }
    nodes
        .iter()
        .zip(&ends)
        .filter_map(|(node, ends)| NodeOutline::new(node, ends, models))
        .collect()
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
    (float::hypot(dx, dy) > 1e-9).then(|| {
        let heading = float::atan2(dy, dx);
        (heading, heading)
    })
}

/// What the models do at a node, by model index: the headings they leave it by,
/// each with whether its link lets them turn to take it, and those they arrive
/// with, each with the heading they travel in on.
#[derive(Debug, Clone, Default)]
struct Ends {
    leave: Vec<(usize, f64, bool)>,
    arrive: Vec<(usize, f64, f64)>,
}

/// What a robot covers on a node, or its fields do: the rectangle it stands in
/// facing one way, or the circle its corners sweep turning there.
#[derive(Debug, Clone, Copy)]
enum Shape {
    Rect(OrientedRect),
    Circle { x: f64, y: f64, r: f64 },
}

impl Shape {
    fn overlaps(&self, other: &Self) -> bool {
        match (self, other) {
            // Shapes whose circles do not meet do not either; the circles are
            // far cheaper to test than the rectangles.
            (Self::Rect(a), Self::Rect(b)) => {
                let ((ax, ay, ar), (bx, by, br)) = (self.circle(), other.circle());
                let (dx, dy, r) = (bx - ax, by - ay, ar + br);
                float::mul_add(dx, dx, dy * dy) <= r * r && a.overlaps(b)
            }
            (Self::Circle { x, y, r }, Self::Rect(rect))
            | (Self::Rect(rect), Self::Circle { x, y, r }) => rect_distance(rect, *x, *y) <= *r,
            (
                Self::Circle { x, y, r },
                Self::Circle {
                    x: x2,
                    y: y2,
                    r: r2,
                },
            ) => float::hypot(x2 - x, y2 - y) <= r + r2,
        }
    }

    /// The rectangle without the first `short` (m) of it along its heading and the last
    /// `past`; a circle, which no way is covered by, as it is.
    fn cut(&self, short: f64, past: f64) -> Self {
        let Self::Rect(rect) = *self else {
            return *self;
        };
        let (sin, cos) = float::sin_cos(rect.heading);
        let on = 0.5 * (short - past);
        Self::Rect(OrientedRect {
            cx: rect.cx + on * cos,
            cy: rect.cy + on * sin,
            half_length: rect.half_length - 0.5 * (short + past),
            ..rect
        })
    }

    /// The circle it lies in, `(x, y, r)`.
    fn circle(&self) -> (f64, f64, f64) {
        match *self {
            Self::Rect(rect) => (
                rect.cx,
                rect.cy,
                float::hypot(rect.half_length, rect.half_width),
            ),
            Self::Circle { x, y, r } => (x, y, r),
        }
    }

    /// The box it lies in, `(x0, y0, x1, y1)`.
    fn bounds(&self) -> (f64, f64, f64, f64) {
        match self {
            Self::Rect(rect) => rect.corners().iter().fold(
                (f64::MAX, f64::MAX, f64::MIN, f64::MIN),
                |(x0, y0, x1, y1), &(x, y)| (x0.min(x), y0.min(y), x1.max(x), y1.max(y)),
            ),
            Self::Circle { x, y, r } => (x - r, y - r, x + r, y + r),
        }
    }

    /// How far `(x, y)` lies from it; 0 inside it.
    fn distance_to(&self, x: f64, y: f64) -> f64 {
        match self {
            Self::Rect(rect) => rect_distance(rect, x, y),
            Self::Circle { x: cx, y: cy, r } => (float::hypot(x - cx, y - cy) - r).max(0.0),
        }
    }
}

/// One way a model is on a node: its fields and its body there.
#[derive(Debug, Clone, Copy)]
struct Cover {
    model: usize,
    fields: Shape,
    body: Shape,
}

/// What a model covers driving a link, with the stretch of the link, m from
/// its `from` end, its centre is within there (see [`link_covers`]).
type CoverAlong = (Cover, (f64, f64));

/// Two models, one driving a link and the other on a node off it, that
/// interfere, with the stretch of the link the first one's centre is within
/// when they do.
type MetAlong = ((usize, usize), (f64, f64));

/// How far `(x, y)` lies from `rect`; 0 inside it.
fn rect_distance(rect: &OrientedRect, x: f64, y: f64) -> f64 {
    let (sin, cos) = float::sin_cos(rect.heading);
    let (dx, dy) = (x - rect.cx, y - rect.cy);
    let along = float::mul_add(dx, cos, dy * sin).abs() - rect.half_length;
    let across = float::mul_add(-dx, sin, dy * cos).abs() - rect.half_width;
    float::hypot(along.max(0.0), across.max(0.0))
}

/// The ways models are on one node.
struct NodeOutline<'a> {
    id: &'a str,
    x: f64,
    y: f64,
    /// The farthest any of its fields reaches from the node.
    reach: f64,
    covers: Vec<Cover>,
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
            covers: Vec::new(),
            turns: false,
        };
        for (m, model) in models.iter().enumerate() {
            let arrive: Vec<(f64, f64)> = ends
                .arrive
                .iter()
                .filter(|e| e.0 == m)
                .map(|e| (e.1, e.2))
                .collect();
            let leave: Vec<(f64, bool)> = ends
                .leave
                .iter()
                .filter(|e| e.0 == m)
                .map(|e| (e.1, e.2))
                .collect();
            let turning = model.turns_on_spot
                && node.turns
                && arrive.iter().any(|(a, _)| {
                    leave
                        .iter()
                        .any(|(l, may_turn)| *may_turn && angle_between(*a, *l) > SAME_HEADING_RAD)
                });
            let margin = model.side_margin_m;
            if turning {
                let r = model.sweep_m();
                outline.push(Cover {
                    model: m,
                    fields: Shape::Circle {
                        x,
                        y,
                        r: r + margin,
                    },
                    body: Shape::Circle { x, y, r },
                });
                outline.turns = true;
            }
            if !node.stands {
                continue;
            }
            let (l, w) = (0.5 * model.length_m, 0.5 * model.width_m);
            // Past the side margin, how much further the fields of one coming
            // in reach the way it travels; none when they reach no further.
            let ahead = model.front_margin_m - margin;
            let arrivals = arrive
                .iter()
                .map(|(facing, travel)| (*facing, (ahead > 0.0).then_some(*travel)));
            let mut faced: Vec<(f64, Option<f64>)> = Vec::new();
            for (heading, travel) in arrivals.chain(leave.iter().map(|e| (e.0, None))) {
                // A body faced either way round is the same rectangle, and so
                // are its fields where they reach as far the same way.
                if faced.iter().any(|(seen, seen_travel)| {
                    angle_between(*seen, heading).min(angle_between(*seen + PI, heading))
                        <= SAME_HEADING_RAD
                        && match (seen_travel, travel) {
                            (None, None) => true,
                            (Some(before), Some(now)) => {
                                angle_between(*before, now) <= SAME_HEADING_RAD
                            }
                            _ => false,
                        }
                }) {
                    continue;
                }
                faced.push((heading, travel));
                let rect = |grow: f64, reach: [f64; 4]| {
                    Shape::Rect(OrientedRect::in_frame(
                        x,
                        y,
                        heading,
                        -(l + grow + reach[0]),
                        l + grow + reach[1],
                        -(w + grow + reach[2]),
                        w + grow + reach[3],
                    ))
                };
                outline.push(Cover {
                    model: m,
                    fields: rect(
                        margin,
                        travel.map_or([0.0; 4], |way| toward(way - heading, ahead)),
                    ),
                    body: rect(0.0, [0.0; 4]),
                });
            }
        }
        (!outline.covers.is_empty()).then_some(outline)
    }

    /// Adds `cover`, its reach measured from the node: fields grown further
    /// one way are not centred on it.
    fn push(&mut self, cover: Cover) {
        let (cx, cy, r) = cover.fields.circle();
        self.reach = self.reach.max(float::hypot(cx - self.x, cy - self.y) + r);
        self.covers.push(cover);
    }
}

/// How much further each side of a rectangle reaches, `[back, front, right,
/// left]` in its own frame, for fields grown by `by` the way a robot travels
/// at `relative` to its heading: the side nearest that way.
fn toward(relative: f64, by: f64) -> [f64; 4] {
    let (sin, cos) = float::sin_cos(relative);
    let mut reach = [0.0; 4];
    let side = if cos.abs() >= sin.abs() {
        usize::from(cos > 0.0)
    } else {
        2 + usize::from(sin > 0.0)
    };
    reach[side] = by;
    reach
}

/// The angle between two headings, 0 to π.
fn angle_between(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(TAU);
    d.min(TAU - d)
}

/// The interfering pairs of `outlines` (sorted by id), found through a grid of
/// cells twice the farthest reach wide, so a pair lies in neighbouring cells.
fn pairs(outlines: &[NodeOutline<'_>]) -> Vec<InterferingPair> {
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
                let distance = float::hypot(b.x - a.x, b.y - a.y);
                if distance > a.reach + b.reach {
                    continue;
                }
                let mut models: Vec<(usize, usize)> = a
                    .covers
                    .iter()
                    .flat_map(|ca| b.covers.iter().map(move |cb| (ca, cb)))
                    .filter(|(ca, cb)| ca.fields.overlaps(&cb.body) || cb.fields.overlaps(&ca.body))
                    .map(|(ca, cb)| (ca.model, cb.model))
                    .collect();
                models.sort_unstable();
                models.dedup();
                if !models.is_empty() {
                    found.push(InterferingPair {
                        a: a.id.to_owned(),
                        b: b.id.to_owned(),
                        distance_m: distance,
                        models,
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

    /// A body 2.1 m long and 1.3 m wide with a 0.3 m margin: fields 2.7 ×
    /// 1.9 m standing, a 1.24 m sweep turning and its fields 1.54 m.
    fn carrier() -> ModelOutline {
        ModelOutline {
            id: "carrier".to_owned(),
            length_m: 2.1,
            width_m: 1.3,
            side_margin_m: 0.3,
            front_margin_m: 0.3,
            turns_on_spot: true,
        }
    }

    fn small() -> ModelOutline {
        ModelOutline {
            id: "small".to_owned(),
            length_m: 0.8,
            width_m: 0.6,
            side_margin_m: 0.3,
            front_margin_m: 0.3,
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

    fn every(_: usize, _: usize) -> bool {
        true
    }

    fn ids(pairs: &[InterferingPair]) -> Vec<(&str, &str)> {
        pairs.iter().map(|p| (p.a.as_str(), p.b.as_str())).collect()
    }

    fn pair<'p>(pairs: &'p [InterferingPair], a: &str, b: &str) -> Option<&'p InterferingPair> {
        pairs.iter().find(|p| p.a == a && p.b == b)
    }

    /// One robot behind another on a lane: fields 1.35 m ahead of one, the body
    /// of the other 1.05 m back from its node, so nodes 2.3 m apart interfere
    /// and 2.5 m apart do not; the margin counts once, not on both robots.
    #[test]
    fn nodes_in_a_row_closer_than_fields_and_body_interfere() {
        for (gap, expected) in [(2.3, true), (2.5, false)] {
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

    /// Lanes side by side, not linked: fields 0.95 m to the side of one, the
    /// body of the other 0.65 m.
    #[test]
    fn nodes_on_lanes_side_by_side_interfere_across_fields_and_body() {
        for (gap, expected) in [(1.5, true), (1.7, false)] {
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

    /// A robot turning at a corner reaches 1.54 m round it with its fields, so
    /// a robot standing beside the corner clear of its fields ahead is inside.
    #[test]
    fn a_corner_a_robot_turns_on_reaches_round_to_the_side() {
        // Corner `c`: in from the west, out to the north. `s` stands 2.1 m east
        // of it on a lane running north, its body 0.65 m to either side.
        let nodes = [
            node("w", -5.0, 0.0),
            node("c", 0.0, 0.0),
            node("n", 0.0, 5.0),
            node("s", 2.1, 0.0),
            node("s2", 2.1, -5.0),
        ];
        let links = [link("w", "c"), link("c", "n"), link("s2", "s")];
        let pairs = interfering_pairs(&nodes, &links, &[carrier()], every);
        assert_eq!(pair(&pairs, "c", "s").map(|p| p.turns), Some((true, false)));

        // Neither link lets it turn: `c`'s fields end 1.35 m ahead of it and
        // `s`'s 0.95 m beside it, short of the other's body either way.
        let no_turn = links.map(|mut l| {
            l.drive.rotation_allowed = false;
            l
        });
        let pairs = interfering_pairs(&nodes, &no_turn, &[carrier()], every);
        assert!(pair(&pairs, "c", "s").is_none(), "{pairs:?}");

        // 2.3 m off, `s` is clear: past `c`'s fields by its body, and `c`'s
        // sweep is its body, not grown, against `s`'s fields.
        let mut far = nodes;
        far[3].x = 2.3;
        far[4].x = 2.3;
        let pairs = interfering_pairs(&far, &links, &[carrier()], every);
        assert!(pair(&pairs, "c", "s").is_none(), "{pairs:?}");
    }

    /// Each robot's fields reach as far as its own margin: with margins of
    /// 0.5 and 0.1 m on bodies 1 m square, nodes 1.3 m apart interfere for a
    /// wide-margined robot on either node, not for two narrow ones.
    #[test]
    fn each_robot_reaches_by_its_own_margin() {
        let square = |id: &str, side_margin_m| ModelOutline {
            id: id.to_owned(),
            length_m: 1.0,
            width_m: 1.0,
            side_margin_m,
            front_margin_m: side_margin_m,
            turns_on_spot: false,
        };
        let models = [square("wide", 0.5), square("narrow", 0.1)];
        let nodes = [node("a", 0.0, 0.0), node("b", 1.3, 0.0)];
        let pairs = interfering_pairs(&nodes, &[link("a", "b")], &models, every);
        assert_eq!(
            pair(&pairs, "a", "b").map(|p| p.models.clone()),
            Some(vec![(0, 0), (0, 1), (1, 0)])
        );
    }

    /// The models on a node are those that drive a link it is on, and a pair
    /// names the two models that interfere there: two carriers 2 m apart do,
    /// a carrier and a small robot do not.
    #[test]
    fn a_node_only_a_small_model_drives_to_takes_the_small_outline() {
        let nodes = [
            node("a", 0.0, 0.0),
            node("b", 2.0, 0.0),
            node("c", 4.0, 0.0),
        ];
        let links = [link("a", "b"), link("b", "c")];
        let models = [carrier(), small()];
        let pairs = interfering_pairs(&nodes, &links, &models, |m, _| models[m].id == "small");
        assert!(
            pairs.is_empty(),
            "two small robots 2 m apart clear: {pairs:?}"
        );
        let pairs = interfering_pairs(&nodes, &links, &models, every);
        assert_eq!(ids(&pairs), [("a", "b"), ("b", "c")]);
        assert_eq!(pairs[0].models, [(0, 0)]);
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
    /// and never turns; a dead end left forward is turned on. A lane 1.5 m
    /// beside the contact meets its fields either way.
    #[test]
    fn a_contact_backed_out_of_is_not_turned_on_and_a_dead_end_is() {
        let contact = |turns| {
            [
                node("e", 0.0, 0.0),
                SiteNode {
                    turns,
                    ..node("k", 0.0, 2.5)
                },
                node("l", 1.5, 2.5),
                node("l2", 1.5, 10.0),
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
            node("s", 2.1, 0.0),
            node("s2", 2.1, -5.0),
        ];
        let links = [link("w", "c"), link("c", "n"), link("s2", "s")];
        let pairs = interfering_pairs(&nodes, &links, &[steering], every);
        assert!(pair(&pairs, "c", "s").is_none(), "{pairs:?}");
    }

    fn link_node<'p>(
        pairs: &'p [LinkNodePair],
        from: &str,
        to: &str,
        node: &str,
    ) -> Option<&'p LinkNodePair> {
        pairs
            .iter()
            .find(|p| p.from == from && p.to == to && p.node == node)
    }

    /// A curve bulging out past its ends reaches a node whose robot stands
    /// clear of the robots on both ends: the curve and the node interfere,
    /// though no two nodes do. Each end is left out, being a node.
    #[test]
    fn a_curve_interferes_with_a_node_its_bulge_reaches() {
        let half_circle = Nurbs::arc([95.0, 5.0], 0.0, [95.0, 9.0]).unwrap();
        let nodes = [
            node("s", 95.0, 5.0),
            node("e", 95.0, 9.0),
            node("c", 98.0, 9.0),
            node("c2", 101.0, 9.0),
        ];
        let links = [
            SiteLink {
                curve: Some(&half_circle),
                ..link("s", "e")
            },
            link("c2", "c"),
            link("c", "e"),
        ];
        let node_pairs = interfering_pairs(&nodes, &links, &[carrier()], every);
        assert!(pair(&node_pairs, "c", "e").is_none(), "{node_pairs:?}");
        assert!(pair(&node_pairs, "c", "s").is_none(), "{node_pairs:?}");

        let pairs = interfering_link_nodes(&nodes, &links, &[carrier()], every);
        assert_eq!(
            link_node(&pairs, "s", "e", "c").map(|p| p.models.clone()),
            Some(vec![(0, 0)]),
            "{pairs:?}"
        );
        assert!(
            pairs.iter().all(|p| p.node != p.from && p.node != p.to),
            "{pairs:?}"
        );
        // The half circle, 2π m round, meets `c`, level with `e`, over its half
        // from the crown, π m along, on toward `e`, and not at either end.
        let along = link_node(&pairs, "s", "e", "c").map(|p| p.along_m.clone());
        assert!(
            along.as_deref().is_some_and(|along| {
                let (lo, hi) = along[0];
                2.5 < lo && lo < PI + 0.5 && 5.0 < hi && hi < TAU - 0.2
            }),
            "{along:?}"
        );

        let far = [
            node("s", 95.0, 5.0),
            node("e", 95.0, 9.0),
            node("c", 101.0, 9.0),
            node("c2", 104.0, 9.0),
        ];
        let pairs = interfering_link_nodes(&far, &links, &[carrier()], every);
        assert!(link_node(&pairs, "s", "e", "c").is_none(), "{pairs:?}");

        let no_curves = |_: usize, i: usize| i != 0;
        let pairs = interfering_link_nodes(&nodes, &links, &[carrier()], no_curves);
        assert!(link_node(&pairs, "s", "e", "c").is_none(), "{pairs:?}");
    }

    /// A straight link reaches a node beside it whose robot stands within its
    /// fields of the way, and none farther off.
    #[test]
    fn a_straight_link_interferes_with_a_node_beside_its_way() {
        let nodes = |off: f64| {
            [
                node("a", 0.0, 0.0),
                node("b", 10.0, 0.0),
                node("c", 5.0, off),
                node("d", 15.0, off),
            ]
        };
        let links = [link("a", "b"), link("c", "d")];
        let near = nodes(1.5);
        let pairs = interfering_link_nodes(&near, &links, &[carrier()], every);
        assert!(link_node(&pairs, "a", "b", "c").is_some(), "{pairs:?}");
        assert!(link_node(&pairs, "c", "d", "a").is_none(), "{pairs:?}");

        let clear = nodes(3.0);
        let pairs = interfering_link_nodes(&clear, &links, &[carrier()], every);
        assert!(link_node(&pairs, "a", "b", "c").is_none(), "{pairs:?}");
    }

    /// Only round a node beside a straight link does a robot driving it meet one there: past
    /// it, or well short of it, neither reaches the other. Wherever along the link the two do,
    /// read in small steps, the stretch has it, facing along the way or a little off it.
    #[test]
    fn a_straight_link_meets_a_node_beside_its_way_only_round_it() {
        let reaching = ModelOutline {
            front_margin_m: 0.9,
            ..carrier()
        };
        for (x, degrees) in [(3.0, 0.0), (3.0, 4.0), (0.4, 0.0), (28.7, -4.0)] {
            let nodes = [
                node("a", 0.0, 0.0),
                node("b", 30.0, 0.0),
                node("c", x, 1.45),
                node("d", x, 21.45),
            ];
            let facing = LinkDrive {
                orientation_type: OrientationType::Global,
                orientation: f64::to_radians(degrees),
                ..LinkDrive::default()
            };
            let driven = SiteLink {
                drive: facing,
                ..link("a", "b")
            };
            let links = [driven, link("c", "d")];
            let models = [reaching.clone()];
            let pairs = interfering_link_nodes(&nodes, &links, &models, every);
            let along = link_node(&pairs, "a", "b", "c").expect("it meets the node");
            let (lo, hi) = along.along_m[0];
            assert!(hi - lo < 6.0, "{x} m along: {lo} – {hi}");
            assert!(lo <= x && x <= hi, "{x} m along: {lo} – {hi}");

            let at_node = node_outlines(&nodes, &links, &models, &every);
            let at_node = at_node.iter().find(|o| o.id == "c").expect("its outline");
            for step in 0..=3_000_u32 {
                let s = f64::from(step) * 0.01;
                let here = link_covers(&[(s, 0.0, 0.0), (s + 1e-6, 0.0, 0.0)], &driven, &models[0]);
                let meets = |on: &Cover| {
                    let robot = &here[0].0;
                    robot.fields.overlaps(&on.body) || on.fields.overlaps(&robot.body)
                };
                if at_node.covers.iter().any(meets) {
                    assert!(lo <= s && s <= hi, "met at {s}, not in {lo} – {hi}");
                }
            }
        }
    }

    /// A robot driving a straight link a few degrees off its way reaches farther
    /// to the side than one facing along it: 1.63 m off, a node beside the way
    /// is clear of a robot facing along it and within the fields of one facing
    /// 4 degrees off, either way round; 3 m off it is clear of both.
    #[test]
    fn a_straight_link_keeps_the_width_of_a_body_facing_off_its_way() {
        let nodes = |off: f64| {
            [
                node("a", 0.0, 0.0),
                node("b", 10.0, 0.0),
                node("c", 5.0, off),
                node("d", 15.0, off),
            ]
        };
        let facing = |degrees: f64| {
            [
                SiteLink {
                    drive: LinkDrive {
                        orientation_type: OrientationType::Global,
                        orientation: degrees.to_radians(),
                        ..LinkDrive::default()
                    },
                    ..link("a", "b")
                },
                link("c", "d"),
            ]
        };
        let along = interfering_link_nodes(&nodes(1.63), &facing(0.0), &[carrier()], every);
        assert!(link_node(&along, "a", "b", "c").is_none(), "{along:?}");
        for degrees in [4.0, -4.0, 176.0, 184.0] {
            let links = facing(degrees);
            let near = interfering_link_nodes(&nodes(1.63), &links, &[carrier()], every);
            assert!(
                link_node(&near, "a", "b", "c").is_some(),
                "{degrees} degrees: {near:?}"
            );
            let clear = interfering_link_nodes(&nodes(3.0), &links, &[carrier()], every);
            assert!(
                link_node(&clear, "a", "b", "c").is_none(),
                "{degrees} degrees: {clear:?}"
            );
        }
    }

    /// A long straight link reaches a node beside it near either end, far from
    /// its middle, as much as one beside its middle.
    #[test]
    fn a_long_straight_link_interferes_with_a_node_beside_either_end() {
        for x in [2.0, 15.0, 28.0] {
            let nodes = [
                node("a", 0.0, 0.0),
                node("b", 30.0, 0.0),
                node("c", x, 1.5),
                node("d", x, 11.5),
            ];
            let links = [link("a", "b"), link("c", "d")];
            let pairs = interfering_link_nodes(&nodes, &links, &[carrier()], every);
            assert!(
                link_node(&pairs, "a", "b", "c").is_some(),
                "x {x}: {pairs:?}"
            );
        }
    }

    /// A robot coming in west to stand on `n` reaches 1 m past its body that
    /// way, as far as the body of one standing on `s` 2.6 m west: the two
    /// interfere, which by the side margin alone they would not. Coming in
    /// east instead, its fields reach the other way and they do not.
    #[test]
    fn a_robot_coming_in_reaches_by_its_front_margin_the_way_it_travels() {
        let reaching = [ModelOutline {
            front_margin_m: 1.0,
            ..carrier()
        }];
        let nodes = |from_x: f64| {
            [
                node("n", 0.0, 0.0),
                node("in", from_x, 0.0),
                node("s", -2.6, 0.0),
                node("s0", -2.6, -5.0),
            ]
        };
        let links = [link("in", "n"), link("s0", "s")];
        let west = nodes(5.0);
        assert!(interfering_pairs(&west, &links, &[carrier()], every).is_empty());
        let pairs = interfering_pairs(&west, &links, &reaching, every);
        assert_eq!(ids(&pairs), [("n", "s")]);

        let east = nodes(-5.0);
        let pairs = interfering_pairs(&east, &links, &reaching, every);
        assert!(pair(&pairs, "n", "s").is_none(), "{pairs:?}");

        // A curve whose bulge comes to 2.5 m west of `n` reaches the fields of
        // one coming in west, not those by the side margin alone.
        let half_circle = Nurbs::arc([-4.5, -2.0], 0.0, [-4.5, 2.0]).unwrap();
        let nodes = [
            node("n", 0.0, 0.0),
            node("in", 5.0, 0.0),
            node("c0", -4.5, -2.0),
            node("c1", -4.5, 2.0),
        ];
        let links = [
            link("in", "n"),
            SiteLink {
                curve: Some(&half_circle),
                ..link("c0", "c1")
            },
        ];
        let by_side = interfering_link_nodes(&nodes, &links, &[carrier()], every);
        assert!(
            link_node(&by_side, "c0", "c1", "n").is_none(),
            "{by_side:?}"
        );
        let ahead = interfering_link_nodes(&nodes, &links, &reaching, every);
        assert!(link_node(&ahead, "c0", "c1", "n").is_some(), "{ahead:?}");
    }

    /// A robot driving into a curve that turns off its lane short of a node
    /// where another turns on the spot reaches the turning corners by its
    /// front margin, as a robot slowing beside it drives with a field set
    /// longer ahead than its sides: the curve and the node interfere, which by
    /// the side margin alone they would not.
    #[test]
    fn a_robot_driving_past_a_turning_node_reaches_it_by_its_front_margin() {
        let module = |front_margin_m: f64| ModelOutline {
            id: "module".to_owned(),
            length_m: 2.1,
            width_m: 1.283,
            side_margin_m: 0.3,
            front_margin_m,
            turns_on_spot: true,
        };
        let bend = Nurbs::arc([4.0, 0.0], PI, [4.0, -4.0]).unwrap();
        let nodes = [
            node("lane", 7.5, 0.0),
            node("in", 4.0, 0.0),
            node("out", 4.0, -4.0),
            node("t", 0.0, 0.0),
            node("dock", 0.0, 4.0),
            node("west", -4.0, 0.0),
        ];
        let links = [
            link("lane", "in"),
            SiteLink {
                curve: Some(&bend),
                ..link("in", "out")
            },
            link("dock", "t"),
            link("t", "west"),
        ];
        let by_side = interfering_link_nodes(&nodes, &links, &[module(0.3)], every);
        assert!(
            link_node(&by_side, "in", "out", "t").is_none(),
            "{by_side:?}"
        );
        let ahead = interfering_link_nodes(&nodes, &links, &[module(0.81)], every);
        assert!(link_node(&ahead, "in", "out", "t").is_some(), "{ahead:?}");
    }

    /// Lanes side by side: fields 0.95 m to the side of one carrier and the
    /// body of the other 0.65 m, so 10 m lanes 1.5 m apart interfere end to
    /// end and 1.7 m apart do not.
    #[test]
    fn lanes_side_by_side_interfere_along_their_length() {
        for (gap, expected) in [(1.5, true), (1.7, false)] {
            let nodes = [
                node("a0", 0.0, 0.0),
                node("a1", 10.0, 0.0),
                node("b0", 0.0, gap),
                node("b1", 10.0, gap),
            ];
            let links = [link("a0", "a1"), link("b0", "b1")];
            let spans = interfering_link_spans(&nodes, &links, &[carrier()], every);
            assert_eq!(!spans.is_empty(), expected, "gap {gap}: {spans:?}");
            if expected {
                for span in &spans {
                    assert_eq!(span.a, ("a0".to_owned(), "a1".to_owned()));
                    assert_eq!(span.b, ("b0".to_owned(), "b1".to_owned()));
                    assert_eq!(span.models, (0, 0));
                    assert!(span.a_m.1 - span.a_m.0 <= STRETCH_M + 2.0 * SPAN_STEP_M + 1e-9);
                    // Beside each other: one's fields 1.35 m ahead of its
                    // centre reach the other's body 1.05 m behind its own.
                    let band = 1.35 + 1.05 + 2.0 * SPAN_STEP_M;
                    assert!(span.b_m.0 >= span.a_m.0 - band, "{span:?}");
                    assert!(span.b_m.1 <= span.a_m.1 + band, "{span:?}");
                }
                let from = spans.iter().map(|s| s.a_m.0).fold(f64::MAX, f64::min);
                let to = spans.iter().map(|s| s.a_m.1).fold(0.0, f64::max);
                assert!(from < 1e-9 && (to - 10.0).abs() < 1e-9);
                assert!(
                    !spans.iter().any(|s| s.a_m.1 >= 10.0 && s.b_m.0 <= 0.0),
                    "opposite ends do not meet"
                );
            }
        }
    }

    /// Lanes that cross in the middle interfere only round the crossing, as
    /// far out as the fields of one reach the body of the other across it.
    #[test]
    fn lanes_that_cross_interfere_round_the_crossing() {
        let nodes = [
            node("w", -5.0, 0.0),
            node("e", 5.0, 0.0),
            node("s", 0.0, -5.0),
            node("n", 0.0, 5.0),
        ];
        let links = [link("w", "e"), link("s", "n")];
        let spans = interfering_link_spans(&nodes, &links, &[carrier()], every);
        assert!(!spans.is_empty());
        // Head on to the other's side: its fields 1.05 + 0.3 ahead, the
        // other's body 0.65 to its side, a step of widening each way.
        let reach = 1.05 + 0.3 + 0.65;
        let lo = spans.iter().map(|s| s.a_m.0).fold(f64::MAX, f64::min);
        let hi = spans.iter().map(|s| s.a_m.1).fold(0.0, f64::max);
        assert!((5.0 - reach - 0.6..5.0 - reach + 0.3).contains(&lo), "{lo}");
        assert!((5.0 + reach - 0.3..5.0 + reach + 0.6).contains(&hi), "{hi}");
        for span in &spans {
            assert!(span.b_m.0 > 2.0 && span.b_m.1 < 8.0, "{spans:?}");
        }
    }

    /// A link is not paired with itself, links a model does not drive are not
    /// read, and two links meeting at a node interfere round it, each model
    /// pair its own stretch.
    #[test]
    fn a_link_alone_or_undriven_meets_nothing_and_links_meet_at_their_node() {
        let nodes = [
            node("a", 0.0, 0.0),
            node("b", 5.0, 0.0),
            node("c", 10.0, 0.0),
        ];
        let alone = interfering_link_spans(&nodes, &[link("a", "b")], &[carrier()], every);
        assert!(alone.is_empty());
        let links = [link("a", "b"), link("b", "c")];
        let undriven = interfering_link_spans(&nodes, &links, &[carrier()], |_, i| i == 0);
        assert!(undriven.is_empty());
        let spans = interfering_link_spans(&nodes, &links, &[carrier(), small()], every);
        assert!(!spans.is_empty());
        for span in &spans {
            assert!(span.a_m.1 > 4.0 && span.b_m.0 < 1.0, "round b: {span:?}");
        }
        assert!(spans.iter().any(|s| s.models == (0, 1)));
        assert!(spans.iter().any(|s| s.models == (1, 0)));
    }
}
