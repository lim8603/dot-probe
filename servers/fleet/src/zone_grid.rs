//! A grid over the zones traffic arbitrates, to tell which of them hold a point by
//! reading the few zones whose box covers it rather than every zone.
//!
//! The fleet reads the zones each robot stands in every tick, for traffic and for
//! the console frame. Reading every zone for each robot grows with the robots times
//! the zones: on a site of a few hundred robots and over a hundred zones it is
//! tens of thousands of polygon tests a tick, each read more than once.
//!
//! It answers as [`Polygon::contains_point`] over every zone does, in the zones'
//! order. A zone holds a point only within the box around its vertices: the ray
//! a point casts crosses no edge of a zone it lies past, and crosses each of them
//! where it lies before them, an even count. The box is taken wider by a margin
//! that outgrows the rounding of where the ray meets an edge. A point that is not
//! finite, or a zone whose vertices are not finite or that has none, is answered
//! by reading every zone.
//!
//! It also lists the zones a stretch of a route may meet, by the box around the
//! stretch: a route is read link by link against the zones each tick, and nearly
//! every link lies far from nearly every zone.

use probe_world::Polygon;

/// The least a box is taken wider than its vertices on every side, m.
const BOX_SLACK_M: f64 = 1e-6;

/// How much wider a box is taken for each metre its corners lie from the origin,
/// so the margin outgrows rounding on far-off coordinates as well.
const BOX_SLACK_PER_M: f64 = 1e-9;

/// A box about a zone: its lower and upper corners, m.
#[derive(Debug, Clone, Copy)]
struct Bounds {
    min: [f64; 2],
    max: [f64; 2],
}

impl Bounds {
    fn holds(&self, x: f64, y: f64) -> bool {
        x >= self.min[0] && x <= self.max[0] && y >= self.min[1] && y <= self.max[1]
    }

    /// Whether the box from `lo` to `hi` overlaps this one.
    fn overlaps(&self, lo: [f64; 2], hi: [f64; 2]) -> bool {
        lo[0] <= self.max[0] && hi[0] >= self.min[0] && lo[1] <= self.max[1] && hi[1] >= self.min[1]
    }
}

/// The grid: each cell lists the zones whose box covers it.
#[derive(Debug, Clone, Default)]
pub struct ZoneGrid {
    /// Each zone's box, in the order the zones were given.
    boxes: Vec<Bounds>,
    /// The lower corner of the boxes' bounds, m.
    origin: (f64, f64),
    /// The side of a cell, m.
    cell: f64,
    cols: usize,
    rows: usize,
    /// The zones whose box covers each cell, row by row, by their place among
    /// the zones and in that order.
    cells: Vec<Vec<usize>>,
    /// No grid: a zone's vertices are not finite, or it has none, or there are
    /// no zones. Every question reads every zone.
    scan_only: bool,
}

impl ZoneGrid {
    /// The grid over `polygons`, the zones in the order they are read in.
    #[must_use]
    pub fn of<'a>(polygons: impl IntoIterator<Item = &'a Polygon>) -> Self {
        let mut boxes = Vec::new();
        for polygon in polygons {
            let finite = polygon
                .vertices
                .iter()
                .all(|v| v[0].is_finite() && v[1].is_finite());
            if polygon.vertices.is_empty() || !finite {
                return Self {
                    scan_only: true,
                    ..Self::default()
                };
            }
            let (mut min, mut max) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
            for v in &polygon.vertices {
                min = [min[0].min(v[0]), min[1].min(v[1])];
                max = [max[0].max(v[0]), max[1].max(v[1])];
            }
            let far = [min[0], min[1], max[0], max[1]]
                .into_iter()
                .fold(0.0_f64, |m, c| m.max(c.abs()));
            let slack = BOX_SLACK_M + BOX_SLACK_PER_M * far;
            boxes.push(Bounds {
                min: [min[0] - slack, min[1] - slack],
                max: [max[0] + slack, max[1] + slack],
            });
        }
        if boxes.is_empty() {
            return Self {
                scan_only: true,
                ..Self::default()
            };
        }
        let (mut x0, mut y0) = (f64::INFINITY, f64::INFINITY);
        let (mut x1, mut y1) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
        for b in &boxes {
            x0 = x0.min(b.min[0]);
            y0 = y0.min(b.min[1]);
            x1 = x1.max(b.max[0]);
            y1 = y1.max(b.max[1]);
        }
        // About one zone a cell on a site whose zones fill its bounds.
        let area = (x1 - x0).max(1.0) * (y1 - y0).max(1.0);
        let cell = (area / Self::f(boxes.len())).sqrt().max(0.5);
        let cols = Self::span(x1 - x0, cell);
        let rows = Self::span(y1 - y0, cell);
        let mut grid = Self {
            boxes: Vec::new(),
            origin: (x0, y0),
            cell,
            cols,
            rows,
            cells: vec![Vec::new(); cols * rows],
            scan_only: false,
        };
        for (i, b) in boxes.iter().enumerate() {
            let (c0, r0) = grid.cell_of(b.min[0], b.min[1]);
            let (c1, r1) = grid.cell_of(b.max[0], b.max[1]);
            for r in r0..=r1 {
                for c in c0..=c1 {
                    grid.cells[r * cols + c].push(i);
                }
            }
        }
        grid.boxes = boxes;
        grid
    }

    /// The zones that may hold `(x, y)`, by their place among the zones and in
    /// that order: every zone that does, and others whose box holds the point,
    /// for the caller to test. `None` where the grid cannot tell and every zone
    /// is to be read: a point that is not finite, or no grid.
    #[must_use]
    pub fn about(&self, x: f64, y: f64) -> Option<impl Iterator<Item = usize> + '_> {
        if self.scan_only || !x.is_finite() || !y.is_finite() {
            return None;
        }
        let (c, r) = self.cell_of(x, y);
        Some(
            self.cells[r * self.cols + c]
                .iter()
                .copied()
                .filter(move |&i| self.boxes[i].holds(x, y)),
        )
    }

    /// The zones a path may meet whose points lie in the box from `lo` to
    /// `hi`, by their place among the zones and in that order: every zone
    /// whose box overlaps that one, for the caller to test. `None` where the
    /// grid cannot tell and every zone is to be read: a corner that is not
    /// finite, or no grid.
    #[must_use]
    pub fn across(&self, lo: [f64; 2], hi: [f64; 2]) -> Option<Vec<usize>> {
        let finite = [lo[0], lo[1], hi[0], hi[1]].iter().all(|c| c.is_finite());
        if self.scan_only || !finite {
            return None;
        }
        let (c0, r0) = self.cell_of(lo[0], lo[1]);
        let (c1, r1) = self.cell_of(hi[0], hi[1]);
        let mut places = Vec::new();
        for r in r0..=r1 {
            for c in c0..=c1 {
                places.extend(
                    self.cells[r * self.cols + c]
                        .iter()
                        .copied()
                        .filter(|&i| self.boxes[i].overlaps(lo, hi)),
                );
            }
        }
        // A zone over several of the cells is listed once, in the zones' order.
        places.sort_unstable();
        places.dedup();
        Some(places)
    }

    /// The cell holding a point, clamped onto the grid. A point off the grid
    /// lies outside every box, so the cell it is clamped to lists none that
    /// holds it.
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
    use proptest::prelude::*;

    use super::*;

    /// The zones holding `(x, y)`, read off the grid, by place.
    fn read(polygons: &[Polygon], grid: &ZoneGrid, x: f64, y: f64) -> Vec<usize> {
        match grid.about(x, y) {
            Some(places) => places
                .filter(|&i| polygons[i].contains_point(x, y))
                .collect(),
            None => scanned(polygons, x, y),
        }
    }

    /// The zones holding `(x, y)`, read zone by zone, by place.
    fn scanned(polygons: &[Polygon], x: f64, y: f64) -> Vec<usize> {
        (0..polygons.len())
            .filter(|&i| polygons[i].contains_point(x, y))
            .collect()
    }

    fn polygon(vertices: &[(f64, f64)]) -> Polygon {
        Polygon {
            vertices: vertices.iter().map(|&(x, y)| [x, y]).collect(),
        }
    }

    /// Where zones overlap, a point in both is held by both, in the zones'
    /// order, and on the edges and corners each zone holds as its own test says.
    #[test]
    fn overlapping_zones_hold_a_point_in_their_order() {
        let polygons = [
            polygon(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]),
            polygon(&[(5.0, 5.0), (15.0, 5.0), (15.0, 15.0), (5.0, 15.0)]),
            polygon(&[(8.0, -2.0), (9.0, 20.0), (6.0, 7.0)]),
        ];
        let grid = ZoneGrid::of(&polygons);
        assert_eq!(read(&polygons, &grid, 7.5, 7.5), vec![0, 1, 2]);
        for (x, y) in [
            (0.0, 0.0),
            (10.0, 10.0),
            (10.0, 5.0),
            (5.0, 10.0),
            (0.0, 5.0),
            (5.0, 0.0),
            (15.0, 15.0),
            (8.0, -2.0),
            (9.0, 20.0),
        ] {
            assert_eq!(
                read(&polygons, &grid, x, y),
                scanned(&polygons, x, y),
                "({x}, {y})"
            );
        }
    }

    /// Off the bounds, at no finite point, with a zone of no vertices or of
    /// vertices not finite, and with no zones, the grid answers as reading every
    /// zone does.
    #[test]
    fn far_off_odd_and_zoneless_sites_answer_as_a_scan() {
        let polygons = [
            polygon(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)]),
            polygon(&[(20.0, 0.0), (30.0, 5.0)]),
        ];
        let grid = ZoneGrid::of(&polygons);
        for (x, y) in [
            (-50.0, 2.0),
            (500.0, 500.0),
            (f64::NAN, 1.0),
            (1.0, f64::INFINITY),
            (f64::NEG_INFINITY, 5.0),
            (25.0, 2.5),
        ] {
            assert_eq!(
                read(&polygons, &grid, x, y),
                scanned(&polygons, x, y),
                "({x}, {y})"
            );
        }
        let odd = [
            polygon(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)]),
            polygon(&[(f64::NAN, 0.0), (5.0, 5.0), (0.0, 5.0), (2.0, 1.0)]),
        ];
        let odd_grid = ZoneGrid::of(&odd);
        assert!(
            odd_grid.about(1.0, 1.0).is_none(),
            "a zone not finite is read"
        );
        assert_eq!(read(&odd, &odd_grid, -3.0, 3.0), scanned(&odd, -3.0, 3.0));
        assert!(ZoneGrid::of(&[polygon(&[])]).about(0.0, 0.0).is_none());
        assert!(ZoneGrid::of(&[] as &[Polygon]).about(0.0, 0.0).is_none());
    }

    /// A site far from the origin answers as a scan on and about its edges.
    #[test]
    fn a_site_far_from_the_origin_answers_as_a_scan() {
        let at = 3.0e7;
        let polygons = [
            polygon(&[(at, at), (at + 7.3, at + 0.1), (at + 3.1, at + 9.7)]),
            polygon(&[
                (at + 2.0, at + 2.0),
                (at + 4.0, at + 2.0),
                (at + 4.0, at + 4.0),
                (at + 2.0, at + 4.0),
            ]),
        ];
        let grid = ZoneGrid::of(&polygons);
        for step in 0..=400 {
            let t = f64::from(step) / 400.0;
            for (x, y) in [
                (at + 7.3 * t, at + 0.1 * t),
                (at + 7.3 + (3.1 - 7.3) * t, at + 0.1 + (9.7 - 0.1) * t),
                (at + 2.0 + 2.0 * t, at + 4.0),
            ] {
                assert_eq!(
                    read(&polygons, &grid, x, y),
                    scanned(&polygons, x, y),
                    "({x}, {y})"
                );
            }
        }
    }

    /// The zones whose vertices' box overlaps the box from `lo` to `hi`, read
    /// zone by zone, by place.
    fn overlapping(polygons: &[Polygon], lo: [f64; 2], hi: [f64; 2]) -> Vec<usize> {
        (0..polygons.len())
            .filter(|&i| {
                let v = &polygons[i].vertices;
                let min = |k: usize| v.iter().map(|p| p[k]).fold(f64::INFINITY, f64::min);
                let max = |k: usize| v.iter().map(|p| p[k]).fold(f64::NEG_INFINITY, f64::max);
                lo[0] <= max(0) && hi[0] >= min(0) && lo[1] <= max(1) && hi[1] >= min(1)
            })
            .collect()
    }

    /// A box over several cells lists each zone it overlaps once, in the zones'
    /// order, one that only touches a zone's box among them; a box off the
    /// bounds lists none, and one with a corner not finite, or on no grid, is
    /// not answered.
    #[test]
    fn a_box_lists_the_zones_it_overlaps_once_in_their_order() {
        let square = |x: f64, y: f64, side: f64| {
            polygon(&[(x, y), (x + side, y), (x + side, y + side), (x, y + side)])
        };
        let polygons = [
            square(40.0, 40.0, 5.0),
            square(0.0, 0.0, 50.0),
            square(10.0, 10.0, 5.0),
            square(30.0, 0.0, 5.0),
        ];
        let grid = ZoneGrid::of(&polygons);
        assert_eq!(
            grid.across([-5.0, -5.0], [60.0, 60.0]),
            Some(vec![0, 1, 2, 3])
        );
        assert_eq!(grid.across([12.0, 12.0], [42.0, 42.0]), Some(vec![0, 1, 2]));
        assert_eq!(grid.across([35.0, 5.0], [36.0, 6.0]), Some(vec![1, 3]));
        assert_eq!(grid.across([-9.0, -9.0], [-1.0, -1.0]), Some(Vec::new()));
        assert_eq!(grid.across([f64::NAN, 0.0], [1.0, 1.0]), None);
        assert_eq!(grid.across([0.0, 0.0], [f64::INFINITY, 1.0]), None);
        assert_eq!(
            ZoneGrid::of(&[] as &[Polygon]).across([0.0, 0.0], [1.0, 1.0]),
            None
        );
    }

    proptest! {
        /// On any scatter of zones, the zones a box lists are in the zones'
        /// order, each once, with every zone whose vertices' box it overlaps
        /// among them: for boxes about the zones, thin as a link and wide.
        #[test]
        fn the_zones_a_box_lists_hold_every_zone_it_overlaps(
            zones in prop::collection::vec(
                ((0.0f64..300.0, 0.0f64..180.0), prop::collection::vec((-20.0f64..20.0, -20.0f64..20.0), 3..9)),
                1..80,
            ),
            boxes in prop::collection::vec(
                ((-30.0f64..330.0, -30.0f64..210.0), (0.0f64..60.0, 0.0f64..60.0)),
                1..60,
            ),
        ) {
            let polygons: Vec<Polygon> = zones
                .iter()
                .map(|((cx, cy), offsets)| Polygon {
                    vertices: offsets.iter().map(|(dx, dy)| [cx + dx, cy + dy]).collect(),
                })
                .collect();
            let grid = ZoneGrid::of(&polygons);
            let on_corners = polygons.iter().flat_map(|p| {
                p.vertices.iter().map(|v| ((v[0], v[1]), (0.0, 0.0)))
            });
            for ((x, y), (w, h)) in boxes.iter().copied().chain(on_corners) {
                let (lo, hi) = ([x, y], [x + w, y + h]);
                let listed = grid.across(lo, hi).expect("a grid");
                prop_assert!(listed.windows(2).all(|w| w[0] < w[1]), "in order, once: {:?}", listed);
                for i in overlapping(&polygons, lo, hi) {
                    prop_assert!(listed.contains(&i), "zone {} from {:?} to {:?}", i, lo, hi);
                }
            }
        }

        /// On any scatter of zones, small or large, convex or not, overlapping
        /// or apart, the zones holding a point read off the grid are those a
        /// pass over every zone reads, in its order: for points about them, on
        /// their corners and halfway along their edges.
        #[test]
        fn the_zones_holding_a_point_are_those_a_scan_reads(
            zones in prop::collection::vec(
                ((0.0f64..300.0, 0.0f64..180.0), prop::collection::vec((-20.0f64..20.0, -20.0f64..20.0), 3..9)),
                1..80,
            ),
            probes in prop::collection::vec((-30.0f64..330.0, -30.0f64..210.0), 1..80),
        ) {
            let polygons: Vec<Polygon> = zones
                .iter()
                .map(|((cx, cy), offsets)| Polygon {
                    vertices: offsets.iter().map(|(dx, dy)| [cx + dx, cy + dy]).collect(),
                })
                .collect();
            let grid = ZoneGrid::of(&polygons);
            let corners = polygons.iter().flat_map(|p| p.vertices.iter().map(|v| (v[0], v[1])));
            let halfway = polygons.iter().flat_map(|p| {
                let n = p.vertices.len();
                (0..n).map(move |i| {
                    let (a, b) = (p.vertices[i], p.vertices[(i + 1) % n]);
                    (f64::midpoint(a[0], b[0]), f64::midpoint(a[1], b[1]))
                })
            });
            for (x, y) in probes.iter().copied().chain(corners).chain(halfway) {
                prop_assert_eq!(read(&polygons, &grid, x, y), scanned(&polygons, x, y), "({}, {})", x, y);
            }
        }
    }
}
