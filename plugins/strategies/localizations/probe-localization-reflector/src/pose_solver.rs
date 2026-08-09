//! Pose estimation from matched reflector pairs.
//!
//! SVD-based rigid body registration — one closed-form solution over all
//! matched pairs, rather than an enumeration of geometric cases.
//!
//! Also computes HDOP for `PoseQuality` judgment (ADR-011).

use probe_localization::PoseQuality;
use probe_robot::Pose;

use crate::reflector_types::{MatchedPair, ReflectorConfig};

/// Solve the optimal 2D rigid-body transform (rotation + translation) that
/// maps detected reflector positions to their corresponding landmark positions.
///
/// Uses the closed-form solution for the 2D Procrustes problem.
/// H is the cross-covariance matrix `Σ p_centered * q_centered^T`, and
/// S = H^T gives `θ = atan2(S₁₀ − S₀₁, S₀₀ + S₁₁) = atan2(H₀₁ − H₁₀, H₀₀ + H₁₁)`.
///
/// The returned `Pose` represents the scanner position in map frame:
/// `landmark = R(θ) * detected + t`.
///
/// Returns `None` if fewer than 2 matches are provided.
///
/// RATIONALE: `cx_d`/`cy_d` (detected centroid) and `cx_l`/`cy_l` (landmark
/// centroid) follow the 2D Procrustes literature convention — the `_d`/`_l`
/// suffixes disambiguate the two point sets while preserving the `cx`/`cy`
/// centroid notation.
///
/// SAFETY: `matches.len() as f64` — match counts are typically small
/// (< 100), well within f64 mantissa.
#[must_use]
#[allow(clippy::similar_names, clippy::cast_precision_loss)]
pub fn solve_pose(matches: &[MatchedPair]) -> Option<Pose> {
    if matches.len() < 2 {
        return None;
    }

    let n = matches.len() as f64;

    // 1. Compute centroids
    let (mut cx_d, mut cy_d) = (0.0, 0.0);
    let (mut cx_l, mut cy_l) = (0.0, 0.0);
    for m in matches {
        cx_d += m.detected_pos.0;
        cy_d += m.detected_pos.1;
        cx_l += m.landmark_pos.0;
        cy_l += m.landmark_pos.1;
    }
    cx_d /= n;
    cy_d /= n;
    cx_l /= n;
    cy_l /= n;

    // 2. Cross-covariance matrix H (2×2)
    let (mut h00, mut h01, mut h10, mut h11) = (0.0, 0.0, 0.0, 0.0);
    for m in matches {
        let px = m.detected_pos.0 - cx_d;
        let py = m.detected_pos.1 - cy_d;
        let qx = m.landmark_pos.0 - cx_l;
        let qy = m.landmark_pos.1 - cy_l;
        h00 += px * qx;
        h01 += px * qy;
        h10 += py * qx;
        h11 += py * qy;
    }

    // 3. Optimal rotation angle (2D Procrustes closed-form)
    //    S = H^T, θ = atan2(S₁₀ − S₀₁, S₀₀ + S₁₁) = atan2(H₀₁ − H₁₀, H₀₀ + H₁₁)
    let theta = (h01 - h10).atan2(h00 + h11);

    // 4. Translation
    let cos_t = theta.cos();
    let sin_t = theta.sin();
    let tx = cx_l - (cx_d * cos_t - cy_d * sin_t);
    let ty = cy_l - (cx_d * sin_t + cy_d * cos_t);

    Some(Pose::new(tx, ty, theta))
}

/// Compute per-match residual (distance between transformed detected position
/// and landmark position).
#[must_use]
pub fn compute_residuals(matches: &[MatchedPair], pose: &Pose) -> Vec<f64> {
    let cos_t = pose.theta.cos();
    let sin_t = pose.theta.sin();
    matches
        .iter()
        .map(|m| {
            let tx = m.detected_pos.0 * cos_t - m.detected_pos.1 * sin_t + pose.x;
            let ty = m.detected_pos.0 * sin_t + m.detected_pos.1 * cos_t + pose.y;
            let dx = tx - m.landmark_pos.0;
            let dy = ty - m.landmark_pos.1;
            (dx * dx + dy * dy).sqrt()
        })
        .collect()
}

/// Solve pose with iterative outlier rejection: remove matches with
/// residual > threshold, re-solve, repeat until stable (max 3 iterations).
///
/// Returns `None` if fewer than `min_match_count` inliers remain.
#[must_use]
pub fn solve_pose_robust(matches: &[MatchedPair], config: &ReflectorConfig) -> Option<Pose> {
    let mut current = matches.to_vec();
    let mut pose = solve_pose(&current)?;
    let min_inliers = (config.min_match_count as usize).max(2);

    for _ in 0..3 {
        let residuals = compute_residuals(&current, &pose);

        let inliers: Vec<MatchedPair> = current
            .iter()
            .zip(residuals.iter())
            .filter(|(_, r)| **r <= config.max_residual)
            .map(|(m, _)| m.clone())
            .collect();

        if inliers.len() < min_inliers {
            // Not enough inliers — return None instead of polluted pose
            return None;
        }
        if inliers.len() == current.len() {
            // Converged — no more outliers to remove
            break;
        }

        current = inliers;
        pose = solve_pose(&current)?;
    }

    Some(pose)
}

/// Compute Horizontal Dilution of Precision from the robot pose and matched
/// landmark positions.
///
/// HDOP measures how the geometric distribution of landmarks affects
/// position accuracy. Lower HDOP = better landmark geometry.
///
/// Formula: HDOP = sqrt(trace((Hᵀ H)⁻¹)) where H is the Jacobian matrix
/// of bearing observations with respect to position.
#[must_use]
pub fn compute_hdop(pose: &Pose, landmark_positions: &[(f64, f64)]) -> f64 {
    if landmark_positions.len() < 2 {
        return f64::INFINITY;
    }

    // Build H^T H (2×2) directly, tracking effective landmark count
    let (mut a, mut b, mut d) = (0.0, 0.0, 0.0);
    let mut effective_count = 0usize;
    for &(lx, ly) in landmark_positions {
        let dx = lx - pose.x;
        let dy = ly - pose.y;
        let r2 = dx * dx + dy * dy;
        if r2 < 1e-12 {
            continue;
        }
        effective_count += 1;
        // Unit direction vector
        let r = r2.sqrt();
        let ux = dx / r;
        let uy = dy / r;
        // H^T H accumulation
        a += ux * ux;
        b += ux * uy;
        d += uy * uy;
    }

    if effective_count < 2 {
        return f64::INFINITY;
    }

    // 2×2 inverse: [[d, -b], [-b, a]] / det
    let det = a * d - b * b;
    if det.abs() < 1e-12 {
        return f64::INFINITY;
    }

    let trace_of_inv = (a + d) / det;
    debug_assert!(
        trace_of_inv >= 0.0,
        "H^T H is PSD — inverse trace must be non-negative"
    );
    if trace_of_inv < 0.0 {
        return f64::INFINITY;
    }

    trace_of_inv.sqrt()
}

/// Judge localization quality from match count and HDOP.
///
/// Requires `dop_tracking_threshold <= dop_degraded_threshold` in config.
#[must_use]
pub fn judge_quality(matched_count: usize, hdop: f64, config: &ReflectorConfig) -> PoseQuality {
    debug_assert!(
        config.dop_tracking_threshold <= config.dop_degraded_threshold,
        "dop_tracking_threshold ({}) must be <= dop_degraded_threshold ({})",
        config.dop_tracking_threshold,
        config.dop_degraded_threshold,
    );
    if matched_count < config.min_match_count as usize {
        return PoseQuality::Lost;
    }
    if hdop < config.dop_tracking_threshold {
        PoseQuality::Tracking
    } else if hdop < config.dop_degraded_threshold {
        PoseQuality::Degraded
    } else {
        PoseQuality::Lost
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOL: f64 = 1e-6;

    fn mp(dx: f64, dy: f64, lx: f64, ly: f64) -> MatchedPair {
        MatchedPair {
            detected_idx: 0,
            landmark_id: 0,
            detected_pos: (dx, dy),
            landmark_pos: (lx, ly),
        }
    }

    #[test]
    fn solve_pure_translation() {
        // Detected at origin-relative, landmarks shifted by (5, 3)
        let matches = vec![
            mp(0.0, 0.0, 5.0, 3.0),
            mp(1.0, 0.0, 6.0, 3.0),
            mp(0.0, 1.0, 5.0, 4.0),
        ];
        let pose = solve_pose(&matches).unwrap();
        assert!((pose.x - 5.0).abs() < TOL, "x={}", pose.x);
        assert!((pose.y - 3.0).abs() < TOL, "y={}", pose.y);
        assert!(pose.theta.abs() < TOL, "theta={}", pose.theta);
    }

    #[test]
    fn solve_pure_rotation_90() {
        use std::f64::consts::FRAC_PI_2;
        // Detected points, then rotated 90° CCW: (x,y) → (-y, x)
        // After rotation, detected (1,0) → (0,1), (0,1) → (-1,0)
        // Landmarks at the rotated positions
        let matches = vec![
            mp(1.0, 0.0, 0.0, 1.0),
            mp(0.0, 1.0, -1.0, 0.0),
            mp(1.0, 1.0, -1.0, 1.0),
        ];
        let pose = solve_pose(&matches).unwrap();
        assert!(pose.x.abs() < TOL, "x={}", pose.x);
        assert!(pose.y.abs() < TOL, "y={}", pose.y);
        assert!((pose.theta - FRAC_PI_2).abs() < TOL, "theta={}", pose.theta);
    }

    #[test]
    fn solve_rotation_and_translation() {
        use std::f64::consts::FRAC_PI_4;
        let cos45 = FRAC_PI_4.cos();
        let sin45 = FRAC_PI_4.sin();
        let tx = 2.0;
        let ty = 3.0;

        // Generate matches: landmark = R * detected + t
        let detected = [(1.0, 0.0), (0.0, 1.0), (2.0, 1.0)];
        let matches: Vec<_> = detected
            .iter()
            .map(|&(dx, dy)| {
                let lx = dx * cos45 - dy * sin45 + tx;
                let ly = dx * sin45 + dy * cos45 + ty;
                mp(dx, dy, lx, ly)
            })
            .collect();

        let pose = solve_pose(&matches).unwrap();
        assert!((pose.x - tx).abs() < TOL, "x={}", pose.x);
        assert!((pose.y - ty).abs() < TOL, "y={}", pose.y);
        assert!((pose.theta - FRAC_PI_4).abs() < TOL, "theta={}", pose.theta);
    }

    #[test]
    fn solve_too_few_matches() {
        let matches = vec![mp(0.0, 0.0, 1.0, 1.0)];
        assert!(solve_pose(&matches).is_none());
    }

    #[test]
    fn solve_two_matches() {
        let matches = vec![mp(0.0, 0.0, 1.0, 0.0), mp(1.0, 0.0, 2.0, 0.0)];
        let pose = solve_pose(&matches).unwrap();
        assert!((pose.x - 1.0).abs() < TOL);
        assert!(pose.y.abs() < TOL);
        assert!(pose.theta.abs() < TOL);
    }

    #[test]
    fn residuals_zero_for_perfect_match() {
        let matches = vec![
            mp(0.0, 0.0, 5.0, 3.0),
            mp(1.0, 0.0, 6.0, 3.0),
            mp(0.0, 1.0, 5.0, 4.0),
        ];
        let pose = solve_pose(&matches).unwrap();
        let res = compute_residuals(&matches, &pose);
        for r in &res {
            assert!(*r < TOL, "residual={r}");
        }
    }

    #[test]
    fn robust_removes_outlier() {
        // 5 good matches + 1 moderate outlier — enough inliers to survive
        let matches = vec![
            mp(0.0, 0.0, 5.0, 3.0),
            mp(1.0, 0.0, 6.0, 3.0),
            mp(0.0, 1.0, 5.0, 4.0),
            mp(2.0, 0.0, 7.0, 3.0),
            mp(0.0, 2.0, 5.0, 5.0),
            mp(1.0, 1.0, 6.5, 4.5), // outlier — should be (6, 4)
        ];
        let config = ReflectorConfig {
            max_residual: 0.15,
            ..Default::default()
        };
        let pose = solve_pose_robust(&matches, &config).unwrap();
        // After removing the outlier, should converge to (5, 3, 0)
        let err = ((pose.x - 5.0).powi(2) + (pose.y - 3.0).powi(2)).sqrt();
        assert!(
            err < 0.5,
            "robust pose error={err}, x={}, y={}",
            pose.x,
            pose.y
        );
    }

    #[test]
    fn hdop_well_distributed() {
        // 4 landmarks at cardinal directions — ideal geometry
        let pose = Pose::new(0.0, 0.0, 0.0);
        let landmarks = [(5.0, 0.0), (-5.0, 0.0), (0.0, 5.0), (0.0, -5.0)];
        let hdop = compute_hdop(&pose, &landmarks);
        assert!(hdop < 2.0, "hdop={hdop}");
    }

    #[test]
    fn hdop_collinear_is_poor() {
        // All landmarks on the same line — poor geometry
        let pose = Pose::new(0.0, 0.0, 0.0);
        let landmarks = [(5.0, 0.0), (10.0, 0.0), (15.0, 0.0)];
        let hdop = compute_hdop(&pose, &landmarks);
        assert!(hdop > 5.0, "hdop={hdop}");
    }

    #[test]
    fn hdop_single_landmark_is_infinite() {
        let pose = Pose::new(0.0, 0.0, 0.0);
        let hdop = compute_hdop(&pose, &[(5.0, 0.0)]);
        assert!(hdop.is_infinite());
    }

    #[test]
    fn quality_tracking() {
        let config = ReflectorConfig::default();
        assert_eq!(judge_quality(5, 3.0, &config), PoseQuality::Tracking);
    }

    #[test]
    fn quality_degraded() {
        let config = ReflectorConfig::default();
        assert_eq!(judge_quality(3, 10.0, &config), PoseQuality::Degraded);
    }

    #[test]
    fn quality_lost_few_matches() {
        let config = ReflectorConfig::default();
        assert_eq!(judge_quality(2, 1.0, &config), PoseQuality::Lost);
    }

    #[test]
    fn quality_lost_high_dop() {
        let config = ReflectorConfig::default();
        assert_eq!(judge_quality(5, 20.0, &config), PoseQuality::Lost);
    }
}
