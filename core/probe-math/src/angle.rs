//! Angle normalization and difference utilities.

use std::f64::consts::PI;

/// Normalize angle to [-π, π].
#[must_use]
pub fn normalize_angle(angle: f64) -> f64 {
    let mut a = angle % (2.0 * PI);
    if a > PI {
        a -= 2.0 * PI;
    } else if a < -PI {
        a += 2.0 * PI;
    }
    a
}

/// Normalize angle to [0, 2π].
#[must_use]
pub fn normalize_angle_positive(angle: f64) -> f64 {
    let mut a = angle % (2.0 * PI);
    if a < 0.0 {
        a += 2.0 * PI;
    }
    a
}

/// Shortest signed angle difference from `from` to `to`, in [-π, π].
#[must_use]
pub fn delta_theta(from: f64, to: f64) -> f64 {
    normalize_angle(to - from)
}

/// Bearing angle from point `(x1, y1)` to `(x2, y2)` in radians.
/// Returns angle in [-π, π] from the positive x-axis.
#[must_use]
pub fn bearing_angle(x1: f64, y1: f64, x2: f64, y2: f64) -> f64 {
    (y2 - y1).atan2(x2 - x1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};

    const TOL: f64 = 1e-12;

    #[test]
    fn normalize_within_range() {
        assert!((normalize_angle(0.5) - 0.5).abs() < TOL);
        assert!((normalize_angle(-0.5) - (-0.5)).abs() < TOL);
    }

    #[test]
    fn normalize_wraps_positive() {
        let a = normalize_angle(4.0);
        assert!(a > -PI && a <= PI);
        assert!((a - (4.0 - 2.0 * PI)).abs() < TOL);
    }

    #[test]
    fn normalize_wraps_negative() {
        let a = normalize_angle(-4.0);
        assert!(a > -PI && a <= PI);
        assert!((a - (-4.0 + 2.0 * PI)).abs() < TOL);
    }

    #[test]
    fn normalize_positive_range() {
        assert!((normalize_angle_positive(0.5) - 0.5).abs() < TOL);
        let a = normalize_angle_positive(-0.5);
        assert!((a - (2.0 * PI - 0.5)).abs() < TOL);
        assert!((0.0..2.0 * PI).contains(&a));
    }

    #[test]
    fn delta_theta_shortest() {
        assert!((delta_theta(0.0, FRAC_PI_2) - FRAC_PI_2).abs() < TOL);
        assert!((delta_theta(FRAC_PI_2, 0.0) - (-FRAC_PI_2)).abs() < TOL);
        // Wrapping: 170° → -170° should be +20°
        let d = delta_theta(170.0_f64.to_radians(), (-170.0_f64).to_radians());
        assert!((d - 20.0_f64.to_radians()).abs() < 1e-6);
    }

    #[test]
    fn bearing_basic() {
        assert!((bearing_angle(0.0, 0.0, 1.0, 0.0) - 0.0).abs() < TOL);
        assert!((bearing_angle(0.0, 0.0, 0.0, 1.0) - FRAC_PI_2).abs() < TOL);
        assert!((bearing_angle(0.0, 0.0, 1.0, 1.0) - FRAC_PI_4).abs() < TOL);
    }
}
