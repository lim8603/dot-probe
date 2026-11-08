//! A grid over a route graph's nodes, to find the node nearest a point by
//! reading the few cells around it rather than every node.
//!
//! The fleet snaps each robot to the network several times a tick, for each
//! robot it judges, and some judgements read every other robot's node in turn:
//! a scan of every node there grows with the robots squared times the nodes,
//! seconds a tick on a site of a few thousand nodes and a few hundred robots.
//!
//! It finds the node [`RouteGraph::nearest_node`] finds, always: the same
//! distance ([`Pose::distance_to`]), and of nodes at one distance the first in
//! the graph's own order, which this takes when it is built. The graph must not
//! change after: it is built with the graph it reads and kept beside it. A
//! point outside the nodes' bounds, or one that is not finite, is answered by
//! reading every node, as such a point is rare and the grid's bounds say
//! nothing of it.

use probe_world::{Pose, RouteGraph};

/// The grid: each cell lists the nodes in it by their place in the graph's
/// order.
#[derive(Debug, Clone, Default)]
pub struct NodeGrid {
    /// Each node's id and position, in the graph's order.
    nodes: Vec<(String, Pose)>,
    /// The lower corner of the nodes' bounds, m.
    origin: (f64, f64),
    /// The side of a cell, m.
    cell: f64,
    cols: usize,
    rows: usize,
    /// The nodes in each cell, row by row, by their index in `nodes`.
    cells: Vec<Vec<usize>>,
    /// No grid: a node's position is not finite, or there are no nodes. Every
    /// question reads every node.
    scan_only: bool,
}

impl NodeGrid {
    /// The grid over `graph`'s nodes, in the order it holds them now.
    #[must_use]
    pub fn of(graph: &RouteGraph) -> Self {
        let nodes: Vec<(String, Pose)> = graph
            .nodes()
            .map(|n| (n.id.clone(), n.position.clone()))
            .collect();
        let finite = nodes
            .iter()
            .all(|(_, p)| p.x.is_finite() && p.y.is_finite());
        if nodes.is_empty() || !finite {
            return Self {
                nodes,
                scan_only: true,
                ..Self::default()
            };
        }
        let (mut x0, mut y0) = (f64::INFINITY, f64::INFINITY);
        let (mut x1, mut y1) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
        for (_, p) in &nodes {
            x0 = x0.min(p.x);
            y0 = y0.min(p.y);
            x1 = x1.max(p.x);
            y1 = y1.max(p.y);
        }
        // About one node a cell on a site that fills its bounds.
        #[expect(clippy::cast_precision_loss, reason = "a node count is far below 2^52")]
        let count = nodes.len() as f64;
        let area = (x1 - x0).max(1.0) * (y1 - y0).max(1.0);
        let cell = (area / count).sqrt().max(0.5);
        let cols = Self::span(x1 - x0, cell);
        let rows = Self::span(y1 - y0, cell);
        let mut grid = Self {
            nodes,
            origin: (x0, y0),
            cell,
            cols,
            rows,
            cells: vec![Vec::new(); cols * rows],
            scan_only: false,
        };
        for i in 0..grid.nodes.len() {
            let p = &grid.nodes[i].1;
            let (c, r) = grid.cell_of(p.x, p.y);
            grid.cells[r * cols + c].push(i);
        }
        grid
    }

    /// The id of the node nearest `(x, y)`; `None` only when there are none.
    #[must_use]
    pub fn nearest(&self, x: f64, y: f64) -> Option<&str> {
        let probe = Pose::new(x, y, 0.0);
        let inside = !self.scan_only
            && x.is_finite()
            && y.is_finite()
            && x >= self.origin.0
            && y >= self.origin.1
            && x <= self.origin.0 + self.cell * Self::f(self.cols)
            && y <= self.origin.1 + self.cell * Self::f(self.rows);
        let best = if inside {
            self.nearest_in_grid(&probe)
        } else {
            self.nearest_by_scan(&probe)
        };
        best.map(|i| self.nodes[i].0.as_str())
    }

    /// Reads the cells in rings about `probe`'s cell, nearest ring first, and
    /// stops once no node of a ring further out can be as near as the best
    /// found: a cell `k` rings out lies `k - 1` whole cells past `probe`'s.
    fn nearest_in_grid(&self, probe: &Pose) -> Option<usize> {
        let (pc, pr) = self.cell_of(probe.x, probe.y);
        let mut best: Option<(f64, usize)> = None;
        let widest = self.cols.max(self.rows);
        for ring in 0..=widest {
            if let Some((distance, _)) = best
                && ring > 0
                && distance < Self::f(ring - 1) * self.cell
            {
                break;
            }
            for (c, r) in Self::ring(pc, pr, ring, self.cols, self.rows) {
                for &i in &self.cells[r * self.cols + c] {
                    best = Some(Self::nearer(best, self.nodes[i].1.distance_to(probe), i));
                }
            }
        }
        best.map(|(_, i)| i)
    }

    fn nearest_by_scan(&self, probe: &Pose) -> Option<usize> {
        let mut best = None;
        for (i, (_, p)) in self.nodes.iter().enumerate() {
            best = Some(Self::nearer(best, p.distance_to(probe), i));
        }
        best.map(|(_, i)| i)
    }

    /// `best`, or node `i` at `distance` if it is nearer, or as near and
    /// earlier in the graph's order: the node a scan in that order keeps.
    fn nearer(best: Option<(f64, usize)>, distance: f64, i: usize) -> (f64, usize) {
        match best {
            Some((d, j)) if d.total_cmp(&distance).then(j.cmp(&i)).is_le() => (d, j),
            _ => (distance, i),
        }
    }

    /// The cells `ring` cells out from `(c, r)`, on the grid.
    fn ring(
        c: usize,
        r: usize,
        ring: usize,
        cols: usize,
        rows: usize,
    ) -> impl Iterator<Item = (usize, usize)> {
        let (c0, c1) = (c.saturating_sub(ring), (c + ring).min(cols - 1));
        let (r0, r1) = (r.saturating_sub(ring), (r + ring).min(rows - 1));
        (r0..=r1).flat_map(move |row| {
            (c0..=c1).filter_map(move |col| {
                let on_ring = col.abs_diff(c) == ring || row.abs_diff(r) == ring;
                on_ring.then_some((col, row))
            })
        })
    }

    /// The cell holding a point within the bounds.
    fn cell_of(&self, x: f64, y: f64) -> (usize, usize) {
        (
            Self::index((x - self.origin.0) / self.cell, self.cols),
            Self::index((y - self.origin.1) / self.cell, self.rows),
        )
    }

    /// The cells across `length` m, at least one.
    fn span(length: f64, cell: f64) -> usize {
        Self::index(length / cell, usize::MAX - 1) + 1
    }

    /// `at` cells in, as an index below `count`.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "floored, non-negative and clamped below count first"
    )]
    fn index(at: f64, count: usize) -> usize {
        (at.floor().max(0.0) as usize).min(count - 1)
    }

    #[expect(clippy::cast_precision_loss, reason = "a cell count is far below 2^52")]
    fn f(n: usize) -> f64 {
        n as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_world::{RouteLink, RouteNode};
    use proptest::prelude::*;

    fn graph_of(points: &[(f64, f64)]) -> RouteGraph {
        let nodes: Vec<RouteNode> = points
            .iter()
            .enumerate()
            .map(|(i, (x, y))| {
                serde_json::from_value(serde_json::json!({
                    "id": format!("n{i}"),
                    "position": { "x": x, "y": y, "theta": 0.0 },
                }))
                .expect("a node")
            })
            .collect();
        RouteGraph::from_nodes_and_links(nodes, &Vec::<RouteLink>::new())
    }

    fn scanned(graph: &RouteGraph, x: f64, y: f64) -> Option<String> {
        graph.nearest_node(x, y).map(|n| n.id.clone())
    }

    /// The grid answers as a scan of every node, ties included: nodes on one
    /// spot, and points as far from two nodes as from each.
    #[test]
    fn nodes_on_one_spot_and_points_between_two_answer_as_a_scan() {
        let graph = graph_of(&[(0.0, 0.0), (0.0, 0.0), (4.0, 0.0), (4.0, 0.0), (8.0, 3.0)]);
        let grid = NodeGrid::of(&graph);
        for (x, y) in [(0.0, 0.0), (2.0, 0.0), (4.0, 0.0), (6.0, 1.5), (8.0, 3.0)] {
            assert_eq!(
                grid.nearest(x, y).map(str::to_owned),
                scanned(&graph, x, y),
                "({x}, {y})"
            );
        }
    }

    /// Off the nodes' bounds, at no finite point, on a single node and on none,
    /// the grid answers as a scan does.
    #[test]
    fn far_off_odd_and_small_graphs_answer_as_a_scan() {
        let graph = graph_of(&[(0.0, 0.0), (10.0, 5.0), (3.0, 9.0)]);
        let grid = NodeGrid::of(&graph);
        for (x, y) in [
            (-50.0, 2.0),
            (500.0, 500.0),
            (f64::NAN, 1.0),
            (1.0, f64::INFINITY),
        ] {
            assert_eq!(
                grid.nearest(x, y).map(str::to_owned),
                scanned(&graph, x, y),
                "({x}, {y})"
            );
        }
        let one = graph_of(&[(7.0, 7.0)]);
        assert_eq!(NodeGrid::of(&one).nearest(0.0, 0.0), Some("n0"));
        let line = graph_of(&[(0.0, 0.0), (0.0, 30.0), (0.0, 60.0)]);
        assert_eq!(
            NodeGrid::of(&line).nearest(0.4, 44.0).map(str::to_owned),
            scanned(&line, 0.4, 44.0)
        );
        assert_eq!(NodeGrid::of(&graph_of(&[])).nearest(0.0, 0.0), None);
    }

    proptest! {
        /// On any scatter of nodes, sparse or crowded, the grid finds the node
        /// a scan of every node finds, for points on and between them.
        #[test]
        fn the_grid_finds_the_node_a_scan_finds(
            points in prop::collection::vec((0.0f64..300.0, 0.0f64..180.0), 1..400),
            snapped in prop::collection::vec((0.0f64..300.0, 0.0f64..180.0), 0..40),
            probes in prop::collection::vec((-5.0f64..305.0, -5.0f64..185.0), 1..60),
        ) {
            // Snapped to a 4 m grid: many nodes at one spot and many ties.
            let mut all = points;
            all.extend(snapped.iter().map(|(x, y)| ((x / 4.0).round() * 4.0, (y / 4.0).round() * 4.0)));
            let graph = graph_of(&all);
            let grid = NodeGrid::of(&graph);
            for (x, y) in probes.iter().copied().chain(all.iter().copied()) {
                prop_assert_eq!(grid.nearest(x, y).map(str::to_owned), scanned(&graph, x, y));
            }
        }
    }
}
