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

/// A rectangle turned about its centre: `half_length` along `heading` (radians,
/// counter-clockwise from +x), `half_width` across it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OrientedRect {
    pub cx: f64,
    pub cy: f64,
    pub heading: f64,
    pub half_length: f64,
    pub half_width: f64,
}

impl OrientedRect {
    /// The rectangle that spans `x0..=x1` ahead and `y0..=y1` to the left in the
    /// frame of a body at `(x, y)` heading `heading`.
    #[must_use]
    pub fn in_frame(x: f64, y: f64, heading: f64, x0: f64, x1: f64, y0: f64, y1: f64) -> Self {
        let (sin, cos) = heading.sin_cos();
        let (lx, ly) = (0.5 * (x0 + x1), 0.5 * (y0 + y1));
        Self {
            cx: x + lx * cos - ly * sin,
            cy: y + lx * sin + ly * cos,
            heading,
            half_length: 0.5 * (x1 - x0).abs(),
            half_width: 0.5 * (y1 - y0).abs(),
        }
    }

    /// Its corners, counter-clockwise.
    #[must_use]
    pub fn corners(&self) -> [(f64, f64); 4] {
        let (sin, cos) = self.heading.sin_cos();
        let (ax, ay) = (self.half_length * cos, self.half_length * sin);
        let (bx, by) = (-self.half_width * sin, self.half_width * cos);
        [
            (self.cx + ax - bx, self.cy + ay - by),
            (self.cx + ax + bx, self.cy + ay + by),
            (self.cx - ax + bx, self.cy - ay + by),
            (self.cx - ax - bx, self.cy - ay - by),
        ]
    }

    /// Whether the two share any point, edges that only touch included: no axis
    /// of either separates them.
    #[must_use]
    pub fn overlaps(&self, other: &Self) -> bool {
        let (a, b) = (self.corners(), other.corners());
        [self.heading, other.heading]
            .into_iter()
            .flat_map(|h| {
                let (sin, cos) = h.sin_cos();
                [(cos, sin), (-sin, cos)]
            })
            .all(|axis| {
                let span = |pts: &[(f64, f64); 4]| {
                    pts.iter()
                        .map(|p| p.0 * axis.0 + p.1 * axis.1)
                        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), d| {
                            (lo.min(d), hi.max(d))
                        })
                };
                let ((a_lo, a_hi), (b_lo, b_hi)) = (span(&a), span(&b));
                a_lo <= b_hi && b_lo <= a_hi
            })
    }

    /// How far `(x, y)` lies from it, m; 0 on or inside it.
    #[must_use]
    pub fn distance_to(&self, x: f64, y: f64) -> f64 {
        let (sin, cos) = self.heading.sin_cos();
        let (dx, dy) = (x - self.cx, y - self.cy);
        let along = dx.mul_add(cos, dy * sin).abs() - self.half_length;
        let across = (-dx).mul_add(sin, dy * cos).abs() - self.half_width;
        along.max(0.0).hypot(across.max(0.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOL: f64 = 1e-8;

    #[test]
    fn a_point_is_as_far_from_a_turned_rectangle_as_from_its_nearest_edge_or_corner() {
        // 2 m long, 1 m wide, turned to face +y: it spans x -0.5..0.5 and y -1..1.
        let rect =
            OrientedRect::in_frame(0.0, 0.0, std::f64::consts::FRAC_PI_2, -1.0, 1.0, -0.5, 0.5);
        assert!(rect.distance_to(0.2, 0.9).abs() < TOL, "inside");
        assert!(
            (rect.distance_to(1.5, 0.0) - 1.0).abs() < TOL,
            "off its long side"
        );
        assert!(
            (rect.distance_to(0.0, 3.0) - 2.0).abs() < TOL,
            "off its end"
        );
        assert!(
            (rect.distance_to(3.5, 5.0) - 5.0).abs() < TOL,
            "off a corner: 3 and 4 from it"
        );
    }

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

    fn square(cx: f64, cy: f64, heading: f64) -> OrientedRect {
        OrientedRect {
            cx,
            cy,
            heading,
            half_length: 1.0,
            half_width: 1.0,
        }
    }

    #[test]
    fn rectangles_overlap_only_where_no_axis_parts_them() {
        let a = square(0.0, 0.0, 0.0);
        assert!(a.overlaps(&square(1.5, 0.5, 0.0)));
        assert!(a.overlaps(&square(2.0, 0.0, 0.0)), "touching edges");
        assert!(!a.overlaps(&square(2.01, 0.0, 0.0)));
        // A square turned 45° reaches √2 toward the other: a corner box test
        // would call both of these overlapping.
        let quarter = std::f64::consts::FRAC_PI_4;
        assert!(a.overlaps(&square(2.3, 0.0, quarter)));
        assert!(!a.overlaps(&square(2.5, 0.0, quarter)));
        assert!(
            !a.overlaps(&square(2.2, 2.2, quarter)),
            "parted on its own axis"
        );
    }

    #[test]
    fn a_rectangle_in_a_body_frame_turns_with_the_body() {
        let half_pi = std::f64::consts::FRAC_PI_2;
        let ahead = OrientedRect::in_frame(10.0, 0.0, half_pi, 1.0, 2.0, -0.5, 0.5);
        assert!((ahead.cx - 10.0).abs() < TOL);
        assert!((ahead.cy - 1.5).abs() < TOL);
        assert!((ahead.half_length - 0.5).abs() < TOL);
        assert!((ahead.half_width - 0.5).abs() < TOL);
        let left = OrientedRect::in_frame(0.0, 0.0, 0.0, -1.0, 1.0, 1.0, 3.0);
        assert!((left.cy - 2.0).abs() < TOL);
        assert!(left.corners().iter().all(|c| c.1 >= 1.0 - TOL));
    }
}
