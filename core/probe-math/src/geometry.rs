//! Oriented rectangles: distance to a point and overlap.

use crate::float;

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
        let (sin, cos) = float::sin_cos(heading);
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
        let (sin, cos) = float::sin_cos(self.heading);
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
                let (sin, cos) = float::sin_cos(h);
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
        let (sin, cos) = float::sin_cos(self.heading);
        let (dx, dy) = (x - self.cx, y - self.cy);
        let along = float::mul_add(dx, cos, dy * sin).abs() - self.half_length;
        let across = float::mul_add(-dx, sin, dy * cos).abs() - self.half_width;
        float::hypot(along.max(0.0), across.max(0.0))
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
