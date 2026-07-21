//! `NavigationPort` trait — pluggable robot navigation/path planning algorithms.
//!
//! Per ADR-013, each Port trait lives in its own `core/probe-{slot}/`
//! crate. Implementations live under `algorithms/navigations/probe-navigation-{name}/`.
//!
//! # Design
//!
//! ```text
//! AlgorithmThread<P: NavigationPort>
//!   loop {
//!     port.update(&input);            // heavy computation
//!     watch_tx.send(port.output());   // publish latest result
//!     sleep(interval - elapsed);
//!   }
//! ```

use probe_robot::{Pose, VelocityCommand};
use thiserror::Error;

// ── Shared types ──────────────────────────────────────────────────────

/// Failure surfaced by a navigation cycle or goal command (TASK-152 ③ —
/// `set_goal → bool` lost the rejection reason; this carries it).
///
/// `#[non_exhaustive]`: ports are semver-stable API (ADR-019 §4) — new
/// failure modes must not be breaking. Downstream must keep a wildcard arm.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum NavigationError {
    /// The goal cannot be reached from the current state (no planner, no
    /// route loaded, target outside the drivable space).
    #[error("goal unreachable: {reason}")]
    GoalUnreachable { reason: String },
    /// A required input for this algorithm is absent.
    #[error("required input missing: {what}")]
    MissingInput { what: &'static str },
    /// The algorithm itself failed this cycle.
    #[error("navigation algorithm failed: {reason}")]
    Algorithm { reason: String },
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

// ── Port trait ────────────────────────────────────────────────────────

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
    ///
    /// # Errors
    /// [`NavigationError`] when the cycle could not run. On error the
    /// previous [`output`](Self::output) stays valid — callers keep the last
    /// command (or stop) per their own degradation policy.
    fn update(&mut self, input: &NavigationInput) -> Result<(), NavigationError>;

    /// Return the latest navigation output. Must be cheap.
    fn output(&self) -> NavigationOutput;

    /// Set a new navigation goal.
    ///
    /// # Errors
    /// [`NavigationError::GoalUnreachable`] (with the reason — TASK-152 ③,
    /// OQ-DM-002) when the implementation cannot accept the goal.
    fn set_goal(&mut self, goal: Pose) -> Result<(), NavigationError>;

    /// Cancel the current goal and stop planning.
    fn cancel(&mut self);

    /// Whether the algorithm has an active goal.
    fn has_goal(&self) -> bool;
}

// ── Stub implementation ───────────────────────────────────────────────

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
    fn default() -> Self {
        Self::new()
    }
}

impl NavigationPort for StubNavigation {
    // RATIONALE: trait signature pins the return type to `&str` (not
    // `&'static str`), so the `"StubNavigation"` literal appears to clippy
    // as an unnecessary lifetime bound. Widening the trait would break every
    // other impl; the allow is scoped to this single stub fn.
    #[allow(clippy::unnecessary_literal_bound)]
    fn name(&self) -> &str {
        "StubNavigation"
    }
    fn interval_ms(&self) -> u64 {
        100
    }

    fn update(&mut self, input: &NavigationInput) -> Result<(), NavigationError> {
        self.out.timestamp_ms = input.timestamp_ms;
        Ok(())
    }

    fn output(&self) -> NavigationOutput {
        self.out.clone()
    }

    fn set_goal(&mut self, _goal: Pose) -> Result<(), NavigationError> {
        Err(NavigationError::GoalUnreachable {
            reason: "stub navigation has no planner".to_owned(),
        })
    }
    fn cancel(&mut self) {
        self.out.velocity = VelocityCommand::ZERO;
        self.out.goal_reached = false;
    }
    fn has_goal(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(matches!(
            nav.set_goal(Pose::new(10.0, 10.0, 0.0)),
            Err(NavigationError::GoalUnreachable { .. })
        ));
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
        nav.update(&input).expect("stub update is infallible");
        assert_eq!(nav.output().timestamp_ms, 500);
    }

    #[test]
    fn trait_object_safety() {
        let nav: Box<dyn NavigationPort> = Box::new(StubNavigation::new());
        assert_eq!(nav.name(), "StubNavigation");
    }
}
