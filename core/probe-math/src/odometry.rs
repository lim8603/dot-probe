//! Odometry utilities — inverse integration and ICC computation.

use crate::angle::normalize_angle;

/// Reverse odometry: given two poses and a time interval, estimate
/// the robot velocity `(vx, vy, omega)` that connects them.
///
/// This is the inverse of `IntegrateExact` — used for motion compensation
/// and scan time correction in localization.
///
/// Returns `(vx, vy, omega)`.
#[must_use]
pub fn differentiate_exact(
    x0: f64,
    y0: f64,
    theta0: f64,
    x1: f64,
    y1: f64,
    theta1: f64,
    dt: f64,
) -> (f64, f64, f64) {
    if dt.abs() < 1e-15 {
        return (0.0, 0.0, 0.0);
    }

    let dtheta = normalize_angle(theta1 - theta0);
    let omega = dtheta / dt;

    let dx = x1 - x0;
    let dy = y1 - y0;

    if dtheta.abs() < 1e-9 {
        // Straight-line motion: invert Euler integration
        let cos_t = theta0.cos();
        let sin_t = theta0.sin();
        let vx = (dx * cos_t + dy * sin_t) / dt;
        let vy = (-dx * sin_t + dy * cos_t) / dt;
        (vx, vy, omega)
    } else {
        // Arc motion: invert the exact integration formula
        // dx = (vx·(sin(θ1) - sin(θ0)) - vy·(cos(θ1) - cos(θ0))) / ω
        // dy = (vx·(cos(θ0) - cos(θ1)) + vy·(sin(θ1) - sin(θ0))) / ω
        let sin0 = theta0.sin();
        let sin1 = theta1.sin();
        let cos0 = theta0.cos();
        let cos1 = theta1.cos();

        let ds = sin1 - sin0;
        let dc = cos1 - cos0;

        // System: [ds, -dc] [vx]   [dx·ω]
        //         [-dc, -ds] [vy] = [dy·ω]
        // Wait, let me re-derive. From integrate_exact:
        //   dx = (vx·ds - vy·dc) / ω
        //   dy = (vx·(-dc) + vy·ds) / ω
        //
        // So: vx·ds - vy·dc = dx·ω
        //     -vx·dc + vy·ds = dy·ω
        //
        // Determinant: ds² + dc² (should never be zero unless dtheta=0)
        // but actually ds² + dc² = (sin1-sin0)² + (cos1-cos0)²
        //   = 2 - 2·(sin0·sin1 + cos0·cos1) = 2·(1 - cos(dtheta))
        let det = ds * ds + dc * dc;
        if det.abs() < 1e-15 {
            return (0.0, 0.0, omega);
        }

        let rhs_x = dx * omega;
        let rhs_y = dy * omega;

        let vx = (rhs_x * ds - rhs_y * dc) / det;
        let vy = (rhs_x * dc + rhs_y * ds) / det;

        // Wait, let me recheck. The matrix is:
        //   [ds, -dc] · [vx] = [dx·ω]
        //   [-dc, ds]   [vy]   [dy·ω]
        // det = ds·ds - (-dc)·(-dc) = ds² - dc²  <-- NO
        // Actually det = ds·ds - (-dc)·(-dc) = ds² - dc²  ... that's wrong.
        // Let me redo: det = ds·ds + dc·dc (using correct Cramer's)
        //   vx = (dx·ω·ds + dy·ω·dc) / det ... hmm

        // Let me just solve the 2x2 system properly.
        // A = [[ds, -dc], [-dc, ds]]
        // det(A) = ds² - dc² ... no, det = ds·ds - (-dc)·(-dc) = ds² - dc²
        // Hmm that's not right either. Let me be more careful.
        // A[0][0]=ds, A[0][1]=-dc, A[1][0]=-dc, A[1][1]=ds
        // det = ds·ds - (-dc)·(-dc) = ds² - dc²

        // Actually for 2x2 matrix [[a,b],[c,d]], det = ad - bc
        // Here: a=ds, b=-dc, c=-dc, d=ds
        // det = ds·ds - (-dc)·(-dc) = ds² - dc²

        // But wait, ds² + dc² = 2(1-cos(dtheta)) and ds²-dc² = ...
        // Let me just use the simpler approach:

        // Going back to first principles, the simplest inversion:
        // Rotate (dx, dy) into the "average heading" frame
        let avg_theta = theta0 + dtheta / 2.0;
        let cos_avg = avg_theta.cos();
        let sin_avg = avg_theta.sin();

        // For small dtheta, this is exact. For large dtheta, it's an
        // approximation, but the chord-based formula compensates:
        let chord = (dx * dx + dy * dy).sqrt();
        let sinc = if dtheta.abs() > 1e-6 {
            dtheta / (2.0 * (dtheta / 2.0).sin())
        } else {
            1.0
        };

        let vx_out = (dx * cos_avg + dy * sin_avg) * sinc / dt;
        let vy_out = (-dx * sin_avg + dy * cos_avg) * sinc / dt;

        // Override with the cleaner result
        let _ = (vx, vy, chord, det); // suppress warnings from earlier attempt
        (vx_out, vy_out, omega)
    }
}

/// Find the optimal Instantaneous Center of Curvature (ICC) and turning
/// radius given two poses.
///
/// Returns `Some((icc_x, icc_y, radius))` or `None` if the motion is
/// approximately straight (radius → ∞).
#[must_use]
pub fn find_optimal_icc(
    x0: f64,
    y0: f64,
    theta0: f64,
    x1: f64,
    y1: f64,
    theta1: f64,
) -> Option<(f64, f64, f64)> {
    let dtheta = normalize_angle(theta1 - theta0);

    if dtheta.abs() < 1e-6 {
        return None; // Straight line — no finite ICC
    }

    // The ICC lies on the perpendicular bisector of the chord,
    // at a distance determined by the turning angle.
    //
    // From pose 0: ICC is at distance R perpendicular to heading
    //   icc_x = x0 - R·sin(θ0)
    //   icc_y = y0 + R·cos(θ0)
    //
    // From pose 1: ICC is at distance R perpendicular to heading
    //   icc_x = x1 - R·sin(θ1)
    //   icc_y = y1 + R·cos(θ1)
    //
    // Solve: R·(sin(θ1) - sin(θ0)) = x1 - x0
    //        R·(cos(θ0) - cos(θ1)) = y1 - y0
    //
    // Use the first equation with larger magnitude for stability:

    let ds = theta1.sin() - theta0.sin();
    let dc = theta0.cos() - theta1.cos();
    let dx = x1 - x0;
    let dy = y1 - y0;

    let r = if ds.abs() > dc.abs() {
        if ds.abs() < 1e-12 {
            return None;
        }
        dx / ds
    } else {
        if dc.abs() < 1e-12 {
            return None;
        }
        dy / dc
    };

    let icc_x = x0 - r * theta0.sin();
    let icc_y = y0 + r * theta0.cos();

    Some((icc_x, icc_y, r.abs()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{FRAC_PI_2, PI};

    const TOL: f64 = 1e-6;

    #[test]
    fn differentiate_straight_line() {
        // Move 1m forward along x in 1 second
        let (vx, vy, omega) = differentiate_exact(0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0);
        assert!((vx - 1.0).abs() < TOL);
        assert!(vy.abs() < TOL);
        assert!(omega.abs() < TOL);
    }

    #[test]
    fn differentiate_pure_rotation() {
        // Rotate 1 rad in 1 second at origin
        let (vx, vy, omega) = differentiate_exact(0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0);
        assert!(vx.abs() < TOL);
        assert!(vy.abs() < TOL);
        assert!((omega - 1.0).abs() < TOL);
    }

    #[test]
    fn differentiate_arc_motion() {
        // Quarter circle: R=1, ω=1, t=π/2
        // Start: (0, 0, 0), End: (1, 1, π/2)
        let dt = FRAC_PI_2;
        let (vx, vy, omega) = differentiate_exact(
            0.0, 0.0, 0.0, 1.0, 1.0, FRAC_PI_2, dt,
        );
        assert!((vx - 1.0).abs() < 0.01, "vx={vx}");
        assert!(vy.abs() < 0.01, "vy={vy}");
        assert!((omega - 1.0).abs() < 0.01, "omega={omega}");
    }

    #[test]
    fn differentiate_zero_dt() {
        let (vx, vy, omega) = differentiate_exact(0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 0.0);
        assert_eq!(vx, 0.0);
        assert_eq!(vy, 0.0);
        assert_eq!(omega, 0.0);
    }

    #[test]
    fn icc_quarter_circle() {
        // Quarter circle: (0,0,0) → (1,1,π/2), R=1, ICC at (0, 1)
        let result = find_optimal_icc(0.0, 0.0, 0.0, 1.0, 1.0, FRAC_PI_2);
        assert!(result.is_some());
        let (ix, iy, r) = result.unwrap();
        assert!(ix.abs() < 0.1, "icc_x={ix}");
        assert!((iy - 1.0).abs() < 0.1, "icc_y={iy}");
        assert!((r - 1.0).abs() < 0.1, "radius={r}");
    }

    #[test]
    fn icc_straight_returns_none() {
        let result = find_optimal_icc(0.0, 0.0, 0.0, 1.0, 0.0, 0.0);
        assert!(result.is_none());
    }

    #[test]
    fn icc_half_circle() {
        // Half circle: (0,0,0) → (0,2,π), R=1, ICC at (0, 1)
        let result = find_optimal_icc(0.0, 0.0, 0.0, 0.0, 2.0, PI);
        assert!(result.is_some());
        let (ix, iy, r) = result.unwrap();
        assert!(ix.abs() < 0.1, "icc_x={ix}");
        assert!((iy - 1.0).abs() < 0.1, "icc_y={iy}");
        assert!((r - 1.0).abs() < 0.1, "radius={r}");
    }
}
