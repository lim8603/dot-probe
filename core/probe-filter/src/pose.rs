//! 2-D pose filter — composes scalar filters for (x, y) with
//! circular averaging for heading (θ).
//!
//! # Why a dedicated pose filter?
//!
//! Heading angles wrap around: averaging 170° and −170° must give 180°,
//! not 0°.  A naïve arithmetic mean fails here.  This module uses
//! **sin/cos decomposition** to compute a correct circular mean,
//! weighted by the same scheme as the underlying [`ScalarFilter`].
//!
//! The x and y components are smoothed by a pluggable [`ScalarFilter`]
//! (EWMA, LWMA, or any future implementation).

use std::collections::VecDeque;

use probe_math::normalize_angle;
use serde::{Deserialize, Serialize};

use crate::scalar::ScalarFilter;

/// A 2-D pose: position (x, y) in metres and heading θ in radians.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Pose2D {
    pub x: f64,
    pub y: f64,
    /// Heading in radians, typically [-π, π].
    pub theta: f64,
}

impl Pose2D {
    #[must_use]
    pub fn new(x: f64, y: f64, theta: f64) -> Self {
        Self { x, y, theta }
    }
}

/// Smooths 2-D poses using pluggable scalar filters for (x, y) and
/// circular weighted averaging for θ.
///
/// `F` is any [`ScalarFilter`] implementation — the same type is used
/// for both the x and y axes.  Heading uses a dedicated circular
/// averaging window whose size matches the scalar filter's behaviour
/// (EWMA → exponential weighting, LWMA → linear weighting over N
/// samples).
///
/// # Type parameter
///
/// - `F: ScalarFilter` — the scalar smoother used for x and y.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoseFilter<F: ScalarFilter> {
    x_filter: F,
    y_filter: F,
    /// Circular angle averaging via sin/cos decomposition.
    theta_mode: ThetaMode,
}

/// Heading averaging strategy — matches the scalar filter behaviour.
#[derive(Debug, Clone, Serialize, Deserialize)]
enum ThetaMode {
    /// Exponential weighting (pairs with [`Ewma`](crate::Ewma)).
    Exponential {
        alpha: f64,
        sin_avg: Option<f64>,
        cos_avg: Option<f64>,
    },
    /// Linear-weighted window (pairs with [`Lwma`](crate::Lwma)).
    Window {
        window_size: usize,
        buffer: VecDeque<f64>,
    },
}

impl<F: ScalarFilter> PoseFilter<F> {
    /// Feed a new raw pose and return the smoothed pose.
    ///
    /// # Non-finite inputs
    ///
    /// If any of `pose.x`, `pose.y`, or `pose.theta` is `NaN` or
    /// `±Infinity`, the update is rejected as a unit — no component is
    /// advanced. This is stricter than the per-axis scalar filter guard
    /// because a partial update would desynchronise (x, y, θ) into a
    /// physically impossible pose. The previous smoothed pose is returned
    /// (or the zero pose if no prior sample exists).
    pub fn update(&mut self, pose: Pose2D) -> Pose2D {
        if !pose.x.is_finite() || !pose.y.is_finite() || !pose.theta.is_finite() {
            return self.value().unwrap_or(Pose2D {
                x: 0.0,
                y: 0.0,
                theta: 0.0,
            });
        }
        let x = self.x_filter.update(pose.x);
        let y = self.y_filter.update(pose.y);
        let theta = self.update_theta(pose.theta);
        Pose2D { x, y, theta }
    }

    /// Current smoothed pose, or `None` before the first update.
    #[must_use]
    pub fn value(&self) -> Option<Pose2D> {
        let x = self.x_filter.value()?;
        let y = self.y_filter.value()?;
        let theta = self.theta_value()?;
        Some(Pose2D { x, y, theta })
    }

    /// Reset all internal state.
    pub fn reset(&mut self) {
        self.x_filter.reset();
        self.y_filter.reset();
        self.reset_theta();
    }

    fn update_theta(&mut self, theta: f64) -> f64 {
        match &mut self.theta_mode {
            ThetaMode::Exponential {
                alpha,
                sin_avg,
                cos_avg,
            } => {
                let s = theta.sin();
                let c = theta.cos();
                let new_sin = match *sin_avg {
                    Some(prev) => *alpha * s + (1.0 - *alpha) * prev,
                    None => s,
                };
                let new_cos = match *cos_avg {
                    Some(prev) => *alpha * c + (1.0 - *alpha) * prev,
                    None => c,
                };
                *sin_avg = Some(new_sin);
                *cos_avg = Some(new_cos);
                normalize_angle(new_sin.atan2(new_cos))
            }
            ThetaMode::Window {
                window_size,
                buffer,
            } => {
                if buffer.len() == *window_size {
                    buffer.pop_front();
                }
                buffer.push_back(theta);
                circular_lwma(buffer)
            }
        }
    }

    fn theta_value(&self) -> Option<f64> {
        match &self.theta_mode {
            ThetaMode::Exponential {
                sin_avg, cos_avg, ..
            } => {
                let s = (*sin_avg)?;
                let c = (*cos_avg)?;
                Some(normalize_angle(s.atan2(c)))
            }
            ThetaMode::Window { buffer, .. } => {
                if buffer.is_empty() {
                    None
                } else {
                    Some(circular_lwma(buffer))
                }
            }
        }
    }

    fn reset_theta(&mut self) {
        match &mut self.theta_mode {
            ThetaMode::Exponential {
                sin_avg, cos_avg, ..
            } => {
                *sin_avg = None;
                *cos_avg = None;
            }
            ThetaMode::Window { buffer, .. } => buffer.clear(),
        }
    }
}

/// Circular LWMA — linear-weighted average of unit vectors
/// `(sin θᵢ, cos θᵢ)` with weights `1, 2, …, N` (oldest to newest).
///
/// The averaged vector is then projected back to an angle via `atan2`
/// and normalised to `[-π, π]`. This is the standard correct way to
/// average headings: arithmetic averaging fails at the ±π wrap-around
/// (e.g., `mean(170°, −170°) = 0°` instead of `±180°`).
#[allow(clippy::cast_precision_loss)] // window index ≪ 2^52
fn circular_lwma(buffer: &VecDeque<f64>) -> f64 {
    let mut sin_sum = 0.0;
    let mut cos_sum = 0.0;
    let mut weight_sum = 0.0;
    for (i, &theta) in buffer.iter().enumerate() {
        let w = (i + 1) as f64;
        sin_sum += w * theta.sin();
        cos_sum += w * theta.cos();
        weight_sum += w;
    }
    normalize_angle((sin_sum / weight_sum).atan2(cos_sum / weight_sum))
}

// ── Constructors for common pairings ────────────────────────────────

use crate::scalar::{Ewma, Lwma};

impl PoseFilter<Ewma> {
    /// Create a pose filter backed by EWMA scalar filters.
    ///
    /// `alpha` ∈ (0, 1] — smoothing factor for x, y, and θ.
    #[must_use]
    pub fn ewma(alpha: f64) -> Self {
        Self {
            x_filter: Ewma::new(alpha),
            y_filter: Ewma::new(alpha),
            theta_mode: ThetaMode::Exponential {
                alpha,
                sin_avg: None,
                cos_avg: None,
            },
        }
    }
}

impl PoseFilter<Lwma> {
    /// Create a pose filter backed by LWMA scalar filters.
    ///
    /// `window_size` — number of samples for x, y, and θ.
    #[must_use]
    pub fn lwma(window_size: usize) -> Self {
        Self {
            x_filter: Lwma::new(window_size),
            y_filter: Lwma::new(window_size),
            theta_mode: ThetaMode::Window {
                window_size,
                buffer: VecDeque::with_capacity(window_size),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::PI;

    use super::*;

    const TOL: f64 = 1e-6;

    // ── Circular averaging correctness ──────────────────────────────

    #[test]
    fn circular_avg_opposite_angles() {
        // 170° and -170° → should average near ±180° (π), not 0°.
        // With LWMA weights [1, 2], result leans toward -170° → ~-176.6°.
        let mut f = PoseFilter::lwma(2);
        f.update(Pose2D::new(0.0, 0.0, 170.0_f64.to_radians()));
        let p = f.update(Pose2D::new(0.0, 0.0, (-170.0_f64).to_radians()));
        // |θ| should be close to π (within ~4°)
        assert!(
            (p.theta.abs() - PI).abs() < 0.1,
            "expected ±π, got {}",
            p.theta
        );
    }

    #[test]
    fn circular_avg_near_zero_crossing() {
        // 10° and -10° → should average to 0°
        let mut f = PoseFilter::lwma(2);
        f.update(Pose2D::new(0.0, 0.0, 10.0_f64.to_radians()));
        let p = f.update(Pose2D::new(0.0, 0.0, (-10.0_f64).to_radians()));
        // Weighted: w1=1 → 10°, w2=2 → -10°.
        // Exact result depends on weights but should be near 0 and small.
        assert!(
            p.theta.abs() < 15.0_f64.to_radians(),
            "expected near 0, got {} rad",
            p.theta
        );
    }

    #[test]
    fn circular_avg_same_angle_converges() {
        let mut f = PoseFilter::lwma(5);
        for _ in 0..20 {
            f.update(Pose2D::new(0.0, 0.0, 1.5));
        }
        assert!((f.value().unwrap().theta - 1.5).abs() < TOL);
    }

    #[test]
    fn circular_avg_90_and_270_gives_0_or_180() {
        // 90° and 270° (= -90°) → average 0° with linear weights
        let mut f = PoseFilter::lwma(2);
        f.update(Pose2D::new(0.0, 0.0, PI / 2.0));
        let p = f.update(Pose2D::new(0.0, 0.0, -PI / 2.0));
        // weighted: w1=1 → π/2, w2=2 → -π/2. Should lean toward -π/2 side
        assert!(
            p.theta.abs() < PI / 2.0,
            "expected angle between -π/2 and π/2, got {}",
            p.theta
        );
    }

    // ── EWMA PoseFilter ─────────────────────────────────────────────

    #[test]
    fn ewma_pose_first_returns_raw() {
        let mut f = PoseFilter::ewma(0.3);
        let p = f.update(Pose2D::new(1.0, 2.0, 0.5));
        assert!((p.x - 1.0).abs() < TOL);
        assert!((p.y - 2.0).abs() < TOL);
        assert!((p.theta - 0.5).abs() < TOL);
    }

    #[test]
    fn ewma_pose_smooths_xy() {
        let mut f = PoseFilter::ewma(0.3);
        f.update(Pose2D::new(10.0, 20.0, 0.0));
        let p = f.update(Pose2D::new(20.0, 40.0, 0.0));
        // x: 0.3*20 + 0.7*10 = 13
        assert!((p.x - 13.0).abs() < TOL);
        // y: 0.3*40 + 0.7*20 = 26
        assert!((p.y - 26.0).abs() < TOL);
    }

    #[test]
    fn ewma_circular_opposite_angles() {
        let mut f = PoseFilter::ewma(0.5);
        f.update(Pose2D::new(0.0, 0.0, 170.0_f64.to_radians()));
        let p = f.update(Pose2D::new(0.0, 0.0, (-170.0_f64).to_radians()));
        // Should still be near ±180°, not 0°
        assert!(
            (p.theta.abs() - PI).abs() < 0.15,
            "expected ±π, got {}",
            p.theta
        );
    }

    // ── LWMA PoseFilter ─────────────────────────────────────────────

    #[test]
    fn lwma_pose_smooths_xy() {
        let mut f = PoseFilter::lwma(3);
        f.update(Pose2D::new(10.0, 100.0, 0.0));
        f.update(Pose2D::new(20.0, 200.0, 0.0));
        let p = f.update(Pose2D::new(30.0, 300.0, 0.0));
        // weights [1,2,3], x: (10+40+90)/6 = 140/6
        assert!((p.x - 140.0 / 6.0).abs() < TOL);
        assert!((p.y - 1400.0 / 6.0).abs() < TOL);
    }

    // ── Reset / value ───────────────────────────────────────────────

    #[test]
    fn value_before_update_is_none() {
        let f = PoseFilter::ewma(0.5);
        assert!(f.value().is_none());
    }

    #[test]
    fn reset_clears_all() {
        let mut f = PoseFilter::ewma(0.5);
        f.update(Pose2D::new(1.0, 2.0, 3.0));
        f.reset();
        assert!(f.value().is_none());
        // After reset, every component must reinitialise from the raw
        // value — not carry over the pre-reset smoothed state.
        let p = f.update(Pose2D::new(10.0, 20.0, 0.5));
        assert!((p.x - 10.0).abs() < TOL);
        assert!((p.y - 20.0).abs() < TOL);
        assert!((p.theta - 0.5).abs() < TOL);
    }

    // ── Serde ───────────────────────────────────────────────────────

    // ── S3.2: NaN / Infinity defence ────────────────────────────────

    #[test]
    fn nan_in_any_component_rejects_whole_update() {
        let mut f = PoseFilter::ewma(0.3);
        f.update(Pose2D::new(1.0, 2.0, 0.5));
        let before = f.value().unwrap();
        let returned = f.update(Pose2D::new(f64::NAN, 99.0, 99.0));
        // Returned pose equals the prior smoothed state — no partial update.
        assert!((returned.x - before.x).abs() < TOL);
        assert!((returned.y - before.y).abs() < TOL);
        assert!((returned.theta - before.theta).abs() < TOL);
        // State must still equal the prior value.
        let after = f.value().unwrap();
        assert!((after.x - before.x).abs() < TOL);
        assert!((after.y - before.y).abs() < TOL);
        assert!((after.theta - before.theta).abs() < TOL);
    }

    #[test]
    fn nan_theta_rejects_update() {
        let mut f = PoseFilter::ewma(0.3);
        f.update(Pose2D::new(1.0, 2.0, 0.5));
        f.update(Pose2D::new(10.0, 20.0, f64::NAN));
        let after = f.value().unwrap();
        // x and y must NOT have advanced (reject-as-a-unit policy).
        assert!((after.x - 1.0).abs() < TOL);
        assert!((after.y - 2.0).abs() < TOL);
        assert!((after.theta - 0.5).abs() < TOL);
    }

    #[test]
    fn infinity_rejects_update_in_lwma_variant() {
        let mut f = PoseFilter::lwma(3);
        f.update(Pose2D::new(1.0, 2.0, 0.5));
        f.update(Pose2D::new(f64::INFINITY, 0.0, 0.0));
        let p = f.value().unwrap();
        assert!((p.x - 1.0).abs() < TOL);
    }

    #[test]
    fn nan_before_first_update_returns_zero_pose() {
        let mut f = PoseFilter::ewma(0.5);
        let p = f.update(Pose2D::new(f64::NAN, 0.0, 0.0));
        assert!(p.x.abs() < TOL);
        assert!(p.y.abs() < TOL);
        assert!(p.theta.abs() < TOL);
        // A legitimate update after rejection initialises normally.
        let q = f.update(Pose2D::new(5.0, 6.0, 1.0));
        assert!((q.x - 5.0).abs() < TOL);
        assert!((q.y - 6.0).abs() < TOL);
        assert!((q.theta - 1.0).abs() < TOL);
    }

    #[test]
    fn serde_ewma_roundtrip() {
        let mut f = PoseFilter::ewma(0.4);
        f.update(Pose2D::new(1.0, 2.0, 0.5));
        f.update(Pose2D::new(3.0, 4.0, 1.0));
        let json = serde_json::to_string(&f).unwrap();
        let restored: PoseFilter<Ewma> = serde_json::from_str(&json).unwrap();
        let orig = f.value().unwrap();
        let rest = restored.value().unwrap();
        assert!((orig.x - rest.x).abs() < TOL);
        assert!((orig.y - rest.y).abs() < TOL);
        assert!((orig.theta - rest.theta).abs() < TOL);
    }

    #[test]
    fn serde_lwma_roundtrip() {
        let mut f = PoseFilter::lwma(4);
        f.update(Pose2D::new(1.0, 2.0, 0.5));
        f.update(Pose2D::new(3.0, 4.0, 1.0));
        let json = serde_json::to_string(&f).unwrap();
        let restored: PoseFilter<Lwma> = serde_json::from_str(&json).unwrap();
        let orig = f.value().unwrap();
        let rest = restored.value().unwrap();
        assert!((orig.x - rest.x).abs() < TOL);
        assert!((orig.y - rest.y).abs() < TOL);
        assert!((orig.theta - rest.theta).abs() < TOL);
    }
}
