//! Distance calculations between geometric primitives.

use crate::epsilon::SQUARED_LENGTH_EPSILON;
use crate::float;

/// Euclidean distance between two points.
#[must_use]
pub fn point_to_point(x1: f64, y1: f64, x2: f64, y2: f64) -> f64 {
    (float::powi(x2 - x1, 2) + float::powi(y2 - y1, 2)).sqrt()
}

/// Distance from point `(px, py)` to the line segment from
/// `(sx1, sy1)` to `(sx2, sy2)`.
///
/// Returns the unsigned (absolute) shortest distance.
#[must_use]
pub fn point_to_segment(px: f64, py: f64, sx1: f64, sy1: f64, sx2: f64, sy2: f64) -> f64 {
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
