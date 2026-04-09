//! Algorithm Port Traits — pluggable robot algorithms.
//!
//! Each port defines an algorithm that runs on its own thread at its own
//! cadence. The [`ControlThread`] reads only the latest output via
//! `watch` channels, decoupling the control loop frequency from algorithm
//! computation time.
//!
//! Port traits live in the domain layer (`probe-robot`) so that
//! implementations can be swapped without touching the runtime
//! infrastructure (`probe-runtime`).
//!
//! # Design
//!
//! ```text
//! AlgorithmThread<P: AlgorithmPort>
//!   loop {
//!     port.update(&input);        // heavy computation
//!     watch_tx.send(port.output()); // publish latest result
//!     sleep(interval - elapsed);
//!   }
//! ```

use crate::types::Pose;
use crate::types::VelocityCommand;
use probe_device::{ImuData, ScanData, SensorHealth};

// ── Shared types for port I/O ──────────────────────────────────────────

/// Localization confidence level (ADR-011).
///
/// Every `LocalizationPort` must report quality. Consumers (safety speed
/// limit, fleet traffic manager) use this to decide trust level without
/// requiring a full 6×6 covariance matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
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

/// Planned path segment — output of navigation algorithms.
#[derive(Debug, Clone, PartialEq)]
pub struct NavigationOutput {
    /// Target velocity command for the current cycle.
    pub velocity: VelocityCommand,
    /// Remaining path waypoints (may be empty if complete).
    pub remaining_waypoints: usize,
    /// Whether the goal has been reached.
    pub goal_reached: bool,
    /// Monotonic timestamp in milliseconds.
    pub timestamp_ms: u64,
}

/// Obstacle map update — output of perception algorithms.
#[derive(Debug, Clone, PartialEq)]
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

// ── Localization Port ──────────────────────────────────────────────────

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

/// Port trait for localization algorithms.
///
/// Implementations: reflector triangulation (TASK-035), SBRH hybrid
/// (TASK-036), 2D/3D LIO (TASK-042/043).
pub trait LocalizationPort: Send + Sync {
    /// Algorithm name for diagnostics.
    fn name(&self) -> &str;

    /// Recommended update interval in milliseconds.
    fn interval_ms(&self) -> u64;

    /// Run one cycle of the localization algorithm.
    fn update(&mut self, input: &LocalizationInput);

    /// Return the latest estimate. Must be cheap (no computation).
    fn output(&self) -> LocalizationEstimate;

    /// Reset the algorithm state (e.g., after teleportation or relocalization).
    fn reset(&mut self, pose: Pose);
}

// ── Navigation Port ────────────────────────────────────────────────────

/// Input provided to navigation algorithms each cycle.
#[derive(Debug, Clone)]
pub struct NavigationInput {
    /// Current robot pose (from localization).
    pub pose: Pose,
    /// Current robot velocity.
    pub velocity: VelocityCommand,
    /// Nearest obstacle distance (from perception). `f64::INFINITY` if none.
    pub nearest_obstacle: f64,
    /// Monotonic timestamp in milliseconds.
    pub timestamp_ms: u64,
}

/// Port trait for navigation / path planning algorithms.
///
/// Implementations: A* (TASK-030), MPPI (TASK-032), SMAC Lattice (TASK-040),
/// Node-Link graph following (TASK-033).
pub trait NavigationPort: Send + Sync {
    /// Algorithm name for diagnostics.
    fn name(&self) -> &str;

    /// Recommended update interval in milliseconds.
    fn interval_ms(&self) -> u64;

    /// Run one cycle of the navigation algorithm.
    fn update(&mut self, input: &NavigationInput);

    /// Return the latest navigation output. Must be cheap.
    fn output(&self) -> NavigationOutput;

    /// Set a new navigation goal. Returns `false` if the goal is unreachable.
    fn set_goal(&mut self, goal: Pose) -> bool;

    /// Cancel the current goal and stop planning.
    fn cancel(&mut self);

    /// Whether the algorithm has an active goal.
    fn has_goal(&self) -> bool;
}

// ── Perception Port ────────────────────────────────────────────────────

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

/// Port trait for perception / obstacle detection algorithms.
///
/// Implementations: `TraversalGrid` (TASK-029), safety scanner zones (MS-010).
pub trait PerceptionPort: Send + Sync {
    /// Algorithm name for diagnostics.
    fn name(&self) -> &str;

    /// Recommended update interval in milliseconds.
    fn interval_ms(&self) -> u64;

    /// Run one cycle of the perception algorithm.
    fn update(&mut self, input: &PerceptionInput);

    /// Return the latest perception output. Must be cheap.
    fn output(&self) -> PerceptionOutput;
}

// ── Stub implementations ───────────────────────────────────────────────

/// Stub localization — passes through odometry unchanged.
///
/// Used until a real localization algorithm is implemented (TASK-035+).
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
    #[allow(clippy::unnecessary_literal_bound)]
    fn name(&self) -> &str { "StubLocalization" }
    fn interval_ms(&self) -> u64 { 50 }

    fn update(&mut self, input: &LocalizationInput) {
        self.estimate = LocalizationEstimate {
            pose: input.odometry_pose,
            quality: PoseQuality::Tracking,
            accuracy: None,
            timestamp_ms: input.timestamp_ms,
        };
    }

    fn output(&self) -> LocalizationEstimate {
        self.estimate
    }

    fn reset(&mut self, pose: Pose) {
        self.estimate.pose = pose;
    }
}

/// Stub navigation — returns zero velocity (no planning).
///
/// Used until a real planner is implemented (TASK-030+).
#[derive(Debug)]
pub struct StubNavigation {
    out: NavigationOutput,
}

impl StubNavigation {
    #[must_use]
    pub fn new() -> Self {
        Self {
            out: NavigationOutput {
                velocity: VelocityCommand::ZERO,
                remaining_waypoints: 0,
                goal_reached: false,
                timestamp_ms: 0,
            },
        }
    }
}

impl Default for StubNavigation {
    fn default() -> Self { Self::new() }
}

impl NavigationPort for StubNavigation {
    #[allow(clippy::unnecessary_literal_bound)]
    fn name(&self) -> &str { "StubNavigation" }
    fn interval_ms(&self) -> u64 { 100 }

    fn update(&mut self, input: &NavigationInput) {
        self.out.timestamp_ms = input.timestamp_ms;
    }

    fn output(&self) -> NavigationOutput {
        self.out.clone()
    }

    fn set_goal(&mut self, _goal: Pose) -> bool { false }
    fn cancel(&mut self) {
        self.out.velocity = VelocityCommand::ZERO;
        self.out.goal_reached = false;
    }
    fn has_goal(&self) -> bool { false }
}

/// Stub perception — reports no obstacles.
///
/// Used until sensor interfaces are implemented (TASK-034+).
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
    fn default() -> Self { Self::new() }
}

impl PerceptionPort for StubPerception {
    #[allow(clippy::unnecessary_literal_bound)]
    fn name(&self) -> &str { "StubPerception" }
    fn interval_ms(&self) -> u64 { 100 }

    fn update(&mut self, input: &PerceptionInput) {
        self.out.timestamp_ms = input.timestamp_ms;
    }

    fn output(&self) -> PerceptionOutput {
        self.out.clone()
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
        loc.update(&input);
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
    fn stub_navigation_no_goal() {
        let nav = StubNavigation::new();
        assert!(!nav.has_goal());
        assert!(nav.output().velocity.is_stopped());
        assert!(!nav.output().goal_reached);
    }

    #[test]
    fn stub_navigation_set_goal_rejected() {
        let mut nav = StubNavigation::new();
        assert!(!nav.set_goal(Pose::new(10.0, 10.0, 0.0)));
        assert!(!nav.has_goal());
    }

    #[test]
    fn stub_navigation_cancel() {
        let mut nav = StubNavigation::new();
        nav.cancel();
        assert!(nav.output().velocity.is_stopped());
    }

    #[test]
    fn stub_navigation_update_timestamp() {
        let mut nav = StubNavigation::new();
        let input = NavigationInput {
            pose: Pose::ORIGIN,
            velocity: VelocityCommand::ZERO,
            nearest_obstacle: f64::INFINITY,
            timestamp_ms: 500,
        };
        nav.update(&input);
        assert_eq!(nav.output().timestamp_ms, 500);
    }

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
        per.update(&input);
        assert_eq!(per.output().timestamp_ms, 250);
    }

    #[test]
    fn stub_perception_name() {
        let per = StubPerception::new();
        assert_eq!(per.name(), "StubPerception");
        assert_eq!(per.interval_ms(), 100);
    }

    // Verify traits are object-safe (can be used as dyn)
    #[test]
    fn trait_object_safety() {
        let loc: Box<dyn LocalizationPort> = Box::new(StubLocalization::new(Pose::ORIGIN));
        assert_eq!(loc.name(), "StubLocalization");

        let nav: Box<dyn NavigationPort> = Box::new(StubNavigation::new());
        assert_eq!(nav.name(), "StubNavigation");

        let per: Box<dyn PerceptionPort> = Box::new(StubPerception::new());
        assert_eq!(per.name(), "StubPerception");
    }
}
