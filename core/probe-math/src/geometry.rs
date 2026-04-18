//! Geometric intersection and construction utilities.

use crate::epsilon::{SQUARED_LENGTH_EPSILON, ZERO_DENOMINATOR_EPSILON};

/// Intersection points of a circle `(cx, cy, r)` with the infinite line
/// through `(lx1, ly1)` and `(lx2, ly2)`.
///
/// Returns 0, 1, or 2 intersection points.
#[must_use]
pub fn circle_line_intersections(
    cx: f64,
    cy: f64,
    r: f64,
    lx1: f64,
    ly1: f64,
    lx2: f64,
    ly2: f64,
) -> Vec<(f64, f64)> {
    let dx = lx2 - lx1;
    let dy = ly2 - ly1;
    let fx = lx1 - cx;
    let fy = ly1 - cy;

    let a = dx * dx + dy * dy;
    let b = 2.0 * (fx * dx + fy * dy);
    let c = fx * fx + fy * fy - r * r;

    let disc = b * b - 4.0 * a * c;

    if disc < -ZERO_DENOMINATOR_EPSILON || a.abs() < SQUARED_LENGTH_EPSILON {
        return Vec::new();
    }

    let disc = disc.max(0.0).sqrt();
    let mut results = Vec::new();

    let t1 = (-b - disc) / (2.0 * a);
    results.push((lx1 + t1 * dx, ly1 + t1 * dy));

    if disc.abs() > ZERO_DENOMINATOR_EPSILON {
        let t2 = (-b + disc) / (2.0 * a);
        results.push((lx1 + t2 * dx, ly1 + t2 * dy));
    }

    results
}

/// Intersection points of two circles `(cx1, cy1, r1)` and `(cx2, cy2, r2)`.
///
/// Returns 0, 1, or 2 intersection points.
#[must_use]
pub fn circle_circle_intersections(
    cx1: f64,
    cy1: f64,
    r1: f64,
    cx2: f64,
    cy2: f64,
    r2: f64,
) -> Vec<(f64, f64)> {
    let dx = cx2 - cx1;
    let dy = cy2 - cy1;
    let d = (dx * dx + dy * dy).sqrt();

    // No intersection: too far apart or one inside the other
    if d > r1 + r2 + ZERO_DENOMINATOR_EPSILON
        || d < (r1 - r2).abs() - ZERO_DENOMINATOR_EPSILON
        || d < crate::epsilon::LENGTH_EPSILON
    {
        return Vec::new();
    }

    let a = (r1 * r1 - r2 * r2 + d * d) / (2.0 * d);
    let h_sq = r1 * r1 - a * a;

    if h_sq < -ZERO_DENOMINATOR_EPSILON {
        return Vec::new();
    }

    let h = h_sq.max(0.0).sqrt();
    let px = cx1 + a * dx / d;
    let py = cy1 + a * dy / d;

    if h < ZERO_DENOMINATOR_EPSILON {
        // Tangent — single intersection
        return vec![(px, py)];
    }

    let ox = h * dy / d;
    let oy = h * dx / d;

    vec![(px + ox, py - oy), (px - ox, py + oy)]
}

/// Circumscribed circle (circumcircle) through three points.
///
/// Returns `Some((cx, cy, radius))` or `None` if points are collinear.
#[must_use]
pub fn circumscribed_circle(
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
    x3: f64,
    y3: f64,
) -> Option<(f64, f64, f64)> {
    let ax = x2 - x1;
    let ay = y2 - y1;
    let bx = x3 - x1;
    let by = y3 - y1;

    let d = 2.0 * (ax * by - ay * bx);
    if d.abs() < ZERO_DENOMINATOR_EPSILON {
        return None; // Collinear
    }

    let ux = (by * (ax * ax + ay * ay) - ay * (bx * bx + by * by)) / d;
    let uy = (ax * (bx * bx + by * by) - bx * (ax * ax + ay * ay)) / d;

    let cx = x1 + ux;
    let cy = y1 + uy;
    let r = (ux * ux + uy * uy).sqrt();

    Some((cx, cy, r))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOL: f64 = 1e-8;

    #[test]
    fn circle_line_two_intersections() {
        // Unit circle at origin, horizontal line through y=0
        let pts = circle_line_intersections(0.0, 0.0, 1.0, -2.0, 0.0, 2.0, 0.0);
        assert_eq!(pts.len(), 2);
        // Should be (-1, 0) and (1, 0)
        let mut xs: Vec<f64> = pts.iter().map(|p| p.0).collect();
        xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert!((xs[0] - (-1.0)).abs() < TOL);
        assert!((xs[1] - 1.0).abs() < TOL);
    }

    #[test]
    fn circle_line_tangent() {
        // Unit circle at origin, horizontal line through y=1 (tangent)
        let pts = circle_line_intersections(0.0, 0.0, 1.0, -2.0, 1.0, 2.0, 1.0);
        assert_eq!(pts.len(), 1);
        assert!((pts[0].1 - 1.0).abs() < TOL);
    }

    #[test]
    fn circle_line_no_intersection() {
        let pts = circle_line_intersections(0.0, 0.0, 1.0, -2.0, 2.0, 2.0, 2.0);
        assert!(pts.is_empty());
    }

    #[test]
    fn circle_circle_two_points() {
        // Two unit circles offset by 1 along x
        let pts = circle_circle_intersections(0.0, 0.0, 1.0, 1.0, 0.0, 1.0);
        assert_eq!(pts.len(), 2);
        // Both points should be at x=0.5
        for p in &pts {
            assert!((p.0 - 0.5).abs() < TOL);
        }
    }

    #[test]
    fn circle_circle_no_intersection() {
        let pts = circle_circle_intersections(0.0, 0.0, 1.0, 5.0, 0.0, 1.0);
        assert!(pts.is_empty());
    }

    #[test]
    fn circumscribed_circle_equilateral() {
        // Equilateral triangle with vertices at (0,0), (1,0), (0.5, √3/2)
        let h = (3.0_f64).sqrt() / 2.0;
        let result = circumscribed_circle(0.0, 0.0, 1.0, 0.0, 0.5, h);
        assert!(result.is_some());
        let (cx, cy, r) = result.unwrap();
        // Center should be at (0.5, √3/6), radius = 1/√3
        assert!((cx - 0.5).abs() < TOL, "cx={cx}");
        assert!((cy - h / 3.0).abs() < TOL, "cy={cy}");
        let expected_r = 1.0 / (3.0_f64).sqrt();
        assert!((r - expected_r).abs() < TOL, "r={r}");
    }

    #[test]
    fn circumscribed_circle_collinear() {
        assert!(circumscribed_circle(0.0, 0.0, 1.0, 0.0, 2.0, 0.0).is_none());
    }
}
