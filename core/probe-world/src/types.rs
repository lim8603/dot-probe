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
        ((self.x - other.x).powi(2) + (self.y - other.y).powi(2)).sqrt()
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
        let n = self.vertices.len();
        let mut j = n - 1;
        for i in 0..n {
            let (xi, yi) = (self.vertices[i][0], self.vertices[i][1]);
            let (xj, yj) = (self.vertices[j][0], self.vertices[j][1]);
            if ((yi > y) != (yj > y)) && (x < (xj - xi) * (y - yi) / (yj - yi) + xi) {
                inside = !inside;
            }
            j = i;
        }
        inside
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

/// Zone taxonomy — the *operational purpose* axis (6 values), aligned with
/// the canonical model revised in #099 (`domain_model.md` §ZoneTaxonomy): the
/// axis an operator actually picks when drawing a zone. The former
/// constraint-kind axis (`Physical`/`Semantic`/`Traffic`/`Thermal`/`Custom`) is retired;
/// constraint semantics live in `Zone::rules_ref` instead. Serialized
/// `snake_case` to match the overlay contract
/// (`overlays::ZONE_TAXONOMY` / client `overlayTypes.ZONE_TAXONOMY`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZoneTaxonomy {
    /// 작업존.
    Work,
    /// 통행존.
    Route,
    /// 금지존.
    Restricted,
    /// 충전존.
    Charge,
    /// 대기존.
    Wait,
    /// 안전존 (traversal keepout).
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
