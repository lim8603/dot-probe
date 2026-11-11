//! The route network of a seed: one-way lanes along the building's axes,
//! lane pairs for two-way aisles with right-hand traffic, right-turn arcs
//! where perpendicular lanes cross, U-turn rings between the lanes of a pair,
//! and dead-end branches to ports, chargers and wait spots.
//!
//! Points are whole millimetres, so lanes meeting at a point share one node.
//! A left turn and a straight run take the crossing node itself: an arc
//! across the opposite lanes would cross them away from any node, which the
//! promotion gate refuses. See ADR-096.

use std::collections::{BTreeMap, BTreeSet};

use probe_world::nurbs::Nurbs;

/// A point in whole millimetres.
pub type Pt = (i64, i64);

/// The point nearest `(x, y)` metres.
#[must_use]
#[allow(
    clippy::cast_possible_truncation,
    reason = "site coordinates stay within a few kilometres"
)]
pub fn pt(x: f64, y: f64) -> Pt {
    ((x * 1000.0).round() as i64, (y * 1000.0).round() as i64)
}

/// `p` in metres.
#[must_use]
#[allow(
    clippy::cast_precision_loss,
    reason = "millimetre coordinates stay far below 2^52"
)]
pub fn xy(p: Pt) -> [f64; 2] {
    [p.0 as f64 / 1000.0, p.1 as f64 / 1000.0]
}

/// Metres between two points.
#[must_use]
pub fn dist(a: Pt, b: Pt) -> f64 {
    let (a, b) = (xy(a), xy(b));
    (b[0] - a[0]).hypot(b[1] - a[1])
}

/// What a lane is for; the drawing and the report tell them apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaneKind {
    /// Along a long wall.
    Perimeter,
    /// Down the middle of the building.
    Spine,
    /// Across the building, at a zone or segment boundary.
    Cross,
    /// Down the middle of a band of equipment rows.
    Band,
    /// A single one-way lane: a stocker's port lane, a wait bank's collector.
    Local,
}

/// A one-way lane from `a` to `b`, along one axis.
#[derive(Debug, Clone)]
pub struct Lane {
    pub a: Pt,
    pub b: Pt,
    /// Unit step along the lane: one of `(±1, 0)`, `(0, ±1)`.
    pub d: (i64, i64),
    pub kind: LaneKind,
    /// One lane of a two-way pair.
    pub paired: bool,
}

impl Lane {
    /// Millimetres from `a` to `p` when `p` lies on the lane.
    #[must_use]
    pub fn along(&self, p: Pt) -> Option<i64> {
        let (dx, dy) = self.d;
        if (p.0 - self.a.0) * dy - (p.1 - self.a.1) * dx != 0 {
            return None;
        }
        let t = (p.0 - self.a.0) * dx + (p.1 - self.a.1) * dy;
        let length = (self.b.0 - self.a.0).abs() + (self.b.1 - self.a.1).abs();
        (0..=length).contains(&t).then_some(t)
    }

    /// Radians, map frame.
    #[must_use]
    #[allow(clippy::cast_precision_loss, reason = "a unit step converts exactly")]
    pub fn heading(&self) -> f64 {
        (self.d.1 as f64).atan2(self.d.0 as f64)
    }

    fn horizontal(&self) -> bool {
        self.d.1 == 0
    }
}

/// A two-way aisle: its centre line and the stretch it runs, in metres.
#[derive(Debug, Clone, Copy)]
pub struct Run {
    pub centre: f64,
    pub lo: f64,
    pub hi: f64,
}

/// What a dead-end branch leads to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BranchKind {
    /// A port's contact node inside a dock: driven into forwards, backed out of.
    Port,
    /// A charger's contact node, docked like a port.
    Charger,
    /// A wait spot at the end of a pocket.
    Wait,
}

/// A dead end from a lane node `root` to `end`, one link each way.
#[derive(Debug, Clone)]
pub struct Branch {
    pub root: Pt,
    pub end: Pt,
    pub kind: BranchKind,
    /// The end node's id.
    pub id: String,
    /// The lane width a pocket's links declare; docks are judged by their shape.
    pub width: Option<f64>,
}

/// A curved link from `from` to `to`, leaving `from` heading `heading`.
#[derive(Debug, Clone, Copy)]
struct Arc {
    from: Pt,
    to: Pt,
    heading: f64,
    uturn: bool,
}

/// A link of the built network.
#[derive(Debug, Clone)]
pub struct Edge {
    pub kind: EdgeKind,
    pub curve: Option<Nurbs>,
    /// Measured lane width (m), for links the walls do not bound.
    pub width: Option<f64>,
}

/// What a link of the built network is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EdgeKind {
    Lane(LaneKind),
    Turn,
    UTurn,
    /// From one lane of a pair across to a port's entry node on the other.
    Connector,
    /// Into a dock's contact node, precise, facing along.
    DockIn,
    /// Back out of a dock, precise, facing the way it came in.
    DockOut,
    /// Into or out of a wait pocket.
    Pocket,
}

/// What a node of the built network is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NodeRole {
    Path,
    Contact(String),
    Charger(String),
    Wait(String),
}

/// The built network: every node and link, keyed by position.
#[derive(Debug, Default)]
pub struct Graph {
    pub nodes: BTreeMap<Pt, NodeRole>,
    pub links: BTreeMap<(Pt, Pt), Edge>,
    /// Path nodes dropped for having no way in or no way out.
    pub dropped: usize,
}

/// The network as it is laid out, before nodes and links exist.
#[derive(Debug)]
pub struct Net {
    /// Half the distance between the two lanes of a pair (m).
    pub half_gap: f64,
    /// Right-turn arc radius (m).
    pub turn_radius: f64,
    /// Longest link along a lane (m).
    pub step: f64,
    /// Shortest link: two of the largest robot stand on its ends (m).
    pub min_link: f64,
    pub lanes: Vec<Lane>,
    pub runs_h: Vec<Run>,
    pub runs_v: Vec<Run>,
    arcs: Vec<Arc>,
    crossings: Vec<(usize, usize, Pt)>,
    pub branches: Vec<Branch>,
    connectors: Vec<(Pt, Pt)>,
    /// Nodes set on a lane for a robot to wait on between two junctions.
    holds: Vec<Pt>,
    /// Turns left square because their arc would stand too near another stop.
    pub arcs_skipped: usize,
}

impl Net {
    #[must_use]
    pub fn new(half_gap: f64, turn_radius: f64, step: f64, min_link: f64) -> Self {
        Self {
            half_gap,
            turn_radius,
            step,
            min_link,
            lanes: Vec::new(),
            runs_h: Vec::new(),
            runs_v: Vec::new(),
            arcs: Vec::new(),
            crossings: Vec::new(),
            branches: Vec::new(),
            connectors: Vec::new(),
            holds: Vec::new(),
            arcs_skipped: 0,
        }
    }

    /// Adds a one-way lane from `a` to `b` (m); they share an axis.
    pub fn lane(&mut self, a: [f64; 2], b: [f64; 2], kind: LaneKind, paired: bool) {
        let (a, b) = (pt(a[0], a[1]), pt(b[0], b[1]));
        let d = ((b.0 - a.0).signum(), (b.1 - a.1).signum());
        debug_assert!(d.0 == 0 || d.1 == 0, "a lane runs along an axis");
        self.lanes.push(Lane {
            a,
            b,
            d,
            kind,
            paired,
        });
    }

    /// A two-way aisle along `y = centre` from `x0` to `x1`: east-bound on the
    /// south side, west-bound on the north.
    pub fn h_pair(&mut self, centre: f64, x0: f64, x1: f64, kind: LaneKind) {
        let h = self.half_gap;
        self.lane([x0, centre - h], [x1, centre - h], kind, true);
        self.lane([x1, centre + h], [x0, centre + h], kind, true);
        self.runs_h.push(Run {
            centre,
            lo: x0,
            hi: x1,
        });
    }

    /// A two-way aisle along `x = centre` from `y0` to `y1`: north-bound on the
    /// east side, south-bound on the west.
    pub fn v_pair(&mut self, centre: f64, y0: f64, y1: f64, kind: LaneKind) {
        let h = self.half_gap;
        self.lane([centre + h, y0], [centre + h, y1], kind, true);
        self.lane([centre - h, y1], [centre - h, y0], kind, true);
        self.runs_v.push(Run {
            centre,
            lo: y0,
            hi: y1,
        });
    }

    /// A node on whichever lanes `p` lies on, for a robot to wait on between
    /// two junctions in a row: without one, the stretch between them is cut
    /// wherever its link lengths fall, and the node a robot waits on for the
    /// next junction can stand at that junction's very edge.
    pub fn hold(&mut self, p: Pt) {
        self.holds.push(p);
    }

    /// The lanes `p` lies on.
    #[must_use]
    pub fn lanes_at(&self, p: Pt, paired_only: bool) -> Vec<usize> {
        self.lanes
            .iter()
            .enumerate()
            .filter(|(_, l)| (!paired_only || l.paired) && l.along(p).is_some())
            .map(|(i, _)| i)
            .collect()
    }

    /// Where perpendicular lanes cross, and a right-turn arc wherever a robot
    /// may turn right there. Turns between two lane pairs are tried first; an
    /// arc whose end would stand nearer than `min_link` to another stop on its
    /// lane is left out and the turn stays square at the crossing node.
    pub fn junctions(&mut self) {
        self.crossings.clear();
        let mut candidates = Vec::new();
        for (i, li) in self.lanes.iter().enumerate() {
            for (o, lo) in self.lanes.iter().enumerate() {
                if li.horizontal() == lo.horizontal() {
                    continue;
                }
                let c = if li.horizontal() {
                    (lo.a.0, li.a.1)
                } else {
                    (li.a.0, lo.a.1)
                };
                if li.along(c).is_none() || lo.along(c).is_none() {
                    continue;
                }
                if i < o {
                    self.crossings.push((i, o, c));
                }
                // A right turn turns clockwise.
                let turn = li.d.0 * lo.d.1 - li.d.1 * lo.d.0;
                if turn >= 0 {
                    continue;
                }
                let r = pt(self.turn_radius, 0.0).0;
                let p1 = (c.0 - li.d.0 * r, c.1 - li.d.1 * r);
                let p2 = (c.0 + lo.d.0 * r, c.1 + lo.d.1 * r);
                if li.along(p1).is_none() || lo.along(p2).is_none() {
                    continue;
                }
                let pairs = u8::from(!(li.paired && lo.paired));
                candidates.push((pairs, i, o, p1, p2, li.heading()));
            }
        }
        candidates.sort_by_key(|c| (c.0, c.3, c.4));
        let mut stops: BTreeMap<usize, BTreeSet<Pt>> = BTreeMap::new();
        for (i, lane) in self.lanes.iter().enumerate() {
            let own = stops.entry(i).or_default();
            own.insert(lane.a);
            own.insert(lane.b);
            own.extend(self.holds.iter().filter(|&&p| lane.along(p).is_some()));
        }
        for &(i, o, c) in &self.crossings {
            stops.entry(i).or_default().insert(c);
            stops.entry(o).or_default().insert(c);
        }
        let clash = |set: &BTreeSet<Pt>, p: Pt, min: f64| {
            set.iter().any(|&q| {
                let d = dist(p, q);
                d > 1e-6 && d < min
            })
        };
        for (_, i, o, p1, p2, heading) in candidates {
            if clash(&stops[&i], p1, self.min_link) || clash(&stops[&o], p2, self.min_link) {
                self.arcs_skipped += 1;
                continue;
            }
            stops.entry(i).or_default().insert(p1);
            stops.entry(o).or_default().insert(p2);
            self.arcs.push(Arc {
                from: p1,
                to: p2,
                heading,
                uturn: false,
            });
        }
    }

    /// Every stop on lane `i`: its ends, crossings, arc ends, branch roots,
    /// connector ends and holds that lie on it.
    #[must_use]
    pub fn lane_points(&self, i: usize) -> BTreeSet<Pt> {
        let lane = &self.lanes[i];
        let mut points = BTreeSet::from([lane.a, lane.b]);
        let on = |p: Pt| lane.along(p).is_some();
        points.extend(self.holds.iter().copied().filter(|&p| on(p)));
        points.extend(
            self.arcs
                .iter()
                .flat_map(|a| [a.from, a.to])
                .filter(|&p| on(p)),
        );
        points.extend(
            self.crossings
                .iter()
                .filter(|(a, b, _)| *a == i || *b == i)
                .map(|c| c.2),
        );
        points.extend(self.branches.iter().map(|b| b.root).filter(|&p| on(p)));
        points.extend(
            self.connectors
                .iter()
                .flat_map(|c| [c.0, c.1])
                .filter(|&p| on(p)),
        );
        points
    }

    /// Whether `p` lies on a lane (of `lanes`, or any) and keeps `gap` metres
    /// from every other stop there; standing on a stop counts as free.
    #[must_use]
    pub fn free(&self, p: Pt, gap: f64, lanes: Option<&[usize]>) -> bool {
        let found;
        let lanes = if let Some(l) = lanes {
            l
        } else {
            found = self.lanes_at(p, false);
            &found
        };
        !lanes.is_empty()
            && lanes.iter().all(|&i| {
                self.lane_points(i).iter().all(|&q| {
                    let d = dist(p, q);
                    d < 1e-6 || d >= gap
                })
            })
    }

    /// A dead end from `root` (on a lane) to `end`.
    pub fn branch(&mut self, root: Pt, end: Pt, kind: BranchKind, id: String, width: Option<f64>) {
        self.branches.push(Branch {
            root,
            end,
            kind,
            id,
            width,
        });
    }

    /// A U-turn each way midway along every stretch of a pair at least
    /// `min_gap` long between crossing aisles, kept `clearance` from them and
    /// from single lanes across the pair, and `stop_gap` from every stop.
    /// Returns how many places it used and how many stretches found none.
    ///
    /// A U-turn is a half circle of radius `half_gap` between the two lanes,
    /// bulging the way it leaves. The way back turns a stop's distance behind
    /// it rather than on the same two nodes: two half circles on one pair of
    /// nodes would be one two-way link of two shapes, which the gate refuses
    /// (ADR-096).
    #[allow(
        clippy::many_single_char_names,
        reason = "the geometry reads as its formulas: `h` half a lane pair, `m` the place along the pair"
    )]
    pub fn place_uturns(&mut self, min_gap: f64, clearance: f64, stop_gap: f64) -> (usize, usize) {
        const SEARCH_M: f64 = 8.0;
        const SEARCH_STEP_M: f64 = 0.5;
        let h = self.half_gap;
        let apart = (stop_gap / SEARCH_STEP_M).ceil() * SEARCH_STEP_M;
        let mut placed = 0;
        let mut missed = 0;
        for horizontal in [true, false] {
            let (runs, others) = if horizontal {
                (self.runs_h.clone(), self.runs_v.clone())
            } else {
                (self.runs_v.clone(), self.runs_h.clone())
            };
            for run in runs {
                // Single lanes across the pair do not split it but keep the
                // same clearance from a U-turn as a crossing aisle.
                let singles: Vec<f64> = self
                    .lanes
                    .iter()
                    .filter(|l| !l.paired && l.horizontal() != horizontal)
                    .filter_map(|l| {
                        let (a, b) = (xy(l.a), xy(l.b));
                        let (at, across) = if horizontal { (0, 1) } else { (1, 0) };
                        let (lo, hi) = (a[across].min(b[across]), a[across].max(b[across]));
                        (run.lo < a[at] && a[at] < run.hi && lo <= run.centre && run.centre <= hi)
                            .then_some(a[at])
                    })
                    .collect();
                let mut cuts: Vec<f64> = vec![run.lo, run.hi];
                cuts.extend(
                    others
                        .iter()
                        .filter(|o| run.lo < o.centre && o.centre < run.hi)
                        .filter(|o| o.lo <= run.centre && run.centre <= o.hi)
                        .map(|o| o.centre),
                );
                cuts.sort_by(f64::total_cmp);
                cuts.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
                for w in cuts.windows(2) {
                    let (s0, s1) = (w[0], w[1]);
                    if s1 - s0 < min_gap {
                        continue;
                    }
                    let mid = f64::midpoint(s0, s1);
                    #[allow(clippy::cast_possible_truncation, reason = "a handful of search steps")]
                    let steps = (SEARCH_M / SEARCH_STEP_M) as i32;
                    let mut offsets: Vec<f64> = (-steps..=steps)
                        .map(|k| f64::from(k) * SEARCH_STEP_M)
                        .collect();
                    offsets.sort_by(|a, b| a.abs().total_cmp(&b.abs()).then(a.total_cmp(b)));
                    let spot = offsets.into_iter().map(|d| mid + d).find(|&m| {
                        if m - apart < s0 + clearance
                            || m > s1 - clearance
                            || singles
                                .iter()
                                .any(|&c| m - apart - clearance < c && c < m + clearance)
                        {
                            return false;
                        }
                        let [a, b] = Self::uturn_ends(horizontal, run.centre, m, h);
                        let [c, d] = Self::uturn_ends(horizontal, run.centre, m - apart, h);
                        [a, b, c, d].iter().all(|&p| {
                            !self.lanes_at(p, true).is_empty() && self.free(p, stop_gap, None)
                        })
                    });
                    match spot {
                        Some(m) => {
                            let [first, second] = Self::uturn_ends(horizontal, run.centre, m, h);
                            let [back_from, back_to] =
                                Self::uturn_ends(horizontal, run.centre, m - apart, h);
                            let (out, back) = if horizontal {
                                (0.0, std::f64::consts::PI)
                            } else {
                                (std::f64::consts::FRAC_PI_2, -std::f64::consts::FRAC_PI_2)
                            };
                            self.arcs.push(Arc {
                                from: first,
                                to: second,
                                heading: out,
                                uturn: true,
                            });
                            self.arcs.push(Arc {
                                from: back_to,
                                to: back_from,
                                heading: back,
                                uturn: true,
                            });
                            placed += 1;
                        }
                        None => missed += 1,
                    }
                }
            }
        }
        (placed, missed)
    }

    /// The two ends of a U-turn at `m` along a pair centred on `centre`: on the
    /// lane that runs east (north), then on the one that runs back.
    fn uturn_ends(horizontal: bool, centre: f64, m: f64, h: f64) -> [Pt; 2] {
        if horizontal {
            [pt(m, centre - h), pt(m, centre + h)]
        } else {
            [pt(centre + h, m), pt(centre - h, m)]
        }
    }

    /// A port whose entry node stands on one lane of a pair is entered from
    /// the other lane too, across the pair. A crossing that would stand
    /// nearer than `gap` to a stop on the far lane is left out; returns how
    /// many were.
    pub fn add_connectors(&mut self, gap: f64) -> usize {
        let mut skipped = 0;
        let ports: Vec<(Pt, Pt)> = self
            .branches
            .iter()
            .filter(|b| b.kind == BranchKind::Port)
            .map(|b| (b.root, b.end))
            .collect();
        let across = pt(2.0 * self.half_gap, 0.0).0;
        for (root, end) in ports {
            if self.lanes_at(root, true).is_empty() {
                continue;
            }
            let (dx, dy) = ((end.0 - root.0).signum(), (end.1 - root.1).signum());
            let far = (root.0 - dx * across, root.1 - dy * across);
            let partner = self.lanes_at(far, true);
            if partner.is_empty() || !self.free(far, gap, Some(&partner)) {
                skipped += 1;
                continue;
            }
            self.connectors.push((root, far));
        }
        skipped
    }

    /// Lays nodes and links out: each lane cut at its stops and every stretch
    /// into links no longer than `step` and no shorter than `min_link`; the
    /// arcs, connectors and branches; then path nodes with no way in or out
    /// dropped.
    #[must_use]
    #[allow(
        clippy::many_single_char_names,
        reason = "the geometry reads as its formulas: `g` the graph, `p` and `q` the ends of a stretch"
    )]
    pub fn build(&self) -> Graph {
        let mut g = Graph::default();
        for i in 0..self.lanes.len() {
            let lane = &self.lanes[i];
            let mut stops: Vec<Pt> = self.lane_points(i).into_iter().collect();
            stops.sort_by_key(|&p| lane.along(p));
            let mut seq = vec![stops[0]];
            for w in stops.windows(2) {
                let (p, q) = (xy(w[0]), xy(w[1]));
                let length = dist(w[0], w[1]);
                let n = self.segments(length);
                for k in 1..=n {
                    let t = f64::from(k) / f64::from(n);
                    seq.push(pt(
                        (q[0] - p[0]).mul_add(t, p[0]),
                        (q[1] - p[1]).mul_add(t, p[1]),
                    ));
                }
            }
            for &p in &seq {
                g.nodes.entry(p).or_insert(NodeRole::Path);
            }
            for w in seq.windows(2) {
                g.links.insert(
                    (w[0], w[1]),
                    Edge {
                        kind: EdgeKind::Lane(lane.kind),
                        curve: None,
                        width: None,
                    },
                );
            }
        }
        for arc in &self.arcs {
            g.nodes.entry(arc.from).or_insert(NodeRole::Path);
            g.nodes.entry(arc.to).or_insert(NodeRole::Path);
            g.links.insert(
                (arc.from, arc.to),
                Edge {
                    kind: if arc.uturn {
                        EdgeKind::UTurn
                    } else {
                        EdgeKind::Turn
                    },
                    curve: Nurbs::arc(xy(arc.from), arc.heading, xy(arc.to)),
                    width: None,
                },
            );
        }
        let across = 2.0 * self.half_gap;
        for &(root, far) in &self.connectors {
            g.nodes.entry(root).or_insert(NodeRole::Path);
            g.nodes.entry(far).or_insert(NodeRole::Path);
            for key in [(far, root), (root, far)] {
                g.links.insert(
                    key,
                    Edge {
                        kind: EdgeKind::Connector,
                        curve: None,
                        width: Some(across),
                    },
                );
            }
        }
        for b in &self.branches {
            g.nodes.entry(b.root).or_insert(NodeRole::Path);
            let role = match b.kind {
                BranchKind::Port => NodeRole::Contact(b.id.clone()),
                BranchKind::Charger => NodeRole::Charger(b.id.clone()),
                BranchKind::Wait => NodeRole::Wait(b.id.clone()),
            };
            g.nodes.insert(b.end, role);
            let (into, back) = match b.kind {
                BranchKind::Wait => (EdgeKind::Pocket, EdgeKind::Pocket),
                BranchKind::Port | BranchKind::Charger => (EdgeKind::DockIn, EdgeKind::DockOut),
            };
            g.links.insert(
                (b.root, b.end),
                Edge {
                    kind: into,
                    curve: None,
                    width: b.width,
                },
            );
            g.links.insert(
                (b.end, b.root),
                Edge {
                    kind: back,
                    curve: None,
                    width: b.width,
                },
            );
        }
        prune(&mut g);
        g
    }

    /// How many links a stretch of `length` metres is cut into.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "stretch lengths are a few hundred metres at most"
    )]
    fn segments(&self, length: f64) -> u32 {
        let by_step = (length / self.step - 1e-9).ceil().max(1.0) as u32;
        let by_min = (length / self.min_link + 1e-9).floor().max(1.0) as u32;
        by_step.min(by_min).max(1)
    }
}

/// Drops path nodes with no way in or no way out, and their links, until none
/// is left.
fn prune(g: &mut Graph) {
    loop {
        let mut ins: BTreeMap<Pt, usize> = BTreeMap::new();
        let mut outs: BTreeMap<Pt, usize> = BTreeMap::new();
        for &(a, b) in g.links.keys() {
            *outs.entry(a).or_default() += 1;
            *ins.entry(b).or_default() += 1;
        }
        let drop: Vec<Pt> = g
            .nodes
            .iter()
            .filter(|(p, role)| {
                **role == NodeRole::Path && (!ins.contains_key(*p) || !outs.contains_key(*p))
            })
            .map(|(p, _)| *p)
            .collect();
        if drop.is_empty() {
            return;
        }
        for p in &drop {
            g.nodes.remove(p);
        }
        g.links
            .retain(|(a, b), _| !drop.contains(a) && !drop.contains(b));
        g.dropped += drop.len();
    }
}
