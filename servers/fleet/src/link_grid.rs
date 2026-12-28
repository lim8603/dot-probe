//! A grid over a route graph's links, to tell whether a point lies within a
//! distance of any link, and which links pass about it, by reading the few cells
//! around it rather than every link.
//!
//! The fleet judges each localized robot's distance from the network every tick,
//! and reads the links a robot stands by where it cannot place it along a route.
//! A robot halfway along a link is farther than the tolerance from either of its
//! nodes, and reading every link for each such robot grows with the robots times
//! the links: tens of milliseconds a tick on a site of a few thousand links and a
//! few hundred robots.
//!
//! It answers "within `reach`" as [`LinkShape::distance_to`] over every link
//! does: the same shapes, the same distance, kept beside the graph it was built
//! from, which must not change after. The links about a point are a few more
//! than those within reach of it, never fewer, for the caller to measure. A point
//! or reach that is not finite, or a graph whose shapes are not, is answered by
//! reading every link.

use probe_world::{LinkShape, RouteGraph};

/// How much wider than asked the links about a point are listed from, m.
const EDGE_SLACK_M: f64 = 1e-6;

/// The grid: each cell lists the links whose shape passes near it.
#[derive(Debug, Clone, Default)]
pub struct LinkGrid {
    /// Every link's shape, in the graph's order of links.
    shapes: Vec<LinkShape>,
    /// Where each of `shapes` is among the graph's links: a link the graph has
    /// no shape for is not in `shapes`.
    link_of: Vec<usize>,
    /// The lower corner of the shapes' bounds, m.
    origin: (f64, f64),
    /// The side of a cell, m.
    cell: f64,
    cols: usize,
    rows: usize,
    /// The links in each cell, row by row, by their index in `shapes`: every
    /// cell a box about one of a shape's segments covers.
    cells: Vec<Vec<usize>>,
    /// No grid: a shape's point is not finite, or there are no links. Every
    /// question reads every link.
    scan_only: bool,
}

impl LinkGrid {
    /// The grid over `graph`'s link shapes.
    #[must_use]
    pub fn of(graph: &RouteGraph) -> Self {
        let (link_of, shapes): (Vec<usize>, Vec<LinkShape>) = graph
            .links()
            .iter()
            .enumerate()
            .filter_map(|(i, l)| Some((i, graph.shape(&l.from, &l.to)?.clone())))
            .unzip();
        let points = || shapes.iter().flat_map(|s| s.points.iter());
        let finite = points().all(|p| p[0].is_finite() && p[1].is_finite());
        if shapes.is_empty() || !finite {
            return Self {
                shapes,
                link_of,
                scan_only: true,
                ..Self::default()
            };
        }
        let (mut x0, mut y0) = (f64::INFINITY, f64::INFINITY);
        let (mut x1, mut y1) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
        for p in points() {
            x0 = x0.min(p[0]);
            y0 = y0.min(p[1]);
            x1 = x1.max(p[0]);
            y1 = y1.max(p[1]);
        }
        // About one link a cell on a site that fills its bounds.
        let area = (x1 - x0).max(1.0) * (y1 - y0).max(1.0);
        let cell = (area / Self::f(shapes.len())).sqrt().max(0.5);
        let cols = Self::span(x1 - x0, cell);
        let rows = Self::span(y1 - y0, cell);
        let mut grid = Self {
            shapes: Vec::new(),
            link_of,
            origin: (x0, y0),
            cell,
            cols,
            rows,
            cells: vec![Vec::new(); cols * rows],
            scan_only: false,
        };
        for (i, shape) in shapes.iter().enumerate() {
            for w in shape.points.windows(2) {
                let (c0, r0) = grid.cell_of(w[0][0].min(w[1][0]), w[0][1].min(w[1][1]));
                let (c1, r1) = grid.cell_of(w[0][0].max(w[1][0]), w[0][1].max(w[1][1]));
                for r in r0..=r1 {
                    for c in c0..=c1 {
                        let listed = &mut grid.cells[r * cols + c];
                        if listed.last() != Some(&i) {
                            listed.push(i);
                        }
                    }
                }
            }
        }
        grid.shapes = shapes;
        grid
    }

    /// Whether any link passes within `reach` m of `(x, y)`, as the least
    /// [`LinkShape::distance_to`] over every link is at most `reach`.
    #[must_use]
    pub fn any_within(&self, x: f64, y: f64, reach: f64) -> bool {
        if self.scan_only || !x.is_finite() || !y.is_finite() || !reach.is_finite() {
            return self.shapes.iter().any(|s| s.distance_to(x, y) <= reach);
        }
        self.cells_about(x, y, reach).is_some_and(|mut cells| {
            cells.any(|cell| {
                cell.iter()
                    .any(|&i| self.shapes[i].distance_to(x, y) <= reach)
            })
        })
    }

    /// The links that may pass within `reach` m of `(x, y)`, each by its place
    /// among the graph's links, in the graph's order: every link whose shape
    /// does, and others about it. `None` where the grid cannot tell and every
    /// link is to be read: a point or reach that is not finite, or no grid.
    #[must_use]
    pub fn near(&self, x: f64, y: f64, reach: f64) -> Option<Vec<usize>> {
        if self.scan_only || !x.is_finite() || !y.is_finite() || !reach.is_finite() {
            return None;
        }
        // The square is taken a little wide: the caller measures each link its
        // own way, and a link it finds on the reach must not be lost to rounding
        // at a cell's edge.
        let mut near: Vec<usize> = self
            .cells_about(x, y, reach + EDGE_SLACK_M)
            .into_iter()
            .flatten()
            .flat_map(|cell| cell.iter().map(|&i| self.link_of[i]))
            .collect();
        near.sort_unstable();
        near.dedup();
        Some(near)
    }

    /// The cells the square of half-side `reach` about `(x, y)` covers, each as
    /// the links it lists; `None` for a square clear of the bounds, which meets
    /// no link. A link within `reach` has a point in the square, and the cell
    /// that point is in lists it.
    fn cells_about(&self, x: f64, y: f64, reach: f64) -> Option<impl Iterator<Item = &[usize]>> {
        let (ex, ey) = (
            self.origin.0 + self.cell * Self::f(self.cols),
            self.origin.1 + self.cell * Self::f(self.rows),
        );
        if x + reach < self.origin.0
            || y + reach < self.origin.1
            || x - reach > ex
            || y - reach > ey
        {
            return None;
        }
        let (c0, r0) = self.cell_of(x - reach, y - reach);
        let (c1, r1) = self.cell_of(x + reach, y + reach);
        Some(
            (r0..=r1).flat_map(move |r| {
                (c0..=c1).map(move |c| self.cells[r * self.cols + c].as_slice())
            }),
        )
    }

    /// The cell holding a point, clamped onto the grid.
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

    #[expect(clippy::cast_precision_loss, reason = "a count far below 2^52")]
    fn f(n: usize) -> f64 {
        n as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drive_shadow::{links_by, links_by_near};
    use probe_world::{RouteLink, RouteNode};
    use proptest::prelude::*;

    fn graph_of(points: &[(f64, f64)], links: &[(usize, usize)]) -> RouteGraph {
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
        let links: Vec<RouteLink> = links
            .iter()
            .map(|(a, b)| {
                serde_json::from_value(serde_json::json!({
                    "id": format!("l{a}-{b}"),
                    "from": format!("n{a}"),
                    "to": format!("n{b}"),
                }))
                .expect("a link")
            })
            .collect();
        RouteGraph::from_nodes_and_links(nodes, &links)
    }

    /// What reading every link answers: the least distance to a link's shape.
    fn scanned(graph: &RouteGraph, x: f64, y: f64, reach: f64) -> bool {
        graph
            .links()
            .iter()
            .filter_map(|l| graph.shape(&l.from, &l.to))
            .any(|s| s.distance_to(x, y) <= reach)
    }

    /// Halfway along a long link, far from both its nodes, the point is on the
    /// link; a step aside past the reach, it is not.
    #[test]
    fn a_point_halfway_along_a_long_link_is_within_reach_of_it() {
        let graph = graph_of(&[(0.0, 0.0), (60.0, 0.0), (60.0, 40.0)], &[(0, 1), (1, 2)]);
        let grid = LinkGrid::of(&graph);
        assert!(grid.any_within(30.0, 0.3, 0.5));
        assert!(
            grid.any_within(30.0, 0.5, 0.5),
            "on the reach counts as within"
        );
        assert!(!grid.any_within(30.0, 0.6, 0.5));
        assert!(grid.any_within(60.4, 20.0, 0.5));
        assert!(!grid.any_within(30.0, 20.0, 0.5));
    }

    /// Off the bounds, at no finite point, and on a graph with no links, the grid
    /// answers as reading every link does.
    #[test]
    fn far_off_odd_and_linkless_graphs_answer_as_a_scan() {
        let graph = graph_of(&[(0.0, 0.0), (10.0, 5.0), (3.0, 9.0)], &[(0, 1), (1, 2)]);
        let grid = LinkGrid::of(&graph);
        for (x, y, reach) in [
            (-50.0, 2.0, 0.5),
            (-0.4, 0.0, 0.5),
            (500.0, 500.0, 1000.0),
            (f64::NAN, 1.0, 0.5),
            (1.0, f64::INFINITY, 0.5),
            (5.0, 2.5, f64::INFINITY),
        ] {
            assert_eq!(
                grid.any_within(x, y, reach),
                scanned(&graph, x, y, reach),
                "({x}, {y}) reach {reach}"
            );
            assert_eq!(
                links_by_near(&graph, &grid, x, y, reach),
                links_by(&graph, x, y, reach),
                "({x}, {y}) reach {reach}"
            );
        }
        let none = graph_of(&[(0.0, 0.0), (5.0, 5.0)], &[]);
        assert!(!LinkGrid::of(&none).any_within(0.0, 0.0, 10.0));
    }

    proptest! {
        /// On any scatter of nodes and links, short or long, the grid answers as
        /// reading every link does, for points on, near and away from them.
        #[test]
        fn the_grid_answers_as_a_scan_of_every_link(
            points in prop::collection::vec((0.0f64..300.0, 0.0f64..180.0), 2..120),
            pairs in prop::collection::vec((0usize..120, 0usize..120), 1..200),
            probes in prop::collection::vec((-5.0f64..305.0, -5.0f64..185.0), 1..60),
            reach in 0.0f64..6.0,
        ) {
            let n = points.len();
            let links: Vec<(usize, usize)> = pairs
                .into_iter()
                .map(|(a, b)| (a % n, b % n))
                .filter(|(a, b)| a != b)
                .collect();
            let graph = graph_of(&points, &links);
            let grid = LinkGrid::of(&graph);
            let mids = links.iter().map(|&(a, b)| {
                (f64::midpoint(points[a].0, points[b].0), f64::midpoint(points[a].1, points[b].1) + reach)
            });
            for (x, y) in probes.iter().copied().chain(points.iter().copied()).chain(mids) {
                prop_assert_eq!(grid.any_within(x, y, reach), scanned(&graph, x, y, reach), "({}, {}) reach {}", x, y, reach);
            }
        }

        /// On any such scatter, the links a point stands by read off the grid are
        /// those a pass over every link reads, as far off and along, in its order.
        #[test]
        fn the_links_by_a_point_are_those_a_scan_reads(
            points in prop::collection::vec((0.0f64..300.0, 0.0f64..180.0), 2..120),
            pairs in prop::collection::vec((0usize..120, 0usize..120), 1..200),
            probes in prop::collection::vec((-5.0f64..305.0, -5.0f64..185.0), 1..60),
            reach in 0.0f64..6.0,
        ) {
            let n = points.len();
            let links: Vec<(usize, usize)> = pairs
                .into_iter()
                .map(|(a, b)| (a % n, b % n))
                .filter(|(a, b)| a != b)
                .collect();
            let graph = graph_of(&points, &links);
            let grid = LinkGrid::of(&graph);
            let mids = links.iter().map(|&(a, b)| {
                (f64::midpoint(points[a].0, points[b].0), f64::midpoint(points[a].1, points[b].1) + reach)
            });
            for (x, y) in probes.iter().copied().chain(points.iter().copied()).chain(mids) {
                prop_assert_eq!(links_by_near(&graph, &grid, x, y, reach), links_by(&graph, x, y, reach), "({}, {}) reach {}", x, y, reach);
            }
        }
    }
}
