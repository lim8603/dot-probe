//! Coordinate frame transformations (2D).

/// Transform a point from global (world) frame to local (robot) frame.
///
/// Given the robot pose `(rx, ry, rtheta)` in world frame, convert
/// world point `(gx, gy)` to the robot's local coordinate system.
///
/// Returns `(local_x, local_y)`.
#[must_use]
pub fn global_to_local(
    gx: f64,
    gy: f64,
    rx: f64,
    ry: f64,
    rtheta: f64,
) -> (f64, f64) {
    let dx = gx - rx;
    let dy = gy - ry;
    let cos_t = rtheta.cos();
    let sin_t = rtheta.sin();
    let lx = dx * cos_t + dy * sin_t;
    let ly = -dx * sin_t + dy * cos_t;
    (lx, ly)
}

/// Transform a point from local (robot) frame to global (world) frame.
///
/// Given the robot pose `(rx, ry, rtheta)` in world frame, convert
/// local point `(lx, ly)` to the world coordinate system.
///
/// Returns `(global_x, global_y)`.
#[must_use]
pub fn local_to_global(
    lx: f64,
    ly: f64,
    rx: f64,
    ry: f64,
    rtheta: f64,
) -> (f64, f64) {
    let cos_t = rtheta.cos();
    let sin_t = rtheta.sin();
    let gx = lx * cos_t - ly * sin_t + rx;
    let gy = lx * sin_t + ly * cos_t + ry;
    (gx, gy)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::FRAC_PI_2;

    const TOL: f64 = 1e-10;

    #[test]
    fn identity_at_origin() {
        let (lx, ly) = global_to_local(3.0, 4.0, 0.0, 0.0, 0.0);
        assert!((lx - 3.0).abs() < TOL);
        assert!((ly - 4.0).abs() < TOL);
    }

    #[test]
    fn translated_robot() {
        let (lx, ly) = global_to_local(5.0, 5.0, 2.0, 3.0, 0.0);
        assert!((lx - 3.0).abs() < TOL);
        assert!((ly - 2.0).abs() < TOL);
    }

    #[test]
    fn rotated_robot_90() {
        // Robot at origin facing +y (theta = π/2)
        // Global point (1, 0) should be local (0, -1)
        let (lx, ly) = global_to_local(1.0, 0.0, 0.0, 0.0, FRAC_PI_2);
        assert!(lx.abs() < TOL, "lx={lx}");
        assert!((ly - (-1.0)).abs() < TOL, "ly={ly}");
    }

    #[test]
    fn roundtrip() {
        let rx = 2.0;
        let ry = 3.0;
        let rtheta = 0.7;
        let gx = 5.0;
        let gy = 7.0;

        let (lx, ly) = global_to_local(gx, gy, rx, ry, rtheta);
        let (gx2, gy2) = local_to_global(lx, ly, rx, ry, rtheta);
        assert!((gx2 - gx).abs() < TOL, "gx: {gx2} vs {gx}");
        assert!((gy2 - gy).abs() < TOL, "gy: {gy2} vs {gy}");
    }

    #[test]
    fn local_to_global_basic() {
        // Robot at (1, 2) facing +x: local (1, 0) → global (2, 2)
        let (gx, gy) = local_to_global(1.0, 0.0, 1.0, 2.0, 0.0);
        assert!((gx - 2.0).abs() < TOL);
        assert!((gy - 2.0).abs() < TOL);
    }

    #[test]
    fn local_to_global_rotated() {
        // Robot at origin facing +y (π/2): local (1, 0) → global (0, 1)
        let (gx, gy) = local_to_global(1.0, 0.0, 0.0, 0.0, FRAC_PI_2);
        assert!(gx.abs() < TOL, "gx={gx}");
        assert!((gy - 1.0).abs() < TOL, "gy={gy}");
    }
}
