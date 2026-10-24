//! `PerceptionPort` trait: pluggable robot perception / obstacle detection algorithms.
//!
//! Each algorithm Port trait lives in its own crate (ADR-013);
//! implementations live under `plugins/strategies/perceptions/`.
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

use probe_device::{ScanData, SensorHealth};
use probe_robot::Pose;
use thiserror::Error;

// ── Shared types ──────────────────────────────────────────────────────

/// Failure surfaced by a perception cycle.
///
/// `#[non_exhaustive]`: ports are semver-stable API (ADR-019 §4); new
/// failure modes must not be breaking. Downstream must keep a wildcard arm.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum PerceptionError {
    /// A required input for this algorithm is absent.
    #[error("required input missing: {what}")]
    MissingInput { what: &'static str },
    /// The algorithm itself failed this cycle.
    #[error("perception algorithm failed: {reason}")]
    Algorithm { reason: String },
}

/// Obstacle map update — output of perception algorithms.
///
/// The robot slows to its Caution grade while an output shows a target: the path
/// blocked, or any `nearest_obstacle` short of infinity. An algorithm therefore reports
/// only what should make the robot careful, not every surface in its sight. See ADR-079.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PerceptionOutput {
    /// Nearest obstacle distance in meters. `f64::INFINITY` if none detected.
    pub nearest_obstacle: f64,
    /// Nearest obstacle bearing in radians relative to robot heading.
    pub obstacle_bearing: f64,
    /// Whether the current path is blocked.
    pub path_blocked: bool,
    /// Monotonic timestamp in milliseconds.
    pub timestamp_ms: u64,
}

/// Input provided to perception algorithms each cycle.
#[derive(Debug, Clone)]
pub struct PerceptionInput {
    /// Current robot pose (from localization).
    pub pose: Pose,
    /// Latest laser/LiDAR scan data for obstacle detection. `None` if no scanner.
    pub scan: Option<ScanData>,
    /// Scanner health status. `None` if no scanner is configured.
    pub scan_health: Option<SensorHealth>,
    /// Monotonic timestamp in milliseconds.
    pub timestamp_ms: u64,
}

// ── Port trait ────────────────────────────────────────────────────────

/// Port trait for perception / obstacle detection algorithms.
///
/// The only implementation is [`StubPerception`]. `TraversalGrid`
/// (`probe-perception-traversal-grid`) is the perception cost grid but does
/// not implement this trait.
pub trait PerceptionPort: Send + Sync {
    /// Algorithm name for diagnostics.
    fn name(&self) -> &str;

    /// Recommended update interval in milliseconds.
    fn interval_ms(&self) -> u64;

    /// Run one cycle of the perception algorithm.
    ///
    /// # Errors
    /// [`PerceptionError`] when the cycle could not run. On error the
    /// previous [`output`](Self::output) stays valid.
    fn update(&mut self, input: &PerceptionInput) -> Result<(), PerceptionError>;

    /// Return the latest perception output. Must be cheap.
    fn output(&self) -> PerceptionOutput;
}

// ── Stub implementation ───────────────────────────────────────────────

/// Stub perception: reports no obstacles.
///
/// The robot server's `stub` perception choice; also used as a test double.
#[derive(Debug)]
pub struct StubPerception {
    out: PerceptionOutput,
}

impl StubPerception {
    #[must_use]
    pub fn new() -> Self {
        Self {
            out: PerceptionOutput {
                nearest_obstacle: f64::INFINITY,
                obstacle_bearing: 0.0,
                path_blocked: false,
                timestamp_ms: 0,
            },
        }
    }
}

impl Default for StubPerception {
    fn default() -> Self {
        Self::new()
    }
}

impl PerceptionPort for StubPerception {
    // RATIONALE: trait signature pins the return type to `&str` (not
    // `&'static str`), so the `"StubPerception"` literal appears to clippy
    // as an unnecessary lifetime bound. Widening the trait would break every
    // other impl; the allow is scoped to this single stub fn.
    #[allow(clippy::unnecessary_literal_bound)]
    fn name(&self) -> &str {
        "StubPerception"
    }
    fn interval_ms(&self) -> u64 {
        100
    }

    fn update(&mut self, input: &PerceptionInput) -> Result<(), PerceptionError> {
        self.out.timestamp_ms = input.timestamp_ms;
        Ok(())
    }

    fn output(&self) -> PerceptionOutput {
        self.out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stub_perception_no_obstacles() {
        let per = StubPerception::new();
        let out = per.output();
        assert!(out.nearest_obstacle.is_infinite());
        assert!(!out.path_blocked);
    }

    #[test]
    fn stub_perception_update_timestamp() {
        let mut per = StubPerception::new();
        let input = PerceptionInput {
            pose: Pose::ORIGIN,
            scan: None,
            scan_health: None,
            timestamp_ms: 250,
        };
        per.update(&input).expect("stub update is infallible");
        assert_eq!(per.output().timestamp_ms, 250);
    }

    #[test]
    fn stub_perception_name() {
        let per = StubPerception::new();
        assert_eq!(per.name(), "StubPerception");
        assert_eq!(per.interval_ms(), 100);
    }

    #[test]
    fn trait_object_safety() {
        let per: Box<dyn PerceptionPort> = Box::new(StubPerception::new());
        assert_eq!(per.name(), "StubPerception");
    }
}
