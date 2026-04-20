//! Odometry utilities — inverse integration and ICC computation.

use crate::angle::normalize_angle;
use crate::epsilon::{ANGLE_EPSILON, ZERO_DENOMINATOR_EPSILON};

/// Below this time step the problem is numerically degenerate.
/// Equivalent to the workspace-level squared-length epsilon scale.
const DT_EPSILON: f64 = 1e-15;

/// Alias for the shared angle-epsilon — below this `|Δθ|` the arc and
/// straight-line branches agree to floating-point precision.
const OMEGA_EPSILON: f64 = ANGLE_EPSILON;

/// `find_optimal_icc` historically used a looser ≈1e-6 threshold than
/// the workspace angle-epsilon because path-follower callers classify
/// any sub-milliradian turn as "straight" for numerical stability.
const ICC_STRAIGHT_LINE_THRESHOLD: f64 = 1e-6;

/// Inverse odometry — given two poses connected by constant-body-velocity
/// motion over `dt` seconds, return the body-frame velocity `(vx, vy, ω)`
/// that produces exactly this displacement under the arc integration in
/// `probe_robot::kinematics::integrate_exact`.
///
/// This is the mathematical inverse of the forward integrator. Callers
/// use it for scan-time motion compensation in localization and for
/// sanity-checking simulated trajectories.
///
/// Previously named `differentiate_exact` — an older name that suggested
/// time-differentiation of a continuous signal. The function actually
/// *inverts* the arc-integration formula, hence the current name. The
/// old identifier is kept as a deprecated alias to avoid breaking
/// in-flight branches.
///
/// # Method
///
/// The forward arc integral is
///
/// ```text
/// ω·dx = vx·ds + vy·dc
/// ω·dy = -vx·dc + vy·ds
/// ```
///
/// where `ds = sin(θ₁) − sin(θ₀)` and `dc = cos(θ₁) − cos(θ₀)`. Writing
/// this as a 2×2 linear system
///
/// ```text
/// [ ds   dc ] [vx]   [ω·dx]
/// [-dc   ds ] [vy] = [ω·dy]
/// ```
///
/// the determinant is `ds² + dc² = 2·(1 − cos(Δθ))`, strictly positive
/// for non-zero rotation. Cramer's rule then gives
///
/// ```text
/// vx = ( ω·dx·ds − ω·dy·dc) / (ds² + dc²)
/// vy = ( ω·dx·dc + ω·dy·ds) / (ds² + dc²)
/// ```
///
/// For `|ω·dt| < OMEGA_EPSILON` the arc collapses to a straight line and
/// the formula reduces to rotating the global displacement into the
/// starting body frame.
///
/// # Returns
///
/// `(vx, vy, ω)` in the robot body frame. When `dt` is below the numerical
/// tolerance the function returns `(0, 0, 0)` to avoid amplifying noise.
#[must_use]
pub fn inverse_odometry_exact(
    x0: f64,
    y0: f64,
    theta0: f64,
    x1: f64,
    y1: f64,
    theta1: f64,
    dt: f64,
) -> (f64, f64, f64) {
    if dt.abs() < DT_EPSILON {
        return (0.0, 0.0, 0.0);
    }

    let dtheta = normalize_angle(theta1 - theta0);
    let omega = dtheta / dt;
    let dx = x1 - x0;
    let dy = y1 - y0;

    if dtheta.abs() < OMEGA_EPSILON {
        // Straight-line limit: global → body rotation at θ₀.
        let cos_t = theta0.cos();
        let sin_t = theta0.sin();
        let vx = (dx * cos_t + dy * sin_t) / dt;
        let vy = (-dx * sin_t + dy * cos_t) / dt;
        return (vx, vy, omega);
    }

    // Arc: invert the forward integrator via Cramer's rule on the 2×2 system.
    let ds = theta1.sin() - theta0.sin();
    let dc = theta1.cos() - theta0.cos();
    let det = ds * ds + dc * dc; // = 2·(1 − cos(dtheta)) > 0

    let rhs_x = dx * omega;
    let rhs_y = dy * omega;

    let vx = (rhs_x * ds - rhs_y * dc) / det;
    let vy = (rhs_x * dc + rhs_y * ds) / det;

    (vx, vy, omega)
}

/// Deprecated alias for [`inverse_odometry_exact`].
///
/// The original name misleadingly suggested numerical differentiation of
/// a continuous signal. Call sites should migrate to
/// `inverse_odometry_exact`; this alias will be removed once no in-flight
/// branches depend on it.
#[deprecated(since = "0.2.0", note = "use `inverse_odometry_exact`")]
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
    inverse_odometry_exact(x0, y0, theta0, x1, y1, theta1, dt)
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

    if dtheta.abs() < ICC_STRAIGHT_LINE_THRESHOLD {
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
        if ds.abs() < ZERO_DENOMINATOR_EPSILON {
            return None;
        }
        dx / ds
    } else {
        if dc.abs() < ZERO_DENOMINATOR_EPSILON {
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
    use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};

    const TOL: f64 = 1e-9;

    /// Reference forward integrator — kept in sync with
    /// `probe_robot::kinematics::integrate_exact`. Lives here so the
    /// round-trip tests are self-contained without pulling in the full
    /// robot crate.
    fn integrate_reference(
        x0: f64,
        y0: f64,
        theta0: f64,
        vx: f64,
        vy: f64,
        omega: f64,
        dt: f64,
    ) -> (f64, f64, f64) {
        if omega.abs() < OMEGA_EPSILON {
            let (c, s) = (theta0.cos(), theta0.sin());
            return (
                x0 + vx * c * dt - vy * s * dt,
                y0 + vx * s * dt + vy * c * dt,
                theta0,
            );
        }
        let theta1 = theta0 + omega * dt;
        let (sin0, cos0, sin1, cos1) = (theta0.sin(), theta0.cos(), theta1.sin(), theta1.cos());
        let dx = (vx * (sin1 - sin0) + vy * (cos1 - cos0)) / omega;
        let dy = (vx * (cos0 - cos1) + vy * (sin1 - sin0)) / omega;
        (x0 + dx, y0 + dy, theta1)
    }

    #[test]
    fn inverse_odometry_straight_line() {
        // Move 1m forward along x in 1 second
        let (vx, vy, omega) = inverse_odometry_exact(0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0);
        assert!((vx - 1.0).abs() < TOL);
        assert!(vy.abs() < TOL);
        assert!(omega.abs() < TOL);
    }

    #[test]
    fn inverse_odometry_pure_rotation() {
        // Rotate 1 rad in 1 second at origin
        let (vx, vy, omega) = inverse_odometry_exact(0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0);
        assert!(vx.abs() < TOL);
        assert!(vy.abs() < TOL);
        assert!((omega - 1.0).abs() < TOL);
    }

    #[test]
    fn inverse_odometry_arc_motion_forward_only() {
        // Quarter circle with pure vx=1: start (0,0,0), integrate for π/2s.
        // Forward produces (1, 1, π/2). Inverse must return (1, 0, 1).
        let dt = FRAC_PI_2;
        let (x1, y1, theta1) = integrate_reference(0.0, 0.0, 0.0, 1.0, 0.0, 1.0, dt);
        let (vx, vy, omega) = inverse_odometry_exact(0.0, 0.0, 0.0, x1, y1, theta1, dt);
        assert!((vx - 1.0).abs() < TOL, "vx={vx}");
        assert!(vy.abs() < TOL, "vy={vy}");
        assert!((omega - 1.0).abs() < TOL, "omega={omega}");
    }

    #[test]
    fn inverse_odometry_zero_dt() {
        let (vx, vy, omega) = inverse_odometry_exact(0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 0.0);
        // RATIONALE: bit-exact sentinel — `inverse_odometry_exact` short-circuits
        // with literal `(0.0, 0.0, 0.0)` when `dt.abs() < DT_EPSILON`, so these
        // asserts must match the exact returned bit pattern.
        #[allow(clippy::float_cmp)]
        {
            assert_eq!(vx, 0.0);
            assert_eq!(vy, 0.0);
            assert_eq!(omega, 0.0);
        }
    }

    /// Round-trip: for any plausible body velocity and time step, applying
    /// `integrate_reference` then `inverse_odometry_exact` must recover the
    /// original velocity exactly (to floating-point tolerance).
    #[test]
    #[allow(clippy::similar_names)] // `vx`/`vx_back` pair is deliberate for round-trip clarity
    fn forward_reverse_round_trip_sweep() {
        let cases = [
            // (vx, vy, omega, dt, theta0)
            (1.0, 0.0, 1.0, FRAC_PI_2, 0.0),
            (1.0, 0.5, 0.3, 0.75, FRAC_PI_4),
            (0.0, 1.0, 1.0, FRAC_PI_2, 0.0),
            (0.5, -0.5, 0.8, 1.2, -FRAC_PI_4),
            (2.0, -0.3, -0.5, 0.5, 1.0),
            (-0.7, 0.2, 1.5, 0.4, -1.0),
            (0.01, 0.0, 2.0, 0.5, 0.0),       // very slow but still arc
            (1.0, 0.0, -1.0, FRAC_PI_2, 0.0), // CW rotation
        ];
        for &(vx, vy, omega, dt, theta0) in &cases {
            let (x1, y1, theta1) = integrate_reference(0.0, 0.0, theta0, vx, vy, omega, dt);
            let (vx_back, vy_back, omega_back) =
                inverse_odometry_exact(0.0, 0.0, theta0, x1, y1, theta1, dt);
            assert!(
                (vx - vx_back).abs() < 1e-9,
                "vx mismatch case={:?}: got {vx_back}, want {vx}",
                (vx, vy, omega, dt, theta0),
            );
            assert!(
                (vy - vy_back).abs() < 1e-9,
                "vy mismatch case={:?}: got {vy_back}, want {vy}",
                (vx, vy, omega, dt, theta0),
            );
            assert!(
                (omega - omega_back).abs() < 1e-9,
                "omega mismatch case={:?}: got {omega_back}, want {omega}",
                (vx, vy, omega, dt, theta0),
            );
        }
    }

    #[test]
    #[allow(clippy::similar_names)] // `vx`/`vx_input` pair is deliberate for round-trip clarity
    fn inverse_odometry_small_rotation_matches_straight_line_limit() {
        // As ω → 0 the arc and straight-line branches must agree.
        let theta0 = 0.3;
        let vx_input = 1.0;
        let vy_input = 0.5;
        let omega_input = 1e-10; // below OMEGA_EPSILON → straight-line branch
        let dt = 0.5;
        let (x1, y1, theta1) =
            integrate_reference(0.0, 0.0, theta0, vx_input, vy_input, omega_input, dt);
        let (vx, vy, omega) = inverse_odometry_exact(0.0, 0.0, theta0, x1, y1, theta1, dt);
        assert!((vx - vx_input).abs() < 1e-6);
        assert!((vy - vy_input).abs() < 1e-6);
        assert!(omega.abs() < 1e-6);
    }

    #[test]
    fn inverse_odometry_handles_pi_wrap() {
        // θ₀ just under π, θ₁ just over −π — angle wraps. Result must use
        // the short rotation (tiny ω), not a full −2π jump.
        let theta0 = PI - 0.05;
        let theta1 = -(PI - 0.05);
        let dt = 0.1;
        let (_, _, omega) = inverse_odometry_exact(0.0, 0.0, theta0, 0.0, 0.0, theta1, dt);
        // Short path: Δθ = +0.1 (not −2π + 0.1).
        assert!((omega - 1.0).abs() < 1e-9, "omega={omega}");
    }

    #[test]
    #[allow(deprecated)]
    fn deprecated_alias_forwards_to_inverse_odometry_exact() {
        // The old name must continue to work while call sites migrate.
        let dt = FRAC_PI_2;
        let (x1, y1, theta1) = integrate_reference(0.0, 0.0, 0.0, 1.0, 0.0, 1.0, dt);
        let a = inverse_odometry_exact(0.0, 0.0, 0.0, x1, y1, theta1, dt);
        let b = differentiate_exact(0.0, 0.0, 0.0, x1, y1, theta1, dt);
        assert!((a.0 - b.0).abs() < 1e-12);
        assert!((a.1 - b.1).abs() < 1e-12);
        assert!((a.2 - b.2).abs() < 1e-12);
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
