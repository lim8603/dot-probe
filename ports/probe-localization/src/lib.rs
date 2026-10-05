//! `LocalizationPort` trait: pluggable robot localization algorithms.
//!
//! Each algorithm Port trait lives in its own crate (ADR-013);
//! implementations live under `plugins/strategies/localizations/`.
//!
//! # Design
//!
//! The robot runtime's algorithm thread (`probe-runtime`) drives a port like this:
//!
//! ```text
//! loop {
//!   port.update(&input);            // heavy computation
//!   watch_tx.send(port.output());   // publish latest result
//!   sleep(interval - elapsed);
//! }
//! ```
//!
//! Every implementation must report [`PoseQuality`] (ADR-011). Full covariance
//! is not part of this port.

use probe_device::{ImuData, ScanData, SensorHealth};
use probe_robot::Pose;
use thiserror::Error;

// ── Shared types ──────────────────────────────────────────────────────

/// Failure surfaced by a localization cycle.
///
/// [`PoseQuality`] covers estimate *confidence*, not algorithm *failure*; this
/// is the channel for a diverged or mis-fed algorithm to say so.
///
/// `#[non_exhaustive]`: ports are semver-stable API (ADR-019 §4); new
/// failure modes must not be breaking. Downstream must keep a wildcard arm.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum LocalizationError {
    /// A required input for this algorithm is absent (e.g. a scan-matching
    /// algorithm fed no scan).
    #[error("required input missing: {what}")]
    MissingInput { what: &'static str },
    /// The algorithm itself failed this cycle (diverged, numerical error,
    /// inconsistent internal state).
    #[error("localization algorithm failed: {reason}")]
    Algorithm { reason: String },
}

/// Localization confidence level (ADR-011).
///
/// Every `LocalizationPort` must report quality. Consumers (safety speed
/// limit, fleet traffic manager) use this to decide trust level without
/// requiring a full 6×6 covariance matrix.
///
/// `#[non_exhaustive]`: semver-stable ports API (ADR-019 §4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum PoseQuality {
    /// Normal tracking — position is reliable.
    Tracking,
    /// Tracking with reduced confidence (e.g., high DOP, few landmarks).
    Degraded,
    /// Position lost — cannot trust the estimate.
    Lost,
}

/// Stamped 2D pose — output of localization algorithms.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LocalizationEstimate {
    pub pose: Pose,
    /// Confidence level of this estimate (ADR-011).
    pub quality: PoseQuality,
    /// Estimated linear accuracy (meters, 1-sigma). `None` if unknown.
    pub accuracy: Option<f64>,
    /// Monotonic timestamp in milliseconds when this estimate was computed.
    pub timestamp_ms: u64,
}

/// Input provided to localization algorithms each cycle.
#[derive(Debug, Clone)]
pub struct LocalizationInput {
    /// Odometry-based pose estimate (from forward kinematics integration).
    pub odometry_pose: Pose,
    /// Latest laser/LiDAR scan data. `None` if no scanner is configured.
    pub scan: Option<ScanData>,
    /// Scanner health status. `None` if no scanner is configured.
    pub scan_health: Option<SensorHealth>,
    /// Latest IMU reading. `None` if no IMU is configured.
    pub imu: Option<ImuData>,
    /// IMU health status. `None` if no IMU is configured.
    pub imu_health: Option<SensorHealth>,
    /// Monotonic timestamp in milliseconds.
    pub timestamp_ms: u64,
}

// ── Port trait ────────────────────────────────────────────────────────

/// Port trait for localization algorithms.
///
/// Implementations: reflector triangulation and its fusion
/// (`probe-localization-reflector`), plus [`StubLocalization`].
pub trait LocalizationPort: Send + Sync {
    /// Algorithm name for diagnostics.
    fn name(&self) -> &str;

    /// Recommended update interval in milliseconds.
    fn interval_ms(&self) -> u64;

    /// Run one cycle of the localization algorithm.
    ///
    /// # Errors
    /// [`LocalizationError`] when the cycle could not run (missing input,
    /// algorithm failure). On error the previous [`output`](Self::output)
    /// stays valid — callers keep publishing the last estimate and decide
    /// their own degradation policy.
    fn update(&mut self, input: &LocalizationInput) -> Result<(), LocalizationError>;

    /// Return the latest estimate. Must be cheap (no computation).
    fn output(&self) -> LocalizationEstimate;

    /// Reset the algorithm state (e.g., after teleportation or relocalization).
    fn reset(&mut self, pose: Pose);

    /// How long the search for the first pose may take before it counts as a failure.
    ///
    /// Like loading a map, this depends on the algorithm and its map, so the algorithm
    /// says. Until then the robot is starting up, not faulted (ADR-011). A model may
    /// override it.
    fn initial_pose_timeout(&self) -> std::time::Duration {
        DEFAULT_INITIAL_POSE_TIMEOUT
    }
}

/// [`LocalizationPort::initial_pose_timeout`] for an algorithm that does not say.
pub const DEFAULT_INITIAL_POSE_TIMEOUT: std::time::Duration = std::time::Duration::from_mins(3);

// ── Stub implementation ───────────────────────────────────────────────

/// Stub localization: passes odometry through unchanged.
///
/// The robot server's `stub` localization choice; also used as a test double.
#[derive(Debug)]
pub struct StubLocalization {
    estimate: LocalizationEstimate,
}

impl StubLocalization {
    #[must_use]
    pub fn new(initial_pose: Pose) -> Self {
        Self {
            estimate: LocalizationEstimate {
                pose: initial_pose,
                quality: PoseQuality::Lost,
                accuracy: None,
                timestamp_ms: 0,
            },
        }
    }
}

impl LocalizationPort for StubLocalization {
    // RATIONALE: trait signature pins the return type to `&str` (not
    // `&'static str`), so the `"StubLocalization"` literal appears to clippy
    // as an unnecessary lifetime bound. Widening the trait would break every
    // other impl; the allow is scoped to this single stub fn.
    #[allow(clippy::unnecessary_literal_bound)]
    fn name(&self) -> &str {
        "StubLocalization"
    }
    fn interval_ms(&self) -> u64 {
        50
    }

    fn update(&mut self, input: &LocalizationInput) -> Result<(), LocalizationError> {
        self.estimate = LocalizationEstimate {
            pose: input.odometry_pose,
            quality: PoseQuality::Tracking,
            accuracy: None,
            timestamp_ms: input.timestamp_ms,
        };
        Ok(())
    }

    fn output(&self) -> LocalizationEstimate {
        self.estimate
    }

    fn reset(&mut self, pose: Pose) {
        self.estimate.pose = pose;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stub_localization_passthrough() {
        let mut loc = StubLocalization::new(Pose::ORIGIN);
        let input = LocalizationInput {
            odometry_pose: Pose::new(1.0, 2.0, 0.5),
            scan: None,
            scan_health: None,
            imu: None,
            imu_health: None,
            timestamp_ms: 100,
        };
        loc.update(&input).expect("stub update is infallible");
        let est = loc.output();
        assert_eq!(est.pose, Pose::new(1.0, 2.0, 0.5));
        assert_eq!(est.timestamp_ms, 100);
        assert!(est.accuracy.is_none());
    }

    #[test]
    fn stub_localization_reset() {
        let mut loc = StubLocalization::new(Pose::ORIGIN);
        loc.reset(Pose::new(5.0, 5.0, 1.0));
        assert_eq!(loc.output().pose, Pose::new(5.0, 5.0, 1.0));
    }

    #[test]
    fn stub_localization_name() {
        let loc = StubLocalization::new(Pose::ORIGIN);
        assert_eq!(loc.name(), "StubLocalization");
        assert_eq!(loc.interval_ms(), 50);
    }

    #[test]
    fn trait_object_safety() {
        let loc: Box<dyn LocalizationPort> = Box::new(StubLocalization::new(Pose::ORIGIN));
        assert_eq!(loc.name(), "StubLocalization");
    }
}
