use probe_math::float;
use serde::{Deserialize, Serialize};

/// 2D/2.5D position with orientation.
///
/// `theta` is in radians. Callers should keep it in `[-π, π]`.
/// The constructor does not normalize; use external normalization if needed.
///
/// **Note:** `PartialEq` uses exact f64 comparison. For approximate
/// equality, use `distance_to()` with a tolerance instead of `==`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pose {
    pub x: f64,
    pub y: f64,
    /// Orientation in radians, [-π … π].
    pub theta: f64,
    /// Optional height (2.5D / multi-floor).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub z: Option<f64>,
    /// Optional map/floor identifier.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map_id: Option<String>,
}

impl Pose {
    #[must_use]
    pub fn new(x: f64, y: f64, theta: f64) -> Self {
        Self {
            x,
            y,
            theta,
            z: None,
            map_id: None,
        }
    }

    /// Euclidean distance to another pose (2D).
    #[must_use]
    pub fn distance_to(&self, other: &Self) -> f64 {
        (float::powi(self.x - other.x, 2) + float::powi(self.y - other.y, 2)).sqrt()
    }
}

/// 2D polygon represented as a sequence of vertices.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Polygon {
    /// Ordered vertices — first and last are implicitly connected.
    pub vertices: Vec<[f64; 2]>,
}

impl Polygon {
    #[must_use]
    pub fn new(vertices: Vec<[f64; 2]>) -> Self {
        debug_assert!(
            vertices.len() >= 3,
            "Polygon requires at least 3 vertices, got {}",
            vertices.len()
        );
        Self { vertices }
    }

    /// Check if polygon edges self-intersect (simple O(n²) check).
    #[must_use]
    pub fn is_self_intersecting(&self) -> bool {
        let n = self.vertices.len();
        if n < 4 {
            return false;
        }
        for i in 0..n {
            let a1 = self.vertices[i];
            let a2 = self.vertices[(i + 1) % n];
            // Check against non-adjacent edges only.
            for j in (i + 2)..n {
                if i == 0 && j == n - 1 {
                    continue; // Adjacent (wrapping).
                }
                let b1 = self.vertices[j];
                let b2 = self.vertices[(j + 1) % n];
                if segments_intersect(a1, a2, b1, b2) {
                    return true;
                }
            }
        }
        false
    }

    /// Check if a 2D point lies inside the polygon (ray-casting).
    ///
    /// Points exactly on the polygon boundary may return either `true` or
    /// `false` due to floating-point precision — this is inherent to the
    /// ray-casting algorithm.
    #[must_use]
    pub fn contains_point(&self, x: f64, y: f64) -> bool {
        let mut inside = false;
        let Some(&[mut xj, mut yj]) = self.vertices.last() else {
            return false;
        };
        for &[xi, yi] in &self.vertices {
            if ((yi > y) != (yj > y)) && (x < (xj - xi) * (y - yi) / (yj - yi) + xi) {
                inside = !inside;
            }
            (xj, yj) = (xi, yi);
        }
        inside
    }

    /// How far along the segment from `from` to `to` it first lies in the
    /// polygon, as a fraction of its length (0 at `from`, 1 at `to`); `None` when
    /// it never does.
    ///
    /// 0 when `from` is inside. Otherwise the nearest crossing or touch of an edge:
    /// a segment that only grazes a corner counts as entering, which is the
    /// cautious reading for a zone a robot must ask to enter.
    #[must_use]
    pub fn entry_along(&self, from: [f64; 2], to: [f64; 2]) -> Option<f64> {
        const EPS: f64 = 1e-12;
        if self.contains_point(from[0], from[1]) {
            return Some(0.0);
        }
        let dir = [to[0] - from[0], to[1] - from[1]];
        let len2 = float::mul_add(dir[0], dir[0], dir[1] * dir[1]);
        if len2 == 0.0 {
            return None;
        }
        let n = self.vertices.len();
        let mut first: Option<f64> = None;
        for i in 0..n {
            let v0 = self.vertices[i];
            let v1 = self.vertices[(i + 1) % n];
            let edge = [v1[0] - v0[0], v1[1] - v0[1]];
            let rel = [v0[0] - from[0], v0[1] - from[1]];
            let denom = float::mul_add(dir[0], edge[1], -(dir[1] * edge[0]));
            let along = if denom.abs() < EPS {
                // Parallel: only an edge on the segment's own line can touch it.
                if float::mul_add(rel[0], dir[1], -(rel[1] * dir[0])).abs() > EPS {
                    continue;
                }
                let t0 = float::mul_add(rel[0], dir[0], rel[1] * dir[1]) / len2;
                let t1 = float::mul_add(v1[0] - from[0], dir[0], (v1[1] - from[1]) * dir[1]) / len2;
                let (lo, hi) = (t0.min(t1), t0.max(t1));
                if hi < 0.0 || lo > 1.0 {
                    continue;
                }
                lo.max(0.0)
            } else {
                let along = float::mul_add(rel[0], edge[1], -(rel[1] * edge[0])) / denom;
                let on_edge = float::mul_add(rel[0], dir[1], -(rel[1] * dir[0])) / denom;
                if !(0.0..=1.0).contains(&along) || !(0.0..=1.0).contains(&on_edge) {
                    continue;
                }
                along
            };
            first = Some(first.map_or(along, |nearest| nearest.min(along)));
        }
        first
    }

    /// How far along the path through `points` it first lies in the polygon, in
    /// metres from the first point; `None` when it never does. Each piece is read
    /// as [`entry_along`](Self::entry_along) reads a segment, so a curved link's
    /// polyline enters where its curve does.
    #[must_use]
    pub fn entry_along_path(&self, points: &[[f64; 2]]) -> Option<f64> {
        let mut before = 0.0;
        for w in points.windows(2) {
            let length = float::hypot(w[1][0] - w[0][0], w[1][1] - w[0][1]);
            if let Some(t) = self.entry_along(w[0], w[1]) {
                return Some(float::mul_add(t, length, before));
            }
            before += length;
        }
        match points {
            [only] if self.contains_point(only[0], only[1]) => Some(0.0),
            _ => None,
        }
    }
}

/// Proper intersection test for two line segments (a1-a2) and (b1-b2).
///
/// Handles collinear cases (T-junctions, overlapping segments) that the
/// naive cross-product-only test misses.
fn segments_intersect(a1: [f64; 2], a2: [f64; 2], b1: [f64; 2], b2: [f64; 2]) -> bool {
    let d1 = cross(a1, a2, b1);
    let d2 = cross(a1, a2, b2);
    let d3 = cross(b1, b2, a1);
    let d4 = cross(b1, b2, a2);

    // General case: segments straddle each other.
    if ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0))
        && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0))
    {
        return true;
    }

    // Collinear cases: check if an endpoint lies on the other segment.
    if d1 == 0.0 && on_segment(a1, b1, a2) {
        return true;
    }
    if d2 == 0.0 && on_segment(a1, b2, a2) {
        return true;
    }
    if d3 == 0.0 && on_segment(b1, a1, b2) {
        return true;
    }
    if d4 == 0.0 && on_segment(b1, a2, b2) {
        return true;
    }

    false
}

/// Check if point `q` lies on segment `p-r` (given they are collinear).
fn on_segment(p: [f64; 2], q: [f64; 2], r: [f64; 2]) -> bool {
    q[0] <= p[0].max(r[0])
        && q[0] >= p[0].min(r[0])
        && q[1] <= p[1].max(r[1])
        && q[1] >= p[1].min(r[1])
}

fn cross(o: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
}

/// Zone taxonomy: the *operational purpose* axis (6 values), the axis an
/// operator actually picks when drawing a zone. Constraint semantics live in
/// `Zone::rules_ref`, not here. Serialized `snake_case` to match the overlay
/// contract (`ZONE_TAXONOMY` in the Solution overlay validation and in the
/// client's `overlayTypes`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZoneTaxonomy {
    /// Work zone.
    Work,
    /// Route (traffic) zone.
    Route,
    /// Restricted zone: only the work it holds goes in. A route crosses it only
    /// when it starts or ends inside, and no robot is left waiting in it.
    Restricted,
    /// Charging zone.
    Charge,
    /// Waiting zone.
    Wait,
    /// Safety zone: a traversal keep-out. No route crosses it and no move ends
    /// in it; a robot found inside may only leave.
    Safety,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pose_distance() {
        let a = Pose::new(0.0, 0.0, 0.0);
        let b = Pose::new(3.0, 4.0, 0.0);
        let d = a.distance_to(&b);
        assert!((d - 5.0).abs() < 1e-10);
    }

    #[test]
    fn polygon_contains_point() {
        // Unit square: (0,0), (1,0), (1,1), (0,1)
        let poly = Polygon::new(vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]);
        assert!(poly.contains_point(0.5, 0.5));
        assert!(!poly.contains_point(2.0, 2.0));
    }

    #[test]
    fn a_polygon_with_no_corners_contains_no_point() {
        let read = Polygon {
            vertices: Vec::new(),
        };
        assert!(!read.contains_point(0.0, 0.0));
    }

    /// A path enters where its first piece to meet the polygon does, in metres
    /// along the whole path: here two pieces of 5 m miss it and the third enters
    /// 1 m in; a path that never meets it, never.
    #[test]
    fn a_path_enters_where_its_first_piece_does() {
        let square = Polygon::new(vec![[4.0, 1.0], [6.0, 1.0], [6.0, 3.0], [4.0, 3.0]]);
        let path = [[0.0, 0.0], [3.0, 0.0], [3.0, 2.0], [7.0, 2.0]];
        assert!((square.entry_along_path(&path).unwrap() - 6.0).abs() < 1e-12);
        assert_eq!(square.entry_along_path(&[[0.0, 0.0], [9.0, 0.0]]), None);
        assert_eq!(square.entry_along_path(&[[5.0, 2.0]]), Some(0.0));
    }

    /// A segment through a square enters it where it crosses the near edge; one
    /// starting inside enters at once; one passing by, or stopping short, never.
    #[test]
    fn a_segment_enters_a_polygon_where_it_first_meets_it() {
        let square = Polygon::new(vec![[4.0, -5.0], [6.0, -5.0], [6.0, 5.0], [4.0, 5.0]]);
        let through = square.entry_along([0.0, 0.0], [10.0, 0.0]).unwrap();
        assert!((through - 0.4).abs() < 1e-9, "{through}");
        let back = square.entry_along([10.0, 0.0], [0.0, 0.0]).unwrap();
        assert!((back - 0.4).abs() < 1e-9, "{back}");
        assert_eq!(square.entry_along([5.0, 0.0], [10.0, 0.0]), Some(0.0));
        assert_eq!(square.entry_along([0.0, 6.0], [10.0, 6.0]), None);
        assert_eq!(square.entry_along([0.0, 0.0], [3.0, 0.0]), None);
        assert_eq!(square.entry_along([0.0, 0.0], [0.0, 0.0]), None);
        let along_edge = square.entry_along([0.0, 5.0], [10.0, 5.0]).unwrap();
        assert!(
            (along_edge - 0.4).abs() < 1e-9,
            "an edge on the line: {along_edge}"
        );
        let corner = square.entry_along([3.0, 6.0], [5.0, 4.0]).unwrap();
        assert!(corner > 0.0 && corner < 1.0);
    }

    #[test]
    fn polygon_not_self_intersecting() {
        let poly = Polygon::new(vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]);
        assert!(!poly.is_self_intersecting());
    }

    #[test]
    fn polygon_self_intersecting() {
        // Bowtie shape
        let poly = Polygon::new(vec![[0.0, 0.0], [1.0, 1.0], [1.0, 0.0], [0.0, 1.0]]);
        assert!(poly.is_self_intersecting());
    }
}
