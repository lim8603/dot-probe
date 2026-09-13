use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

use crate::entity::{Direction, RouteLink, RouteNode};
use crate::error::WorldError;
use crate::types::Pose;

/// Route graph with A* pathfinding.
#[derive(Debug, Clone, Default)]
pub struct RouteGraph {
    nodes: HashMap<String, RouteNode>,
    /// The links as authored, kept so a subgraph can be rebuilt from them
    /// ([`retain_enabled`](Self::retain_enabled)). The adjacency below is the
    /// flattened form A* walks; rebuilding from it would lose `direction` and
    /// double-count a bidirectional link.
    links: Vec<RouteLink>,
    /// Adjacency list: node ID → list of (neighbor, cost, link).
    adjacency: HashMap<String, Vec<Neighbor>>,
}

#[derive(Debug, Clone)]
struct Neighbor {
    node_id: String,
    cost: f64,
    link_id: String,
}

/// A* open-set entry.
struct AStarEntry {
    node_id: String,
    f_score: f64,
}

impl PartialEq for AStarEntry {
    fn eq(&self, other: &Self) -> bool {
        self.f_score == other.f_score
    }
}

impl Eq for AStarEntry {}

impl PartialOrd for AStarEntry {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for AStarEntry {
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
        for link in links {
            let cost = link
                .cost
                .unwrap_or_else(|| Self::euclidean_cost(&node_map, &link.from, &link.to));

            match link.direction {
                Direction::Forward => {
                    adjacency
                        .entry(link.from.clone())
                        .or_default()
                        .push(Neighbor {
                            node_id: link.to.clone(),
                            cost,
                            link_id: link.id.clone(),
                        });
                }
                Direction::Backward => {
                    // Backward: only to → from direction is traversable.
                    adjacency
                        .entry(link.to.clone())
                        .or_default()
                        .push(Neighbor {
                            node_id: link.from.clone(),
                            cost,
                            link_id: link.id.clone(),
                        });
                }
                Direction::Bidirectional => {
                    adjacency
                        .entry(link.from.clone())
                        .or_default()
                        .push(Neighbor {
                            node_id: link.to.clone(),
                            cost,
                            link_id: link.id.clone(),
                        });
                    adjacency
                        .entry(link.to.clone())
                        .or_default()
                        .push(Neighbor {
                            node_id: link.from.clone(),
                            cost,
                            link_id: link.id.clone(),
                        });
                }
            }
        }

        Self {
            nodes: node_map,
            links: links.to_vec(),
            adjacency,
        }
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
        Self::from_nodes_and_links(nodes, &links)
    }

    /// The links as authored — what a subgraph is rebuilt from, and what a
    /// console needs to draw a link that is switched off.
    #[must_use]
    pub fn links(&self) -> &[RouteLink] {
        &self.links
    }

    /// Every node, in no particular order.
    pub fn nodes(&self) -> impl Iterator<Item = &RouteNode> {
        self.nodes.values()
    }

    /// A* shortest path from `start` to `goal`.
    ///
    /// # Errors
    ///
    /// Returns `RouteNodeNotFound` if start/goal are unknown, or `NoPath` if unreachable.
    pub fn shortest_path(&self, start: &str, goal: &str) -> Result<PathResult, WorldError> {
        if !self.nodes.contains_key(start) {
            return Err(WorldError::RouteNodeNotFound(start.to_owned()));
        }
        if !self.nodes.contains_key(goal) {
            return Err(WorldError::RouteNodeNotFound(goal.to_owned()));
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

            if let Some(neighbors) = self.adjacency.get(&current.node_id) {
                for neighbor in neighbors {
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
    /// Used to snap a continuous robot pose onto the topological graph (e.g. the
    /// Fleet tick mapping a robot position to a route origin / current node).
    /// `None` only when the graph has no nodes.
    #[must_use]
    pub fn nearest_node(&self, x: f64, y: f64) -> Option<&RouteNode> {
        let probe = Pose::new(x, y, 0.0);
        self.nodes.values().min_by(|a, b| {
            a.position
                .distance_to(&probe)
                .total_cmp(&b.position.distance_to(&probe))
        })
    }

    /// The **service-point** node nearest `from` by graph distance (shortest-path
    /// cost), for parking a robot during a software update (TASK-064 ④-b-②b).
    ///
    /// `None` when the graph declares no service point, or none is reachable from
    /// `from`. `from` itself counts at zero cost when it is a service point.
    ///
    /// Ties break on node id so the choice does not ride on `HashMap` iteration
    /// order — the same reason the fleet sorts its charge cycles (determinism
    /// gate, TASK-139).
    #[must_use]
    pub fn nearest_service_point(&self, from: &str) -> Option<&str> {
        self.nodes
            .values()
            .filter(|n| n.service_point)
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

    /// Euclidean heuristic (admissible for A*).
    fn heuristic(&self, node_id: &str, goal_pos: &Pose) -> f64 {
        self.nodes
            .get(node_id)
            .map_or(0.0, |n| n.position.distance_to(goal_pos))
    }

    fn euclidean_cost(nodes: &HashMap<String, RouteNode>, from: &str, to: &str) -> f64 {
        match (nodes.get(from), nodes.get(to)) {
            (Some(a), Some(b)) => a.position.distance_to(&b.position),
            _ => 1.0,
        }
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
    use crate::entity::{Direction, RouteLink, RouteNode};
    use crate::types::Pose;

    fn make_node(id: &str, x: f64, y: f64) -> RouteNode {
        RouteNode {
            enabled: true,
            id: id.to_owned(),
            label: None,
            position: Pose::new(x, y, 0.0),
            constraints: vec![],
            service_point: false,
        }
    }

    fn make_link(id: &str, from: &str, to: &str) -> RouteLink {
        RouteLink {
            enabled: true,
            id: id.to_owned(),
            from: from.to_owned(),
            to: to.to_owned(),
            direction: Direction::Bidirectional,
            speed_limit: None,
            cost: None,
        }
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
                enabled: true,
                id: "L3".to_owned(),
                from: "A".to_owned(),
                to: "C".to_owned(),
                direction: Direction::Bidirectional,
                speed_limit: None,
                cost: Some(100.0),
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

    fn sp_node(id: &str, x: f64, y: f64) -> RouteNode {
        RouteNode {
            service_point: true,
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
        let links = vec![make_link("L1", "A", "B"), make_link("L2", "B", "C")];
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);
        // From B, A costs 1 and C costs 3 → the nearer service point is A.
        assert_eq!(graph.nearest_service_point("B"), Some("A"));
        // A service point resolves to itself at zero cost.
        assert_eq!(graph.nearest_service_point("C"), Some("C"));
    }

    #[test]
    fn nearest_service_point_none_when_absent() {
        let nodes = vec![make_node("A", 0.0, 0.0), make_node("B", 1.0, 0.0)];
        let links = vec![make_link("L1", "A", "B")];
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);
        assert_eq!(graph.nearest_service_point("A"), None);
    }

    #[test]
    fn backward_only_link() {
        let nodes = vec![make_node("A", 0.0, 0.0), make_node("B", 1.0, 0.0)];
        let links = vec![RouteLink {
            enabled: true,
            id: "L1".to_owned(),
            from: "A".to_owned(),
            to: "B".to_owned(),
            direction: Direction::Backward,
            speed_limit: None,
            cost: None,
        }];
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);
        // Backward: only to → from (B → A) is traversable.
        assert!(graph.shortest_path("A", "B").is_err());
        assert!(graph.shortest_path("B", "A").is_ok());
    }

    #[test]
    fn unknown_start_or_goal() {
        let nodes = vec![make_node("A", 0.0, 0.0)];
        let graph = RouteGraph::from_nodes_and_links(nodes, &[]);
        assert!(graph.shortest_path("UNKNOWN", "A").is_err());
        assert!(graph.shortest_path("A", "UNKNOWN").is_err());
    }

    #[test]
    fn forward_only_link() {
        let nodes = vec![make_node("A", 0.0, 0.0), make_node("B", 1.0, 0.0)];
        let links = vec![RouteLink {
            enabled: true,
            id: "L1".to_owned(),
            from: "A".to_owned(),
            to: "B".to_owned(),
            direction: Direction::Forward,
            speed_limit: None,
            cost: None,
        }];
        let graph = RouteGraph::from_nodes_and_links(nodes, &links);

        // A→B works.
        assert!(graph.shortest_path("A", "B").is_ok());
        // B→A should fail (forward-only).
        assert!(graph.shortest_path("B", "A").is_err());
    }
}
