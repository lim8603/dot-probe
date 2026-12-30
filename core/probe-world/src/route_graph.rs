use probe_math::float;
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::ops::ControlFlow;

use probe_math::nurbs::DEFAULT_POLYLINE_TOLERANCE_M;

use crate::entity::{OrientationType, RouteLink, RouteNode, node_constraint};
use crate::error::WorldError;
use crate::layer::DEFAULT_NODE_ARRIVAL_RADIUS_M;
use crate::types::Pose;

/// A link's shape as routing reads it: the line a robot drives from the link's
/// `from` node to its `to` node, and how long it is. See ADR-096.
///
/// A curved link is its curve's polyline, within
/// [`DEFAULT_POLYLINE_TOLERANCE_M`]; a straight one is its two nodes. A curve the
/// kernel refuses is taken straight: the save and the promotion gate refuse it
/// before it reaches a fleet, so this only keeps a hand-made world routable.
#[derive(Debug, Clone, PartialEq)]
pub struct LinkShape {
    /// From the `from` node to the `to` node; two points at least.
    pub points: Vec<[f64; 2]>,
    /// Metres along the link: the curve's arc length, else the straight distance.
    pub length: f64,
}

impl LinkShape {
    fn of(link: &RouteLink, from: &Pose, to: &Pose) -> Self {
        if let Some(curve) = link.trajectory.as_ref().filter(|c| c.validate().is_ok()) {
            return Self {
                points: curve
                    .polyline(DEFAULT_POLYLINE_TOLERANCE_M)
                    .iter()
                    .map(|s| [s.x, s.y])
                    .collect(),
                length: curve.length(),
            };
        }
        Self {
            points: vec![[from.x, from.y], [to.x, to.y]],
            length: from.distance_to(to),
        }
    }

    /// Distance from `(x, y)` to the nearest point of the link, metres.
    #[must_use]
    pub fn distance_to(&self, x: f64, y: f64) -> f64 {
        self.points
            .windows(2)
            .map(|w| probe_math::point_to_segment(x, y, w[0][0], w[0][1], w[1][0], w[1][1]))
            .fold(f64::INFINITY, f64::min)
    }

    /// The rest of the link from where `(x, y)` lies along it: that nearest point,
    /// then every point after it to the `to` node. What a robot on the link has
    /// still to drive.
    #[must_use]
    pub fn ahead_of(&self, x: f64, y: f64) -> Vec<[f64; 2]> {
        let mut best = (f64::INFINITY, 0, [x, y]);
        for (i, w) in self.points.windows(2).enumerate() {
            let (start, end) = (w[0], w[1]);
            let (dx, dy) = (end[0] - start[0], end[1] - start[1]);
            let len2 = float::mul_add(dx, dx, dy * dy);
            let along = if len2 == 0.0 {
                0.0
            } else {
                (float::mul_add(x - start[0], dx, (y - start[1]) * dy) / len2).clamp(0.0, 1.0)
            };
            let at = [
                float::mul_add(along, dx, start[0]),
                float::mul_add(along, dy, start[1]),
            ];
            let gap = float::hypot(at[0] - x, at[1] - y);
            if gap < best.0 {
                best = (gap, i, at);
            }
        }
        let (_, piece, at) = best;
        std::iter::once(at)
            .chain(self.points.iter().skip(piece + 1).copied())
            .collect()
    }

    /// Where `(x, y)` lies along the link: how far off it, and how far the
    /// nearest point is from the `from` node, metres along the link.
    #[must_use]
    pub fn place(&self, x: f64, y: f64) -> (f64, f64) {
        let spot = self.locate(x, y);
        (spot.gap, (self.length - spot.left).clamp(0.0, self.length))
    }

    /// Where `(x, y)` lies against the link: how far off it, which way the link
    /// runs at the nearest point, and how much of it is left to the `to` node.
    fn locate(&self, x: f64, y: f64) -> Spot {
        let mut best = Spot {
            gap: f64::INFINITY,
            heading: 0.0,
            left: self.length,
        };
        let walked: f64 = self
            .points
            .windows(2)
            .map(|w| float::hypot(w[1][0] - w[0][0], w[1][1] - w[0][1]))
            .sum();
        let mut before = 0.0;
        for w in self.points.windows(2) {
            let (start, end) = (w[0], w[1]);
            let (dx, dy) = (end[0] - start[0], end[1] - start[1]);
            let piece = float::hypot(dx, dy);
            let along = if piece == 0.0 {
                0.0
            } else {
                (float::mul_add(x - start[0], dx, (y - start[1]) * dy) / (piece * piece))
                    .clamp(0.0, 1.0)
            };
            let gap = float::hypot(
                float::mul_add(along, dx, start[0]) - x,
                float::mul_add(along, dy, start[1]) - y,
            );
            if gap < best.gap && piece > 0.0 {
                let travelled = float::mul_add(along, piece, before);
                best = Spot {
                    gap,
                    heading: float::atan2(dy, dx),
                    // The polyline is within tolerance of the curve, so its share
                    // left is the curve's.
                    left: if walked > 0.0 {
                        self.length * (walked - travelled) / walked
                    } else {
                        0.0
                    },
                };
            }
            before += piece;
        }
        best
    }
}

/// Where a point lies against a link ([`LinkShape::locate`]).
#[derive(Debug, Clone, Copy)]
struct Spot {
    /// Metres off the link.
    gap: f64,
    /// Radians: the way the link runs at the nearest point, `from` to `to`.
    heading: f64,
    /// Metres along the link from the nearest point to the `to` node.
    left: f64,
}

/// Where a robot may set off along the network from where it stands
/// ([`RouteGraph::departure`]).
#[derive(Debug, Clone, PartialEq)]
pub enum Departure {
    /// It has reached this node: routes start from it.
    AtNode(String),
    /// It stands on links, off any node: the links it can drive on to their far
    /// end without turning. Empty when none lets it go the way it faces, or it
    /// stands on no link.
    OnLink(Vec<LinkExit>),
}

/// A link a robot standing on it can leave by its far end ([`Departure::OnLink`]).
#[derive(Debug, Clone, PartialEq)]
pub struct LinkExit {
    /// The link's start node, behind the robot.
    pub from: String,
    /// The link's far end, where the robot leaves it.
    pub to: String,
    /// Metres along the link from where the robot stands to `to`.
    pub left: f64,
}

/// How a robot spends time driving the network: what reads a route's links and
/// corners as seconds. See ADR-109.
///
/// A link takes its cost in metres at the slower of the link's speed limit and
/// `cruise_mps`. A node where the robot's facing changes between the link it
/// arrives by and the one it leaves by takes `stop_s` and `turn_s_per_rad` for
/// each radian turned; links that join facing the same way take nothing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TravelTime {
    /// The speed it drives a link at where the link allows it, m/s. Above zero.
    pub cruise_mps: f64,
    /// Seconds it takes to turn one radian on a node.
    pub turn_s_per_rad: f64,
    /// Seconds a turn costs beyond the turning: braking to a stop before it and
    /// getting back to speed after.
    pub stop_s: f64,
}

/// The change of facing between two links, radians, below which a robot drives
/// on through the node without stopping to turn.
const STRAIGHT_ON_RAD: f64 = 0.05;

impl TravelTime {
    /// From whole millimetres per second and milliseconds, as a request that
    /// must compare equal carries them. A speed of zero is read as 1 mm/s.
    #[must_use]
    pub fn from_millis(cruise_mm_s: u32, turn_ms_per_rad: u32, stop_ms: u32) -> Self {
        Self {
            cruise_mps: f64::from(cruise_mm_s.max(1)) / 1000.0,
            turn_s_per_rad: f64::from(turn_ms_per_rad) / 1000.0,
            stop_s: f64::from(stop_ms) / 1000.0,
        }
    }

    /// Seconds along `leg`.
    fn along(&self, leg: &Leg) -> f64 {
        leg.cost / self.speed_on(leg)
    }

    /// The speed `leg` is driven at, m/s. A limit of zero is read as no limit:
    /// no robot drives at it.
    fn speed_on(&self, leg: &Leg) -> f64 {
        leg.speed_limit
            .filter(|limit| *limit > 0.0)
            .map_or(self.cruise_mps, |limit| limit.min(self.cruise_mps))
    }

    /// Seconds on the node between `arrive` and `leave`, the facings a robot
    /// reaches it and leaves it with.
    fn corner(&self, arrive: f64, leave: f64) -> f64 {
        let off = leave - arrive;
        let turned = float::atan2(float::sin(off), float::cos(off)).abs();
        if turned <= STRAIGHT_ON_RAD {
            0.0
        } else {
            float::mul_add(turned, self.turn_s_per_rad, self.stop_s)
        }
    }
}

/// What stands in the way of a route right now, as the seconds it adds: how
/// busy the network is, beside how long it takes to drive empty. See ADR-109.
///
/// A route by time adds a node's seconds for each node it enters after its
/// start, and a link's for each link it drives. The caller decides what makes
/// a place busy; a place it does not name adds nothing, and no value is
/// negative.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Congestion {
    /// Seconds added for entering a node, by node id.
    pub nodes: HashMap<String, f64>,
    /// Seconds added for driving a link, by link id.
    pub links: HashMap<String, f64>,
}

impl Congestion {
    /// Seconds `leg` adds: its link's and those of the node it ends on.
    fn on(&self, leg: &Leg) -> f64 {
        if self.nodes.is_empty() && self.links.is_empty() {
            return 0.0;
        }
        self.links.get(&leg.link_id).copied().unwrap_or(0.0)
            + self.nodes.get(&leg.to).copied().unwrap_or(0.0)
    }
}

/// A link as a search by time walks it: its ends, what it costs, and the way a
/// robot faces at each end of it.
#[derive(Debug, Clone)]
struct Leg {
    from: String,
    to: String,
    link_id: String,
    /// As [`Neighbor::cost`]: metres, unless the link names its own.
    cost: f64,
    speed_limit: Option<f64>,
    /// Radians: the robot's facing as it sets off from `from`.
    leave: f64,
    /// Radians: the robot's facing as it reaches `to`.
    arrive: f64,
}

impl Leg {
    fn of(link: &RouteLink, from: &Pose, to: &Pose, cost: f64) -> Self {
        let straight = float::atan2(to.y - from.y, to.x - from.x);
        let (leave, arrive) = link
            .trajectory
            .as_ref()
            .filter(|c| c.validate().is_ok())
            .map_or((straight, straight), |curve| {
                (curve.start_heading(), curve.end_heading())
            });
        let drive = link.drive.unwrap_or_default();
        let facing = |heading: f64| match drive.orientation_type {
            OrientationType::Tangential => heading + drive.orientation,
            OrientationType::Global => drive.orientation,
        };
        Self {
            from: link.from.clone(),
            to: link.to.clone(),
            link_id: link.id.clone(),
            cost,
            speed_limit: link.speed_limit,
            leave: facing(leave),
            arrive: facing(arrive),
        }
    }
}

/// The nodes and links a search may not use, by id.
struct ClosedSets<'a> {
    nodes: HashSet<&'a str>,
    links: HashSet<&'a str>,
}

impl<'a> ClosedSets<'a> {
    fn of(nodes: &'a [String], links: &'a [String]) -> Self {
        Self {
            nodes: nodes.iter().map(String::as_str).collect(),
            links: links.iter().map(String::as_str).collect(),
        }
    }
}

/// How long the quickest path to one goal takes from setting off along each
/// link, as [`RouteGraph::times_to_with_links`] found it: what
/// [`RouteGraph::time_from_link`] reads for a robot that stands on a link.
/// Read only with the graph it was found on.
#[derive(Debug, Clone, Default)]
pub struct LegTimes {
    /// `None` where the goal is unknown or closed: nothing reaches it.
    goal: Option<String>,
    /// Seconds by leg index, infinite where no path goes on from it.
    left: Vec<f64>,
}

/// Open-set entry of a search by time: a leg and the least seconds known for it.
struct LegEntry {
    leg: usize,
    score: f64,
}

impl PartialEq for LegEntry {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for LegEntry {}

impl PartialOrd for LegEntry {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for LegEntry {
    fn cmp(&self, other: &Self) -> Ordering {
        // Reversed for a min-heap; equal scores go by leg, so every run takes
        // them in the same order.
        other
            .score
            .total_cmp(&self.score)
            .then_with(|| other.leg.cmp(&self.leg))
    }
}

/// Route graph with A* pathfinding.
#[derive(Debug, Clone, Default)]
pub struct RouteGraph {
    nodes: HashMap<String, RouteNode>,
    /// The links as authored, kept so a subgraph can be rebuilt from them
    /// ([`retain_enabled`](Self::retain_enabled)). The adjacency below is the
    /// flattened form A* walks and keeps only neighbour, cost and link id, so a
    /// link cannot be rebuilt from it.
    links: Vec<RouteLink>,
    /// Adjacency list: node ID → list of (neighbor, cost, link).
    adjacency: HashMap<String, Vec<Neighbor>>,
    /// The same links the other way: node ID → the nodes with a link into it,
    /// for a search back from a goal ([`costs_to`](Self::costs_to)).
    reverse: HashMap<String, Vec<Neighbor>>,
    /// Every link with both its nodes, for a search by time
    /// ([`quickest_path_avoiding`](Self::quickest_path_avoiding)): a corner's
    /// time lies between two links, so that search walks links, not nodes.
    legs: Vec<Leg>,
    /// Node ID → the [`legs`](Self::legs) that leave it, by index.
    legs_out: HashMap<String, Vec<usize>>,
    /// Node ID → the [`legs`](Self::legs) that end on it, by index.
    legs_in: HashMap<String, Vec<usize>>,
    /// Each link's shape by its `(from, to)` nodes: one link per pair (ADR-096
    /// D4), so a route given as node ids finds the line between two of them.
    shapes: HashMap<(String, String), LinkShape>,
    /// What the straight-line distance to the goal is scaled by to estimate the
    /// cost left: the smallest cost per metre of any link, at most 1.
    ///
    /// A link may cost less than its length, down to zero. The bare distance
    /// would then overestimate the cost left, and A* would settle on a dearer
    /// path before looking at the cheaper one. Scaled this way the estimate
    /// never exceeds the cost of any way to the goal, so the first path found is
    /// the cheapest. With every cost its length the scale is 1 and nothing
    /// changes; at 0 the search is Dijkstra's.
    heuristic_scale: f64,
    /// The network's own node arrival radius, metres; `None` =
    /// [`DEFAULT_NODE_ARRIVAL_RADIUS_M`].
    node_arrival_radius: Option<f64>,
}

#[derive(Debug, Clone)]
struct Neighbor {
    node_id: String,
    cost: f64,
    link_id: String,
}

/// A* open-set entry.
struct AStarEntry<N = String> {
    node_id: N,
    f_score: f64,
}

impl<N> PartialEq for AStarEntry<N> {
    fn eq(&self, other: &Self) -> bool {
        self.f_score == other.f_score
    }
}

impl<N> Eq for AStarEntry<N> {}

impl<N> PartialOrd for AStarEntry<N> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<N> Ord for AStarEntry<N> {
    fn cmp(&self, other: &Self) -> Ordering {
        // Reverse for min-heap. NaN is treated as INFINITY (worst priority).
        let a = if self.f_score.is_nan() {
            f64::INFINITY
        } else {
            self.f_score
        };
        let b = if other.f_score.is_nan() {
            f64::INFINITY
        } else {
            other.f_score
        };
        b.partial_cmp(&a).unwrap_or(Ordering::Equal)
    }
}

/// Result of a shortest-path query.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct PathResult {
    /// Ordered node IDs from start to goal.
    pub node_ids: Vec<String>,
    /// Link IDs traversed.
    pub link_ids: Vec<String>,
    /// Total path cost.
    pub total_cost: f64,
}

impl RouteGraph {
    /// Build from raw nodes and links.
    #[must_use]
    pub fn from_nodes_and_links(nodes: Vec<RouteNode>, links: &[RouteLink]) -> Self {
        let node_map: HashMap<String, RouteNode> =
            nodes.into_iter().map(|n| (n.id.clone(), n)).collect();

        let mut adjacency: HashMap<String, Vec<Neighbor>> = HashMap::new();
        let mut reverse: HashMap<String, Vec<Neighbor>> = HashMap::new();
        let mut shapes = HashMap::new();
        let mut legs = Vec::new();
        let mut legs_out: HashMap<String, Vec<usize>> = HashMap::new();
        let mut legs_in: HashMap<String, Vec<usize>> = HashMap::new();
        let mut heuristic_scale: f64 = 1.0;
        for link in links {
            let ends = (node_map.get(&link.from), node_map.get(&link.to));
            let shape = match ends {
                (Some(a), Some(b)) => Some(LinkShape::of(link, &a.position, &b.position)),
                _ => None,
            };
            // A link's own cost, else how far a robot drives along it.
            let cost = link
                .cost
                .unwrap_or_else(|| shape.as_ref().map_or(1.0, |s| s.length));
            // The estimate is a straight distance, so it is scaled by cost per
            // straight metre: a curve is no shorter than its chord, and the
            // estimate stays under the cost left.
            if let (Some(a), Some(b)) = ends {
                let length = a.position.distance_to(&b.position);
                if length > 0.0 {
                    heuristic_scale = heuristic_scale.min((cost / length).max(0.0));
                }
                legs_out
                    .entry(link.from.clone())
                    .or_default()
                    .push(legs.len());
                legs_in.entry(link.to.clone()).or_default().push(legs.len());
                legs.push(Leg::of(link, &a.position, &b.position, cost));
            }
            if let Some(shape) = shape {
                shapes.insert((link.from.clone(), link.to.clone()), shape);
            }

            // One link, one direction (ADR-072).
            adjacency
                .entry(link.from.clone())
                .or_default()
                .push(Neighbor {
                    node_id: link.to.clone(),
                    cost,
                    link_id: link.id.clone(),
                });
            reverse.entry(link.to.clone()).or_default().push(Neighbor {
                node_id: link.from.clone(),
                cost,
                link_id: link.id.clone(),
            });
        }

        Self {
            nodes: node_map,
            links: links.to_vec(),
            adjacency,
            reverse,
            legs,
            legs_out,
            legs_in,
            shapes,
            heuristic_scale,
            node_arrival_radius: None,
        }
    }

    /// The same graph with the network's node arrival radius set (metres).
    /// See ADR-094.
    #[must_use]
    pub fn with_node_arrival_radius(mut self, radius: Option<f64>) -> Self {
        self.node_arrival_radius = radius;
        self
    }

    /// Metres from a node within which a robot counts as having reached it,
    /// unless the node says otherwise.
    #[must_use]
    pub fn node_arrival_radius(&self) -> f64 {
        self.node_arrival_radius
            .unwrap_or(DEFAULT_NODE_ARRIVAL_RADIUS_M)
    }

    /// The subgraph of everything still in use — the graph routing actually walks.
    ///
    /// `enabled` has two layers (ADR-068): the design value on the node or link
    /// and the live operational override on top of it. Both fold into one
    /// question here — *is this usable right now* — and the caller answers it,
    /// because the override layer lives in the fleet while the design value
    /// lives in the world.
    ///
    /// A link whose endpoint is off goes too: a link to a node nobody may stand
    /// on is not a route, and leaving it in would let A* plan through the very
    /// node that was closed.
    #[must_use]
    pub fn retain_enabled(
        &self,
        node_usable: &dyn Fn(&RouteNode) -> bool,
        link_usable: &dyn Fn(&RouteLink) -> bool,
    ) -> Self {
        let nodes: Vec<RouteNode> = self
            .nodes
            .values()
            .filter(|n| node_usable(n))
            .cloned()
            .collect();
        let kept: std::collections::HashSet<&str> = nodes.iter().map(|n| n.id.as_str()).collect();
        let links: Vec<RouteLink> = self
            .links
            .iter()
            .filter(|l| {
                link_usable(l) && kept.contains(l.from.as_str()) && kept.contains(l.to.as_str())
            })
            .cloned()
            .collect();
        Self::from_nodes_and_links(nodes, &links).with_node_arrival_radius(self.node_arrival_radius)
    }

    /// The links as authored — what a subgraph is rebuilt from, and what a
    /// console needs to draw a link that is switched off.
    #[must_use]
    pub fn links(&self) -> &[RouteLink] {
        &self.links
    }

    /// The shape of the link from `from` to `to`, if the graph has one.
    #[must_use]
    pub fn shape(&self, from: &str, to: &str) -> Option<&LinkShape> {
        self.shapes.get(&(from.to_owned(), to.to_owned()))
    }

    /// Every node, in no particular order.
    pub fn nodes(&self) -> impl Iterator<Item = &RouteNode> {
        self.nodes.values()
    }

    /// A* shortest path from `start` to `goal`.
    ///
    /// A node kept for charging ([`RouteNode::passable`] false) may start or end
    /// the path but is never passed through.
    ///
    /// # Errors
    ///
    /// Returns `RouteNodeNotFound` if start/goal are unknown, or `NoPath` if unreachable.
    pub fn shortest_path(&self, start: &str, goal: &str) -> Result<PathResult, WorldError> {
        self.shortest_path_avoiding(start, goal, &[], &[])
    }

    /// [`shortest_path`](Self::shortest_path) without the nodes and links in
    /// `closed_nodes` and `closed_links`, by id: what a caller holding the design
    /// graph knows to be switched off right now. A closed node takes its links
    /// with it, as [`retain_enabled`](Self::retain_enabled) does, and a closed
    /// endpoint is as unknown as one the graph lacks.
    ///
    /// # Errors
    ///
    /// Returns `RouteNodeNotFound` if start/goal are unknown or closed, or
    /// `NoPath` if unreachable.
    pub fn shortest_path_avoiding(
        &self,
        start: &str,
        goal: &str,
        closed_nodes: &[String],
        closed_links: &[String],
    ) -> Result<PathResult, WorldError> {
        let closed_nodes: HashSet<&str> = closed_nodes.iter().map(String::as_str).collect();
        let closed_links: HashSet<&str> = closed_links.iter().map(String::as_str).collect();
        for end in [start, goal] {
            if !self.nodes.contains_key(end) || closed_nodes.contains(end) {
                return Err(WorldError::RouteNodeNotFound(end.to_owned()));
            }
        }

        let goal_pos = &self.nodes[goal].position;

        // g_score[n] = cost of cheapest path from start to n.
        let mut g_score: HashMap<String, f64> = HashMap::new();
        g_score.insert(start.to_owned(), 0.0);

        // came_from[n] = (previous_node, link_id).
        let mut came_from: HashMap<String, (String, String)> = HashMap::new();

        let mut open = BinaryHeap::new();
        open.push(AStarEntry {
            node_id: start.to_owned(),
            f_score: self.heuristic(start, goal_pos),
        });

        while let Some(current) = open.pop() {
            if current.node_id == goal {
                return Ok(Self::reconstruct_path(&came_from, &g_score, start, goal));
            }

            let current_g = g_score
                .get(&current.node_id)
                .copied()
                .unwrap_or(f64::INFINITY);

            // Skip stale entries: this node was already expanded with a better g_score.
            let current_f = current_g + self.heuristic(&current.node_id, goal_pos);
            if current.f_score > current_f + 1e-9 {
                continue;
            }
            // The goal returned above, so only the start may leave a charger's node.
            if current.node_id != start && !self.nodes[&current.node_id].passable() {
                continue;
            }

            if let Some(neighbors) = self.adjacency.get(&current.node_id) {
                for neighbor in neighbors {
                    if closed_links.contains(neighbor.link_id.as_str())
                        || closed_nodes.contains(neighbor.node_id.as_str())
                    {
                        continue;
                    }
                    let tentative_g = current_g + neighbor.cost;
                    let prev_g = g_score
                        .get(&neighbor.node_id)
                        .copied()
                        .unwrap_or(f64::INFINITY);

                    if tentative_g < prev_g {
                        came_from.insert(
                            neighbor.node_id.clone(),
                            (current.node_id.clone(), neighbor.link_id.clone()),
                        );
                        g_score.insert(neighbor.node_id.clone(), tentative_g);
                        let f = tentative_g + self.heuristic(&neighbor.node_id, goal_pos);
                        open.push(AStarEntry {
                            node_id: neighbor.node_id.clone(),
                            f_score: f,
                        });
                    }
                }
            }
        }

        Err(WorldError::NoPath {
            from: start.to_owned(),
            to: goal.to_owned(),
        })
    }

    /// Shows `visit` each node a path from `start` reaches, cheapest first, with what
    /// the path costs, until it breaks off: each as
    /// [`shortest_path_avoiding`](Self::shortest_path_avoiding) would cost it from
    /// `start` without the nodes and links in `closed_nodes` and `closed_links`, by
    /// one search in place of one to each node. Nodes at one cost come in any order.
    /// `start` comes first, at 0; one that is closed or unknown leads nowhere. A node
    /// kept for charging is reached, but no path passes through it.
    pub fn visit_by_cost(
        &self,
        start: &str,
        closed_nodes: &[String],
        closed_links: &[String],
        mut visit: impl FnMut(&str, f64) -> ControlFlow<()>,
    ) {
        let closed_nodes: HashSet<&str> = closed_nodes.iter().map(String::as_str).collect();
        let closed_links: HashSet<&str> = closed_links.iter().map(String::as_str).collect();
        if !self.nodes.contains_key(start) || closed_nodes.contains(start) {
            return;
        }
        let mut costs: HashMap<&str, f64> = HashMap::from([(start, 0.0)]);
        let mut visited: HashSet<&str> = HashSet::new();
        let mut open = BinaryHeap::from([AStarEntry {
            node_id: start,
            f_score: 0.0,
        }]);
        while let Some(AStarEntry { node_id, f_score }) = open.pop() {
            if !visited.insert(node_id) {
                continue;
            }
            if visit(node_id, f_score).is_break() {
                return;
            }
            if node_id != start && !self.nodes.get(node_id).is_some_and(RouteNode::passable) {
                continue;
            }
            for next in self.adjacency.get(node_id).into_iter().flatten() {
                let to = next.node_id.as_str();
                if closed_links.contains(next.link_id.as_str()) || closed_nodes.contains(to) {
                    continue;
                }
                let cost = f_score + next.cost;
                if costs.get(to).is_none_or(|known| cost < *known) {
                    costs.insert(to, cost);
                    open.push(AStarEntry {
                        node_id: to,
                        f_score: cost,
                    });
                }
            }
        }
    }

    /// What the cheapest path from each node to `goal` costs, as
    /// [`shortest_path_avoiding`](Self::shortest_path_avoiding) would find it
    /// from that node without the nodes and links in `closed_nodes` and
    /// `closed_links`: one search back from `goal` in place of one from each
    /// node. `goal` costs 0; a node with no way there is left out, and a closed
    /// or unknown `goal` leaves every node out. A node kept for charging is
    /// costed as a start, but no path passes through it, as on a path found
    /// forward.
    #[must_use]
    pub fn costs_to(
        &self,
        goal: &str,
        closed_nodes: &[String],
        closed_links: &[String],
    ) -> HashMap<String, f64> {
        let closed_nodes: HashSet<&str> = closed_nodes.iter().map(String::as_str).collect();
        let closed_links: HashSet<&str> = closed_links.iter().map(String::as_str).collect();
        let mut costs: HashMap<String, f64> = HashMap::new();
        if !self.nodes.contains_key(goal) || closed_nodes.contains(goal) {
            return costs;
        }
        costs.insert(goal.to_owned(), 0.0);
        let mut open = BinaryHeap::new();
        open.push(AStarEntry {
            node_id: goal.to_owned(),
            f_score: 0.0,
        });
        while let Some(current) = open.pop() {
            let cost = costs
                .get(&current.node_id)
                .copied()
                .unwrap_or(f64::INFINITY);
            if current.f_score > cost + 1e-9 {
                continue;
            }
            // A path from a node before this one drives on through it, which
            // only the goal is spared.
            if current.node_id != goal
                && !self
                    .nodes
                    .get(&current.node_id)
                    .is_some_and(RouteNode::passable)
            {
                continue;
            }
            for back in self.reverse.get(&current.node_id).into_iter().flatten() {
                if closed_links.contains(back.link_id.as_str())
                    || closed_nodes.contains(back.node_id.as_str())
                    || !self.nodes.contains_key(&back.node_id)
                {
                    continue;
                }
                let through = cost + back.cost;
                if through < costs.get(&back.node_id).copied().unwrap_or(f64::INFINITY) {
                    costs.insert(back.node_id.clone(), through);
                    open.push(AStarEntry {
                        node_id: back.node_id.clone(),
                        f_score: through,
                    });
                }
            }
        }
        costs
    }

    /// The path from `start` to `goal` that takes a robot the least time, as
    /// `travel` reads the links and the corners between them and `busy` what
    /// stands in the way, without the nodes and links in `closed_nodes` and
    /// `closed_links`. The rules are those of
    /// [`shortest_path_avoiding`](Self::shortest_path_avoiding); the path's
    /// `total_cost` is seconds. The robot's facing at `start` is not counted:
    /// the first link costs no turn. See ADR-109.
    ///
    /// # Errors
    ///
    /// As [`shortest_path_avoiding`](Self::shortest_path_avoiding).
    pub fn quickest_path_avoiding(
        &self,
        start: &str,
        goal: &str,
        closed_nodes: &[String],
        closed_links: &[String],
        travel: &TravelTime,
        busy: &Congestion,
    ) -> Result<PathResult, WorldError> {
        let closed = ClosedSets::of(closed_nodes, closed_links);
        self.quickest_from(start, None, goal, &closed, travel, busy)
    }

    /// [`quickest_path_avoiding`](Self::quickest_path_avoiding) for a robot on
    /// the link `way_in`, given as its `(from, to)` nodes, that sets off from
    /// its far end `to`: the turn at `to` from that link onto the first link of
    /// the path is counted, as at any node a path passes. The path starts at
    /// `to`. A pair no link joins counts no turn.
    ///
    /// # Errors
    ///
    /// As [`shortest_path_avoiding`](Self::shortest_path_avoiding).
    pub fn quickest_path_arriving(
        &self,
        way_in: (&str, &str),
        goal: &str,
        closed_nodes: &[String],
        closed_links: &[String],
        travel: &TravelTime,
        busy: &Congestion,
    ) -> Result<PathResult, WorldError> {
        let closed = ClosedSets::of(closed_nodes, closed_links);
        let arrive = self.leg_between(way_in).map(|leg| leg.arrive);
        self.quickest_from(way_in.1, arrive, goal, &closed, travel, busy)
    }

    /// Seconds a robot takes to drive `nodes` in order, as `travel` reads the
    /// links and the corners between them, with nothing in the way: what a
    /// route already given takes, where a search for the quickest might find
    /// another. The robot's facing at the first node is not counted, as in
    /// [`quickest_path_avoiding`](Self::quickest_path_avoiding). `None` where
    /// no link joins two nodes next to each other.
    #[must_use]
    pub fn time_along(&self, nodes: &[String], travel: &TravelTime) -> Option<f64> {
        let mut secs = 0.0;
        let mut arrive: Option<f64> = None;
        for pair in nodes.windows(2) {
            let leg = self.leg_between((&pair[0], &pair[1]))?;
            secs += arrive.map_or(0.0, |arrive| travel.corner(arrive, leg.leave));
            secs += travel.along(leg);
            arrive = Some(leg.arrive);
        }
        Some(secs)
    }

    /// Seconds a robot driving `nodes` in order spends on the nodes between
    /// the first and the last, turning from one link onto the next, as
    /// `travel` reads the corners: what [`time_along`](Self::time_along) adds
    /// beyond the links. `None` where no link joins two nodes next to each
    /// other.
    #[must_use]
    pub fn corners_along(&self, nodes: &[String], travel: &TravelTime) -> Option<f64> {
        let mut secs = 0.0;
        let mut arrive: Option<f64> = None;
        for pair in nodes.windows(2) {
            let leg = self.leg_between((&pair[0], &pair[1]))?;
            secs += arrive.map_or(0.0, |arrive| travel.corner(arrive, leg.leave));
            arrive = Some(leg.arrive);
        }
        Some(secs)
    }

    /// Seconds a robot standing on the `from` node of the link `way`, given as
    /// its `(from, to)` nodes, facing `facing` (radians), takes to turn onto
    /// the link and get back to speed: the turn as `travel` reads a corner,
    /// less the braking before it, which is behind the robot. Zero where it
    /// already faces the way the link sets off. `None` where no link joins the
    /// pair.
    #[must_use]
    pub fn time_to_set_off(
        &self,
        way: (&str, &str),
        facing: f64,
        travel: &TravelTime,
    ) -> Option<f64> {
        let leg = self.leg_between(way)?;
        let corner = travel.corner(facing, leg.leave);
        Some(if corner > 0.0 {
            float::mul_add(0.5f64, -travel.stop_s, corner)
        } else {
            0.0
        })
    }

    /// The leg of the link from `way.0` to `way.1`: one link per pair.
    fn leg_between(&self, way: (&str, &str)) -> Option<&Leg> {
        self.legs_out
            .get(way.0)
            .into_iter()
            .flatten()
            .map(|&i| &self.legs[i])
            .find(|leg| leg.to == way.1)
    }

    /// Seconds a robot `metres_left` short of the far end of the link `way`,
    /// given as its `(from, to)` nodes, takes to reach that end and enter it:
    /// the rest of the link at its own speed and what stands on its far node.
    /// What stands on the link itself is left out: the robot standing or
    /// driving there is most of it. `None` where no link joins the pair.
    #[must_use]
    pub fn time_to_far_end(
        &self,
        way: (&str, &str),
        metres_left: f64,
        travel: &TravelTime,
        busy: &Congestion,
    ) -> Option<f64> {
        let leg = self.leg_between(way)?;
        Some(metres_left / travel.speed_on(leg) + busy.nodes.get(&leg.to).copied().unwrap_or(0.0))
    }

    /// The search of [`quickest_path_avoiding`](Self::quickest_path_avoiding),
    /// counting a turn onto the first link from `arrive`, the facing the robot
    /// reaches `start` with, where it is known.
    fn quickest_from(
        &self,
        start: &str,
        arrive: Option<f64>,
        goal: &str,
        closed: &ClosedSets<'_>,
        travel: &TravelTime,
        busy: &Congestion,
    ) -> Result<PathResult, WorldError> {
        let along = |leg: &Leg| travel.along(leg) + busy.on(leg);
        let (closed_nodes, closed_links) = (&closed.nodes, &closed.links);
        for end in [start, goal] {
            if !self.nodes.contains_key(end) || closed_nodes.contains(end) {
                return Err(WorldError::RouteNodeNotFound(end.to_owned()));
            }
        }
        if start == goal {
            return Ok(PathResult {
                node_ids: vec![start.to_owned()],
                link_ids: Vec::new(),
                total_cost: 0.0,
            });
        }

        // No link is driven faster than the cruise speed, so the estimate of
        // the cost left in metres, read at that speed, stays under the seconds
        // left.
        let goal_pos = &self.nodes[goal].position;
        let left = |node: &str| self.heuristic(node, goal_pos) / travel.cruise_mps;
        let open_leg = |leg: &Leg| {
            !closed_links.contains(leg.link_id.as_str()) && !closed_nodes.contains(leg.to.as_str())
        };

        // Seconds from the start to the far end of each leg, and the leg before
        // it on that path.
        let mut reached = vec![f64::INFINITY; self.legs.len()];
        let mut came_by: Vec<Option<usize>> = vec![None; self.legs.len()];
        let mut open = BinaryHeap::new();
        for &first in self.legs_out.get(start).into_iter().flatten() {
            let leg = &self.legs[first];
            if open_leg(leg) {
                let turn = arrive.map_or(0.0, |arrive| travel.corner(arrive, leg.leave));
                reached[first] = turn + along(leg);
                open.push(LegEntry {
                    leg: first,
                    score: reached[first] + left(&leg.to),
                });
            }
        }

        while let Some(current) = open.pop() {
            let leg = &self.legs[current.leg];
            let so_far = reached[current.leg];
            if current.score > so_far + left(&leg.to) + 1e-9 {
                continue;
            }
            if leg.to == goal {
                let mut node_ids = vec![leg.to.clone()];
                let mut link_ids = Vec::new();
                let mut at = Some(current.leg);
                while let Some(i) = at {
                    node_ids.push(self.legs[i].from.clone());
                    link_ids.push(self.legs[i].link_id.clone());
                    at = came_by[i];
                }
                node_ids.reverse();
                link_ids.reverse();
                return Ok(PathResult {
                    node_ids,
                    link_ids,
                    total_cost: so_far,
                });
            }
            if !self.nodes[&leg.to].passable() {
                continue;
            }
            for &next in self.legs_out.get(&leg.to).into_iter().flatten() {
                let onward = &self.legs[next];
                if !open_leg(onward) {
                    continue;
                }
                let through = so_far + travel.corner(leg.arrive, onward.leave) + along(onward);
                if through < reached[next] {
                    reached[next] = through;
                    came_by[next] = Some(current.leg);
                    open.push(LegEntry {
                        leg: next,
                        score: through + left(&onward.to),
                    });
                }
            }
        }

        Err(WorldError::NoPath {
            from: start.to_owned(),
            to: goal.to_owned(),
        })
    }

    /// How long the quickest path from each node to `goal` takes, in seconds,
    /// as [`quickest_path_avoiding`](Self::quickest_path_avoiding) would find
    /// it from that node: one search back from `goal` in place of one from each
    /// node, leaving out what [`costs_to`](Self::costs_to) leaves out.
    #[must_use]
    pub fn times_to(
        &self,
        goal: &str,
        closed_nodes: &[String],
        closed_links: &[String],
        travel: &TravelTime,
        busy: &Congestion,
    ) -> HashMap<String, f64> {
        self.times_to_with_links(goal, closed_nodes, closed_links, travel, busy)
            .0
    }

    /// [`times_to`](Self::times_to), with what the same search found for each
    /// link, for [`time_from_link`](Self::time_from_link).
    #[must_use]
    pub fn times_to_with_links(
        &self,
        goal: &str,
        closed_nodes: &[String],
        closed_links: &[String],
        travel: &TravelTime,
        busy: &Congestion,
    ) -> (HashMap<String, f64>, LegTimes) {
        let along = |leg: &Leg| travel.along(leg) + busy.on(leg);
        let closed_nodes: HashSet<&str> = closed_nodes.iter().map(String::as_str).collect();
        let closed_links: HashSet<&str> = closed_links.iter().map(String::as_str).collect();
        let mut times: HashMap<String, f64> = HashMap::new();
        if !self.nodes.contains_key(goal) || closed_nodes.contains(goal) {
            return (times, LegTimes::default());
        }
        times.insert(goal.to_owned(), 0.0);
        let open_leg = |leg: &Leg| {
            !closed_links.contains(leg.link_id.as_str())
                && !closed_nodes.contains(leg.from.as_str())
        };

        // Seconds from setting off along each leg to the goal.
        let mut left = vec![f64::INFINITY; self.legs.len()];
        let mut open = BinaryHeap::new();
        for &last in self.legs_in.get(goal).into_iter().flatten() {
            let leg = &self.legs[last];
            if open_leg(leg) {
                left[last] = along(leg);
                open.push(LegEntry {
                    leg: last,
                    score: left[last],
                });
            }
        }
        while let Some(current) = open.pop() {
            let leg = &self.legs[current.leg];
            let onward = left[current.leg];
            if current.score > onward + 1e-9 {
                continue;
            }
            let known = times.entry(leg.from.clone()).or_insert(f64::INFINITY);
            *known = known.min(onward);
            // A path from a node before this leg drives on through its start,
            // which a charger's node does not allow and the goal ends.
            if leg.from == goal || !self.nodes[&leg.from].passable() {
                continue;
            }
            for &before in self.legs_in.get(&leg.from).into_iter().flatten() {
                let back = &self.legs[before];
                if !open_leg(back) {
                    continue;
                }
                let through = along(back) + travel.corner(back.arrive, leg.leave) + onward;
                if through < left[before] {
                    left[before] = through;
                    open.push(LegEntry {
                        leg: before,
                        score: through,
                    });
                }
            }
        }
        let legs = LegTimes {
            goal: Some(goal.to_owned()),
            left,
        };
        (times, legs)
    }

    /// How long the quickest path to the goal of `times` takes a robot
    /// `metres_left` short of the far end of the link `way`, given as its
    /// `(from, to)` nodes, in seconds: the rest of the link and what stands on
    /// its far node ([`time_to_far_end`](Self::time_to_far_end)), the turn
    /// there onto the next link, and the path on, as
    /// [`quickest_path_arriving`](Self::quickest_path_arriving) would find it.
    /// `None` where no path goes on from the link.
    #[must_use]
    pub fn time_from_link(
        &self,
        times: &LegTimes,
        way: (&str, &str),
        metres_left: f64,
        travel: &TravelTime,
        busy: &Congestion,
    ) -> Option<f64> {
        let goal = times.goal.as_deref()?;
        let leg = self.leg_between(way)?;
        let to_end = self.time_to_far_end(way, metres_left, travel, busy)?;
        if leg.to == goal {
            return Some(to_end);
        }
        let on = self
            .legs_out
            .get(&leg.to)
            .into_iter()
            .flatten()
            .filter_map(|&next| {
                let left = *times.left.get(next)?;
                left.is_finite()
                    .then(|| travel.corner(leg.arrive, self.legs[next].leave) + left)
            })
            .min_by(f64::total_cmp)?;
        Some(to_end + on)
    }

    /// Get a node by ID.
    #[must_use]
    pub fn get_node(&self, id: &str) -> Option<&RouteNode> {
        self.nodes.get(id)
    }

    /// Number of nodes.
    #[must_use]
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// The graph node whose position is closest to `(x, y)`, if any.
    ///
    /// Snaps a continuous robot pose onto the topological graph.
    /// `None` only when the graph has no nodes. Of nodes equally close, the one
    /// with the smallest id, so the answer does not depend on hash order.
    #[must_use]
    pub fn nearest_node(&self, x: f64, y: f64) -> Option<&RouteNode> {
        let probe = Pose::new(x, y, 0.0);
        self.nodes.values().min_by(|a, b| {
            a.position
                .distance_to(&probe)
                .total_cmp(&b.position.distance_to(&probe))
                .then_with(|| a.id.cmp(&b.id))
        })
    }

    /// The **service-point** node nearest `from` by graph distance (shortest-path
    /// cost), for parking a robot during a software update.
    ///
    /// A service point the robot may not end a move on (no-stop, kept for
    /// charging) or that stands inside a dock is left out: the robot would sit
    /// there for the whole update.
    ///
    /// `None` when the graph declares no service point, or none is reachable from
    /// `from`. `from` itself counts at zero cost when it is a service point.
    ///
    /// Ties break on node id so the choice does not ride on `HashMap` iteration
    /// order: runs must stay deterministic.
    #[must_use]
    pub fn nearest_service_point(&self, from: &str) -> Option<&str> {
        self.nodes
            .values()
            .filter(|n| {
                n.service_point && n.ends_moves() && !n.has_constraint(node_constraint::DOCK)
            })
            .filter_map(|n| {
                if n.id == from {
                    Some((0.0, n.id.as_str()))
                } else {
                    self.shortest_path(from, &n.id)
                        .ok()
                        .map(|p| (p.total_cost, n.id.as_str()))
                }
            })
            .min_by(|(a_cost, a_id), (b_cost, b_id)| {
                a_cost.total_cmp(b_cost).then_with(|| a_id.cmp(b_id))
            })
            .map(|(_, id)| id)
    }

    /// Distance from `(x, y)` to the route network: the nearest node or point on
    /// a link, along its shape. `None` only when the graph has no nodes.
    #[must_use]
    pub fn distance_to_network(&self, x: f64, y: f64) -> Option<f64> {
        let to_nodes = self
            .nodes
            .values()
            .map(|n| float::hypot(n.position.x - x, n.position.y - y))
            .min_by(f64::total_cmp)?;
        Some(
            self.shapes
                .values()
                .map(|shape| shape.distance_to(x, y))
                .fold(to_nodes, f64::min),
        )
    }

    /// Where a robot standing at `(x, y)` facing `theta` may set off along the
    /// network without turning on the spot.
    ///
    /// At a node it has reached, as a robot judges its own arrival, it sets off
    /// from that node. Anywhere else it stands on links: it may go on to the far
    /// end of an enabled link it stands on, no farther off it than that far
    /// node's arrival radius (`on_link` for a node without its own) — the robot
    /// judges the join by the radius of the waypoint it drives to — and
    /// whose drive faces the way the robot does, within `heading_tolerance`
    /// radians. A link drawn the other way between the same nodes counts the
    /// same, so a robot goes back only along a link drawn for it and with the
    /// heading that link drives at. Turning mid-link is more dangerous than
    /// either, so a robot neither way allows has nowhere to go and stays put.
    ///
    /// A robot that cannot follow a link from where it stands on it
    /// (`follows_from_mid_link` false) drives straight for the first node of
    /// its route, facing it: for such a robot only a straight link driven facing
    /// forward counts, since a curve would be cut across and a link driven any
    /// other way would turn it. `None` only when the graph has no nodes.
    #[must_use]
    pub fn departure(
        &self,
        x: f64,
        y: f64,
        theta: f64,
        on_link: f64,
        heading_tolerance: f64,
        follows_from_mid_link: bool,
    ) -> Option<Departure> {
        let nearest = self.nearest_node(x, y)?;
        let radius = nearest
            .arrival_radius
            .unwrap_or_else(|| self.node_arrival_radius());
        if float::hypot(nearest.position.x - x, nearest.position.y - y) <= radius {
            return Some(Departure::AtNode(nearest.id.clone()));
        }
        let mut ends: Vec<LinkExit> = self
            .links
            .iter()
            .filter(|link| link.enabled)
            .filter(|link| {
                follows_from_mid_link
                    || (link.trajectory.is_none()
                        && link.drive.is_none_or(|d| {
                            d.orientation_type == OrientationType::Tangential
                                && d.orientation.abs() <= heading_tolerance
                        }))
            })
            .filter_map(|link| {
                let spot = self
                    .shapes
                    .get(&(link.from.clone(), link.to.clone()))?
                    .locate(x, y);
                let drive = link.drive.unwrap_or_default();
                let facing = match drive.orientation_type {
                    OrientationType::Tangential => spot.heading + drive.orientation,
                    OrientationType::Global => drive.orientation,
                };
                let off = theta - facing;
                let reach = self
                    .nodes
                    .get(&link.to)
                    .and_then(|n| n.arrival_radius)
                    .unwrap_or(on_link);
                (spot.gap <= reach
                    && float::atan2(float::sin(off), float::cos(off)).abs() <= heading_tolerance)
                    .then(|| LinkExit {
                        from: link.from.clone(),
                        to: link.to.clone(),
                        left: spot.left,
                    })
            })
            .collect();
        ends.sort_by(|a, b| a.to.cmp(&b.to).then(a.left.total_cmp(&b.left)));
        ends.dedup_by(|later, first| later.to == first.to);
        Some(Departure::OnLink(ends))
    }

    /// Straight-line distance to the goal, scaled by
    /// [`heuristic_scale`](Self::heuristic_scale): never more than the cost left,
    /// so A* stays exact.
    fn heuristic(&self, node_id: &str, goal_pos: &Pose) -> f64 {
        self.nodes.get(node_id).map_or(0.0, |n| {
            n.position.distance_to(goal_pos) * self.heuristic_scale
        })
    }

    fn reconstruct_path(
        came_from: &HashMap<String, (String, String)>,
        g_score: &HashMap<String, f64>,
        start: &str,
        goal: &str,
    ) -> PathResult {
        let mut node_ids = vec![goal.to_owned()];
        let mut link_ids = Vec::new();
        let mut current = goal.to_owned();

        while current != start {
            if let Some((prev, link)) = came_from.get(&current) {
                node_ids.push(prev.clone());
                link_ids.push(link.clone());
                current = prev.clone();
            } else {
                // Should never happen if A* terminated at goal correctly.
                debug_assert!(
                    false,
                    "reconstruct_path: broken came_from chain at {current}"
                );
                break;
            }
        }

        node_ids.reverse();
        link_ids.reverse();

        let total_cost = g_score.get(goal).copied().unwrap_or(0.0);

        PathResult {
            node_ids,
            link_ids,
            total_cost,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity::{RouteLink, RouteNode};
    use crate::types::Pose;

    fn make_node(id: &str, x: f64, y: f64) -> RouteNode {
        RouteNode {
            enabled: true,
            id: id.to_owned(),
            label: None,
            position: Pose::new(x, y, 0.0),
            constraints: vec![],
            service_point: false,
            wait_models: Vec::new(),
            arrival_radius: None,
        }
    }

    fn make_link(id: &str, from: &str, to: &str) -> RouteLink {
        RouteLink {
            trajectory: None,
            enabled: true,
            id: id.to_owned(),
            from: from.to_owned(),
            to: to.to_owned(),
            speed_limit: None,
            cost: None,
            drive: None,
        }
    }

    /// Two-way travel is two links (ADR-072).
    fn two_way(id: &str, a: &str, b: &str) -> [RouteLink; 2] {
        [make_link(id, a, b), make_link(&format!("{id}~r"), b, a)]
    }

    /// A quarter turn left of radius 10 from A (0, 0) heading +x to B (10, 10):
    /// 15.71 m along, 14.14 m across.
    fn quarter_link(id: &str) -> RouteLink {
        RouteLink {
            trajectory: Some(
                probe_math::nurbs::Nurbs::arc([0.0, 0.0], 0.0, [10.0, 10.0]).expect("an arc"),
            ),
            ..make_link(id, "A", "B")
        }
    }

    /// A curved link costs what a robot drives along it, not its chord: here the
    /// quarter turn (15.71 m) loses to a straight way round through C (14.51 m)
    /// that its chord (14.14 m) would beat. See ADR-096 D6.
    #[test]
    fn a_curved_link_costs_its_length_along_the_curve() {
        let graph = RouteGraph::from_nodes_and_links(
            vec![
                make_node("A", 0.0, 0.0),
                make_node("B", 10.0, 10.0),
                make_node("C", 5.0, 5.0 - 1.25_f64.sqrt() * 2.0),
            ],
            &[
                quarter_link("AB"),
                make_link("AC", "A", "C"),
                make_link("CB", "C", "B"),
            ],
        );
        let shape = graph.shape("A", "B").expect("a shape");
        assert!((shape.length - 5.0 * std::f64::consts::PI).abs() < 1e-6);
        assert!(shape.points.len() > 2);
        let path = graph.shortest_path("A", "B").expect("a path");
        assert_eq!(path.node_ids, ["A", "C", "B"], "cost {}", path.total_cost);
        assert!(path.total_cost < shape.length);
    }

    /// The network's distance follows a curved link, not its chord; a curve the
    /// kernel refuses is read straight.
    #[test]
    fn distance_to_network_follows_a_curved_link() {
        let nodes = || vec![make_node("A", 0.0, 0.0), make_node("B", 10.0, 10.0)];
        let graph = RouteGraph::from_nodes_and_links(nodes(), &[quarter_link("AB")]);
        // The arc's middle, centre (0, 10): (7.07, 2.93). The chord's middle (5, 5)
        // lies 2.93 m inside it.
        let middle = [
            10.0 * std::f64::consts::FRAC_1_SQRT_2,
            10.0 - 10.0 * std::f64::consts::FRAC_1_SQRT_2,
        ];
        let d = |x, y| graph.distance_to_network(x, y).unwrap();
        assert!(d(middle[0], middle[1]) < 0.005);
        assert!((d(5.0, 5.0) - (10.0 - 50.0_f64.sqrt())).abs() < 0.005);

        let mut broken = quarter_link("AB");
        if let Some(curve) = broken.trajectory.as_mut() {
            curve.degree = 9;
        }
        let graph = RouteGraph::from_nodes_and_links(nodes(), &[broken]);
        assert_eq!(
            graph.shape("A", "B").unwrap().points,
            [[0.0, 0.0], [10.0, 10.0]]
        );
        assert!(graph.distance_to_network(5.0, 5.0).unwrap() < 1e-9);
    }

    /// The rest of a link from a point beside it: the foot of that point on the
    /// link, then the points after it.
    #[test]
    fn a_shape_gives_what_is_left_of_it_ahead_of_a_point() {
        let shape = LinkShape {
            points: vec![[0.0, 0.0], [4.0, 0.0], [4.0, 4.0]],
            length: 8.0,
        };
        assert_eq!(
            shape.ahead_of(1.0, -1.0),
            [[1.0, 0.0], [4.0, 0.0], [4.0, 4.0]]
        );
        assert_eq!(shape.ahead_of(5.0, 2.0), [[4.0, 2.0], [4.0, 4.0]]);
        assert!((shape.distance_to(2.0, 3.0) - 2.0).abs() < 1e-12);
    }

    #[test]
    fn distance_to_network_measures_to_the_nearest_node_or_link() {
        let graph = RouteGraph::from_nodes_and_links(
            vec![
                make_node("A", 0.0, 0.0),
                make_node("B", 10.0, 0.0),
                make_node("C", 30.0, 0.0),
            ],
            &[make_link("AB", "A", "B")],
        );
        let d = |x, y| graph.distance_to_network(x, y).unwrap();
        assert!(d(0.0, 0.0).abs() < 1e-9, "on a node");
        assert!(d(4.0, 0.0).abs() < 1e-9, "on a link");
        assert!((d(4.0, 3.0) - 3.0).abs() < 1e-9, "beside a link");
        assert!((d(-3.0, 4.0) - 5.0).abs() < 1e-9, "past a link's end");
        assert!(
            (d(20.0, 0.0) - 10.0).abs() < 1e-9,
            "a node with no link counts as a point"
        );
        assert_eq!(RouteGraph::default().distance_to_network(0.0, 0.0), None);
    }

    #[test]
    fn shortest_path_simple() {
        //  A --1-- B --1-- C
        let nodes = vec![
            make_node("A", 0.0, 0.0),
            make_node("B", 1.0, 0.0),
            make_node("C", 2.0, 0.0),
        ];
        let links = vec![make_link("L1", "A", "B"), make_link("L2", "B", "C")];
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);

        let path = graph.shortest_path("A", "C").unwrap();
        assert_eq!(path.node_ids, vec!["A", "B", "C"]);
        assert_eq!(path.link_ids, vec!["L1", "L2"]);
        assert!((path.total_cost - 2.0).abs() < 1e-10);
    }

    #[test]
    fn shortest_path_prefers_shortcut() {
        //  A --10-- B --10-- C
        //  |                 |
        //  +------5----------+
        let nodes = vec![
            make_node("A", 0.0, 0.0),
            make_node("B", 10.0, 0.0),
            make_node("C", 5.0, 0.0),
        ];
        let links = vec![
            make_link("L1", "A", "B"),
            make_link("L2", "B", "C"),
            make_link("L3", "A", "C"),
        ];
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);

        let path = graph.shortest_path("A", "C").unwrap();
        assert_eq!(path.node_ids, vec!["A", "C"]);
    }

    /// A --C-- B the short way through a charger's node, A --D-- B the long way.
    fn around_a_charger() -> RouteGraph {
        let mut charger = make_node("C", 5.0, 0.0);
        charger.constraints = vec![node_constraint::CHARGING_ONLY.into()];
        let nodes = vec![
            make_node("A", 0.0, 0.0),
            make_node("B", 10.0, 0.0),
            charger,
            make_node("D", 5.0, 8.0),
        ];
        let links: Vec<RouteLink> = [
            two_way("AC", "A", "C"),
            two_way("CB", "C", "B"),
            two_way("AD", "A", "D"),
            two_way("DB", "D", "B"),
        ]
        .concat();
        RouteGraph::from_nodes_and_links(nodes, &links)
    }

    #[test]
    fn a_route_goes_around_a_charging_only_node_and_may_start_or_end_on_it() {
        let graph = around_a_charger();
        assert_eq!(
            graph.shortest_path("A", "B").unwrap().node_ids,
            ["A", "D", "B"]
        );
        assert_eq!(graph.shortest_path("A", "C").unwrap().node_ids, ["A", "C"]);
        assert_eq!(graph.shortest_path("C", "B").unwrap().node_ids, ["C", "B"]);
        assert_eq!(graph.shortest_path("C", "C").unwrap().node_ids, ["C"]);

        // With the long way gone, nothing else leads through the charger.
        let only_through = graph.retain_enabled(&|n| n.id != "D", &|_| true);
        assert!(matches!(
            only_through.shortest_path("A", "B"),
            Err(WorldError::NoPath { .. })
        ));
    }

    #[test]
    fn a_route_avoids_closed_nodes_and_links_and_a_closed_end_is_unknown() {
        let nodes = vec![
            make_node("A", 0.0, 0.0),
            make_node("B", 10.0, 0.0),
            make_node("M", 5.0, 0.0),
            make_node("D", 5.0, 8.0),
        ];
        let links: Vec<RouteLink> = [
            two_way("AM", "A", "M"),
            two_way("MB", "M", "B"),
            two_way("AD", "A", "D"),
            two_way("DB", "D", "B"),
        ]
        .concat();
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);
        let ids = |ids: &[&str]| ids.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let route = |closed_nodes: &[&str], closed_links: &[&str]| {
            graph
                .shortest_path_avoiding("A", "B", &ids(closed_nodes), &ids(closed_links))
                .map(|p| p.node_ids)
        };

        assert_eq!(route(&[], &[]).unwrap(), ["A", "M", "B"]);
        assert_eq!(route(&["M"], &[]).unwrap(), ["A", "D", "B"]);
        assert_eq!(route(&[], &["MB"]).unwrap(), ["A", "D", "B"]);
        assert_eq!(
            route(&[], &["MB~r"]).unwrap(),
            ["A", "M", "B"],
            "only the link closed is closed, not its reverse"
        );
        assert!(matches!(
            route(&["M", "D"], &[]),
            Err(WorldError::NoPath { .. })
        ));
        assert!(matches!(
            route(&["B"], &[]),
            Err(WorldError::RouteNodeNotFound(id)) if id == "B"
        ));
    }

    #[test]
    fn no_path() {
        let nodes = vec![make_node("A", 0.0, 0.0), make_node("B", 1.0, 0.0)];
        let links: Vec<RouteLink> = vec![]; // No links.
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);

        let result = graph.shortest_path("A", "B");
        assert!(result.is_err());
    }

    #[test]
    fn start_equals_goal() {
        let nodes = vec![make_node("A", 0.0, 0.0), make_node("B", 1.0, 0.0)];
        let links = vec![make_link("L1", "A", "B")];
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);

        let path = graph.shortest_path("A", "A").unwrap();
        assert_eq!(path.node_ids, vec!["A"]);
        assert!(path.link_ids.is_empty());
        assert!((path.total_cost).abs() < f64::EPSILON);
    }

    /// A link cheaper than its length must not mislead the search: the path of
    /// least cost is found even when it runs far from the goal.
    #[test]
    fn a_cost_below_the_distance_still_gives_the_cheapest_path() {
        let cost = |id, from, to, c| RouteLink {
            cost: Some(c),
            ..make_link(id, from, to)
        };
        let graph = RouteGraph::from_nodes_and_links(
            vec![
                make_node("A", 0.0, 0.0),
                make_node("X", 100.0, 0.0),
                make_node("G", 1.0, 0.0),
            ],
            &[
                cost("AG", "A", "G", 10.0),
                cost("AX", "A", "X", 1.0),
                cost("XG", "X", "G", 1.0),
            ],
        );
        let path = graph.shortest_path("A", "G").unwrap();
        assert_eq!(path.node_ids, vec!["A", "X", "G"]);
        assert!((path.total_cost - 2.0).abs() < 1e-9);

        let free = RouteGraph::from_nodes_and_links(
            vec![
                make_node("A", 0.0, 0.0),
                make_node("X", 100.0, 0.0),
                make_node("G", 1.0, 0.0),
            ],
            &[
                cost("AG", "A", "G", 0.5),
                cost("AX", "A", "X", 0.0),
                cost("XG", "X", "G", 0.0),
            ],
        );
        let path = free.shortest_path("A", "G").unwrap();
        assert_eq!(path.node_ids, vec!["A", "X", "G"], "a cost of zero");
        assert!(path.total_cost.abs() < 1e-9);
    }

    #[test]
    fn explicit_cost_overrides_euclidean() {
        let nodes = vec![
            make_node("A", 0.0, 0.0),
            make_node("B", 1.0, 0.0),
            make_node("C", 2.0, 0.0),
        ];
        // Direct A→C with high explicit cost vs A→B→C euclidean (cheap).
        let links = vec![
            make_link("L1", "A", "B"),
            make_link("L2", "B", "C"),
            RouteLink {
                trajectory: None,
                enabled: true,
                id: "L3".to_owned(),
                from: "A".to_owned(),
                to: "C".to_owned(),
                speed_limit: None,
                cost: Some(100.0),
                drive: None,
            },
        ];
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);
        let path = graph.shortest_path("A", "C").unwrap();
        // Should prefer A→B→C (cost ~2.0) over direct A→C (cost 100.0).
        assert_eq!(path.node_ids, vec!["A", "B", "C"]);
    }

    #[test]
    fn empty_graph() {
        let graph = RouteGraph::default();
        assert_eq!(graph.node_count(), 0);
        assert!(graph.get_node("X").is_none());
    }

    #[test]
    fn get_node_found_and_missing() {
        let nodes = vec![make_node("A", 0.0, 0.0)];
        let graph = RouteGraph::from_nodes_and_links(nodes, &[]);
        assert!(graph.get_node("A").is_some());
        assert!(graph.get_node("Z").is_none());
    }

    #[test]
    fn nearest_node_snaps_to_closest() {
        let nodes = vec![
            make_node("A", 0.0, 0.0),
            make_node("B", 10.0, 0.0),
            make_node("C", 10.0, 10.0),
        ];
        let graph = RouteGraph::from_nodes_and_links(nodes, &[]);
        assert_eq!(graph.nearest_node(1.0, 0.5).unwrap().id, "A");
        assert_eq!(graph.nearest_node(9.0, 1.0).unwrap().id, "B");
        assert_eq!(graph.nearest_node(8.0, 9.0).unwrap().id, "C");
        assert!(RouteGraph::default().nearest_node(0.0, 0.0).is_none());
    }

    #[test]
    fn nearest_node_breaks_a_tie_by_id_in_every_graph() {
        // Each graph hashes its nodes with a fresh seed, so an order-dependent pick
        // would come out differently across these builds.
        for _ in 0..32 {
            let nodes = vec![
                make_node("B", 1.0, 0.0),
                make_node("A", -1.0, 0.0),
                make_node("C", 0.0, 1.0),
            ];
            let graph = RouteGraph::from_nodes_and_links(nodes, &[]);
            assert_eq!(graph.nearest_node(0.0, 0.0).unwrap().id, "A");
        }
    }

    fn sp_node(id: &str, x: f64, y: f64) -> RouteNode {
        RouteNode {
            service_point: true,
            wait_models: Vec::new(),
            ..make_node(id, x, y)
        }
    }

    #[test]
    fn nearest_service_point_by_graph_distance() {
        //  A(sp) --1-- B --3-- C(sp)
        let nodes = vec![
            sp_node("A", 0.0, 0.0),
            make_node("B", 1.0, 0.0),
            sp_node("C", 4.0, 0.0),
        ];
        let links = [two_way("L1", "A", "B"), two_way("L2", "B", "C")].concat();
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);
        // From B, A costs 1 and C costs 3 → the nearer service point is A.
        assert_eq!(graph.nearest_service_point("B"), Some("A"));
        // A service point resolves to itself at zero cost.
        assert_eq!(graph.nearest_service_point("C"), Some("C"));
    }

    #[test]
    fn a_service_point_a_robot_may_not_stand_on_is_passed_over() {
        //  A(sp) --1-- B --1-- C(sp) --1-- D(sp)
        for constraint in [
            node_constraint::NO_STOP,
            node_constraint::CHARGING_ONLY,
            node_constraint::DOCK,
        ] {
            let mut near = sp_node("C", 2.0, 0.0);
            near.constraints = vec![constraint.into()];
            let nodes = vec![
                sp_node("A", -1.0, 0.0),
                make_node("B", 1.0, 0.0),
                near,
                sp_node("D", 3.5, 0.0),
            ];
            let links = [
                two_way("L1", "A", "B"),
                two_way("L2", "B", "C"),
                two_way("L3", "C", "D"),
            ]
            .concat();
            let graph = RouteGraph::from_nodes_and_links(nodes, &links);
            assert_eq!(graph.nearest_service_point("B"), Some("A"), "{constraint}");
            assert_eq!(graph.nearest_service_point("C"), Some("D"), "{constraint}");
        }
    }

    #[test]
    fn nearest_service_point_none_when_absent() {
        let nodes = vec![make_node("A", 0.0, 0.0), make_node("B", 1.0, 0.0)];
        let links = vec![make_link("L1", "A", "B")];
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);
        assert_eq!(graph.nearest_service_point("A"), None);
    }

    #[test]
    fn unknown_start_or_goal() {
        let nodes = vec![make_node("A", 0.0, 0.0)];
        let graph = RouteGraph::from_nodes_and_links(nodes, &[]);
        assert!(graph.shortest_path("UNKNOWN", "A").is_err());
        assert!(graph.shortest_path("A", "UNKNOWN").is_err());
    }

    /// A link goes one way (ADR-072); the way back is its own link.
    #[test]
    fn a_link_goes_one_way() {
        let nodes = vec![make_node("A", 0.0, 0.0), make_node("B", 1.0, 0.0)];
        let one_way = RouteGraph::from_nodes_and_links(nodes.clone(), &[make_link("L1", "A", "B")]);
        assert!(one_way.shortest_path("A", "B").is_ok());
        assert!(one_way.shortest_path("B", "A").is_err());

        let both = RouteGraph::from_nodes_and_links(nodes, &two_way("L1", "A", "B"));
        assert_eq!(both.shortest_path("B", "A").unwrap().link_ids, vec!["L1~r"]);
    }

    /// A robot sets off from a node it has reached; on a link, only on to the far
    /// end of a link whose drive faces its way — back only along a link drawn the
    /// other way, at that link's heading — and nowhere when no link it stands on
    /// lets it go without turning. A switched-off link offers no way.
    #[test]
    fn a_robot_sets_off_along_a_link_it_stands_on_only_the_way_it_faces() {
        use crate::entity::LinkDrive;
        use std::f64::consts::PI;

        let tol = 5.0_f64.to_radians();
        let nodes = || vec![make_node("A", 0.0, 0.0), make_node("B", 10.0, 0.0)];
        let one_way = RouteGraph::from_nodes_and_links(nodes(), &[make_link("AB", "A", "B")]);
        let ends = |g: &RouteGraph, x: f64, theta: f64| match g
            .departure(x, 0.05, theta, 0.5, tol, true)
        {
            Some(Departure::OnLink(ends)) => ends.into_iter().map(|e| e.to).collect::<Vec<_>>(),
            other => panic!("{other:?}"),
        };

        assert_eq!(
            one_way.departure(0.02, 0.0, PI / 2.0, 0.5, tol, true),
            Some(Departure::AtNode("A".into())),
            "at a node, whichever way it faces"
        );
        match one_way.departure(4.0, 0.05, 0.0, 0.5, tol, true) {
            Some(Departure::OnLink(ends)) => {
                assert_eq!(ends.len(), 1);
                assert_eq!((ends[0].from.as_str(), ends[0].to.as_str()), ("A", "B"));
                assert!((ends[0].left - 6.0).abs() < 1e-9, "{ends:?}");
            }
            other => panic!("{other:?}"),
        }
        assert!(
            ends(&one_way, 4.0, PI).is_empty(),
            "facing back on a one-way link"
        );
        assert!(
            ends(&one_way, 4.0, 0.3).is_empty(),
            "facing well off the link"
        );
        assert!(
            matches!(one_way.departure(4.0, 2.0, 0.0, 0.5, tol, true), Some(Departure::OnLink(e)) if e.is_empty()),
            "off every link"
        );

        let two = RouteGraph::from_nodes_and_links(nodes(), &two_way("L", "A", "B"));
        assert_eq!(ends(&two, 4.0, 0.0), vec!["B"]);
        assert_eq!(
            ends(&two, 4.0, PI),
            vec!["A"],
            "facing the way the other link drives"
        );

        let mut backing = make_link("BA", "B", "A");
        backing.drive = Some(LinkDrive {
            orientation: PI,
            ..LinkDrive::default()
        });
        let backs =
            RouteGraph::from_nodes_and_links(nodes(), &[make_link("AB", "A", "B"), backing]);
        assert_eq!(
            ends(&backs, 4.0, 0.0),
            vec!["A", "B"],
            "on, or back along a link driven backwards"
        );
        match backs.departure(4.0, 0.05, 0.0, 0.5, tol, false) {
            Some(Departure::OnLink(ends)) => {
                assert_eq!(
                    ends.len(),
                    1,
                    "a robot that only drives straight at a node, facing it: {ends:?}"
                );
                assert_eq!(ends[0].to, "B");
            }
            other => panic!("{other:?}"),
        }

        let mut off = make_link("AB", "A", "B");
        off.enabled = false;
        let switched_off = RouteGraph::from_nodes_and_links(nodes(), &[off]);
        assert!(ends(&switched_off, 4.0, 0.0).is_empty());
    }

    /// On a curved link the way it runs is the curve's, and what is left is
    /// measured along the curve.
    #[test]
    fn a_robot_on_a_curve_sets_off_along_the_curve() {
        let graph = RouteGraph::from_nodes_and_links(
            vec![make_node("A", 0.0, 0.0), make_node("B", 10.0, 10.0)],
            &[quarter_link("AB")],
        );
        let half = std::f64::consts::FRAC_PI_4;
        // Halfway round the quarter of radius 10 about (0, 10).
        let (x, y) = (10.0 * float::sin(half), 10.0 - 10.0 * float::cos(half));
        match graph.departure(x, y, half, 0.2, 2.0_f64.to_radians(), true) {
            Some(Departure::OnLink(ends)) => {
                assert_eq!(ends.len(), 1, "{ends:?}");
                assert_eq!(ends[0].to, "B");
                let quarter = 10.0 * std::f64::consts::FRAC_PI_2;
                assert!((ends[0].left - quarter / 2.0).abs() < 0.05, "{ends:?}");
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(
            graph.departure(x, y, half, 0.2, 2.0_f64.to_radians(), false),
            Some(Departure::OnLink(Vec::new())),
            "a robot that would cut the curve across"
        );
    }
}
