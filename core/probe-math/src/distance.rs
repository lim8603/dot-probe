//! Distance calculations between geometric primitives.

use crate::epsilon::{LENGTH_EPSILON, SQUARED_LENGTH_EPSILON};

/// Euclidean distance between two points.
#[must_use]
pub fn point_to_point(x1: f64, y1: f64, x2: f64, y2: f64) -> f64 {
    ((x2 - x1).powi(2) + (y2 - y1).powi(2)).sqrt()
}

/// Perpendicular distance from point `(px, py)` to the infinite line
/// passing through `(lx1, ly1)` and `(lx2, ly2)`.
///
/// Returns the signed distance (positive = left of line direction).
#[must_use]
pub fn point_to_line(
    px: f64,
    py: f64,
    lx1: f64,
    ly1: f64,
    lx2: f64,
    ly2: f64,
) -> f64 {
    let dx = lx2 - lx1;
    let dy = ly2 - ly1;
    let len = (dx * dx + dy * dy).sqrt();
    if len < LENGTH_EPSILON {
        return point_to_point(px, py, lx1, ly1);
    }
    // Cross product of line direction × (point - line_start)
    (dx * (py - ly1) - dy * (px - lx1)) / len
}

/// Distance from point `(px, py)` to the line segment from
/// `(sx1, sy1)` to `(sx2, sy2)`.
///
/// Returns the unsigned (absolute) shortest distance.
#[must_use]
pub fn point_to_segment(
    px: f64,
    py: f64,
    sx1: f64,
    sy1: f64,
    sx2: f64,
    sy2: f64,
) -> f64 {
    let dx = sx2 - sx1;
    let dy = sy2 - sy1;
    let len_sq = dx * dx + dy * dy;

    if len_sq < SQUARED_LENGTH_EPSILON {
        return point_to_point(px, py, sx1, sy1);
    }

    // Project point onto segment, clamp to [0, 1]
    let t = ((px - sx1) * dx + (py - sy1) * dy) / len_sq;
    let t = t.clamp(0.0, 1.0);

    let proj_x = sx1 + t * dx;
    let proj_y = sy1 + t * dy;
    point_to_point(px, py, proj_x, proj_y)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOL: f64 = 1e-10;

    #[test]
    fn point_distance() {
        assert!((point_to_point(0.0, 0.0, 3.0, 4.0) - 5.0).abs() < TOL);
        assert!(point_to_point(1.0, 1.0, 1.0, 1.0).abs() < TOL);
    }

    #[test]
    fn perpendicular_to_line() {
        // Point (0, 1) to line y=0 (from (0,0) to (1,0))
        let d = point_to_line(0.0, 1.0, 0.0, 0.0, 1.0, 0.0);
        assert!((d - 1.0).abs() < TOL);
    }

    #[test]
    fn point_on_line() {
        let d = point_to_line(0.5, 0.0, 0.0, 0.0, 1.0, 0.0);
        assert!(d.abs() < TOL);
    }

    #[test]
    fn signed_distance() {
        // Point below the line should be negative
        let d = point_to_line(0.0, -1.0, 0.0, 0.0, 1.0, 0.0);
        assert!((d - (-1.0)).abs() < TOL);
    }

    #[test]
    fn segment_midpoint() {
        // Point directly above segment midpoint
        let d = point_to_segment(0.5, 1.0, 0.0, 0.0, 1.0, 0.0);
        assert!((d - 1.0).abs() < TOL);
    }

    #[test]
    fn segment_endpoint() {
        // Point beyond segment end → distance to nearest endpoint
        let d = point_to_segment(2.0, 0.0, 0.0, 0.0, 1.0, 0.0);
        assert!((d - 1.0).abs() < TOL);
    }

    #[test]
    fn segment_before_start() {
        let d = point_to_segment(-1.0, 0.0, 0.0, 0.0, 1.0, 0.0);
        assert!((d - 1.0).abs() < TOL);
    }
}
