//! Node-Link graph follower — 5-Node sliding window.
//!
//! Tier 1 robot-side executor: takes the node sequence the Fleet assigned,
//! follows it through a 5-Node window, decides each junction's transition
//! (stop / decelerate / continue), and reports link progress.
//!
//! # 5-Node Window
//!
//! ```text
//! [Passed] ─link→ [Target] ─link→ [Next] ─link→ [Lookahead1] ─link→ [Lookahead2]
//!    0               1              2              3                  4
//! ```
//!
//! # Link Progress (fleet report)
//!
//! Projects the robot position onto the current link to get progress
//! (0.0–1.0) and the node state (`Approaching` / `OnNode` / `Departed`). A report
//! is due only when progress moved by at least `progress_report_interval`
//! (default 10%) or the robot is near the target node, which bounds the
//! message rate.
//!
//! See ADR-009 (Tier 1) and `docs/algorithms/mppi-local-planner.md` §1.

use probe_math::normalize_angle;
use probe_navigation::{NavigationError, NavigationInput, NavigationOutput, NavigationPort};
use probe_robot::{Pose, VelocityCommand, Waypoint};

// ── Configuration ─────────────────────────────────────────────────────

/// Configuration for the Node-Link follower.
#[derive(Debug, Clone)]
pub struct NodeLinkConfig {
    /// Link progress report interval (0.0~1.0). Default: 0.1 (10%).
    pub progress_report_interval: f64,
    /// Distance threshold for `Approaching` state (meters). Default: 0.5.
    pub approach_radius: f64,
    /// Distance threshold for `OnNode` / arrival (meters). Default: 0.05.
    pub arrival_radius: f64,
    /// Angle threshold for "continuous drive" between links (radians).
    /// Below this, the robot can traverse without stopping. Default: 15°.
    pub continuous_angle_threshold: f64,
    /// Angle threshold for "decelerate" between links (radians).
    /// Between continuous and this, slow down. Above this, stop. Default: 45°.
    pub decelerate_angle_threshold: f64,
}

impl Default for NodeLinkConfig {
    fn default() -> Self {
        Self {
            progress_report_interval: 0.1,
            approach_radius: 0.5,
            arrival_radius: 0.05,
            continuous_angle_threshold: 15.0_f64.to_radians(),
            decelerate_angle_threshold: 45.0_f64.to_radians(),
        }
    }
}

// ── Node State ────────────────────────────────────────────────────────

/// Occupancy state of the robot relative to a node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeState {
    /// Heading toward the node, within approach radius.
    Approaching,
    /// On the node (within arrival radius).
    OnNode,
    /// Outside the approach radius: in transit on the link.
    Departed,
}

// ── Transition Mode ───────────────────────────────────────────────────

/// How the robot should transition between consecutive links.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransitionMode {
    /// Angle is small — drive through without stopping.
    Continuous,
    /// Moderate angle — slow down through the node.
    Decelerate,
    /// Large angle — stop at node, then re-orient.
    StopAndTurn,
}

// ── Link Progress ─────────────────────────────────────────────────────

/// Real-time position on the current link, reported to fleet management.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LinkProgress {
    /// Progress along the current link (0.0 = at `from`, 1.0 = at `to`).
    pub progress: f64,
    /// Remaining distance to the next node (meters).
    pub remaining_distance: f64,
    /// Total link length (meters).
    pub link_length: f64,
    /// Node occupancy state for the target node.
    pub node_state: NodeState,
    /// Transition mode for the upcoming node junction.
    pub transition: TransitionMode,
}

impl Default for LinkProgress {
    fn default() -> Self {
        Self {
            progress: 0.0,
            remaining_distance: 0.0,
            link_length: 0.0,
            node_state: NodeState::Departed,
            transition: TransitionMode::StopAndTurn,
        }
    }
}

// ── Route Node (lightweight copy for the window) ──────────────────────

/// Minimal node data stored in the sliding window (map frame; m, m, rad).
#[derive(Debug, Clone)]
pub struct WindowNode {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub theta: f64,
}

impl WindowNode {
    /// Creates a window node.
    pub fn new(id: impl Into<String>, x: f64, y: f64, theta: f64) -> Self {
        Self {
            id: id.into(),
            x,
            y,
            theta,
        }
    }

    /// The node as a pose.
    #[must_use]
    pub fn pose(&self) -> Pose {
        Pose::new(self.x, self.y, self.theta)
    }
}

// ── Node Window ───────────────────────────────────────────────────────

/// Number of slots in [`NodeWindow`].
const WINDOW_SIZE: usize = 5;

/// 5-Node sliding window over the route.
///
/// ```text
/// [0:Passed] → [1:Target] → [2:Next] → [3:Lookahead1] → [4:Lookahead2]
/// ```
#[derive(Debug, Clone)]
pub struct NodeWindow {
    nodes: [Option<WindowNode>; WINDOW_SIZE],
}

impl NodeWindow {
    fn empty() -> Self {
        Self {
            nodes: [const { None }; WINDOW_SIZE],
        }
    }

    /// Builds the window from a route around `cursor`, the index of the
    /// current target node. At `cursor == 0` the Passed slot stays empty.
    fn from_route(route: &[WindowNode], cursor: usize) -> Self {
        let mut w = Self::empty();
        if cursor == 0 {
            // No passed node — Target at slot [1].
            for i in 0..WINDOW_SIZE - 1 {
                let idx = i;
                if idx < route.len() {
                    w.nodes[i + 1] = Some(route[idx].clone());
                }
            }
        } else {
            // Normal: Passed = cursor-1, Target = cursor, ...
            let start = cursor - 1;
            for (i, idx) in (start..).take(WINDOW_SIZE).enumerate() {
                if idx < route.len() {
                    w.nodes[i] = Some(route[idx].clone());
                }
            }
        }
        w
    }

    /// The node just passed (behind the robot).
    #[must_use]
    pub fn passed(&self) -> Option<&WindowNode> {
        self.nodes[0].as_ref()
    }
    /// The node the robot is currently heading toward.
    #[must_use]
    pub fn target(&self) -> Option<&WindowNode> {
        self.nodes[1].as_ref()
    }
    /// The node after the current target.
    #[must_use]
    pub fn next(&self) -> Option<&WindowNode> {
        self.nodes[2].as_ref()
    }
    /// Lookahead node N (0-indexed: 0 = third ahead, 1 = fourth ahead).
    #[must_use]
    pub fn lookahead(&self, n: usize) -> Option<&WindowNode> {
        self.nodes.get(3 + n).and_then(|o| o.as_ref())
    }
}

// ── NodeLinkFollower ──────────────────────────────────────────────────

/// Core node-link following logic.
///
/// Manages the 5-Node window, computes link progress, and determines
/// segment transition behavior. Decoupled from `NavigationPort` for
/// testability.
pub struct NodeLinkFollower {
    config: NodeLinkConfig,
    route: Vec<WindowNode>,
    /// Index of the current target node in `route`.
    cursor: usize,
    window: NodeWindow,
    progress: LinkProgress,
    /// Last reported progress (for throttling).
    last_reported_progress: f64,
    /// Whether the route is complete.
    finished: bool,
    /// True until the robot first arrives at a node.
    first_visit: bool,
}

impl NodeLinkFollower {
    /// Creates a follower with no route (already finished).
    #[must_use]
    pub fn new(config: NodeLinkConfig) -> Self {
        Self {
            config,
            route: Vec::new(),
            cursor: 0,
            window: NodeWindow::empty(),
            progress: LinkProgress::default(),
            last_reported_progress: 0.0,
            finished: true,
            first_visit: true,
        }
    }

    /// Sets a new route (nodes to follow in order). The first node is taken as
    /// the start, so the first target is the second node; a route of fewer
    /// than two nodes is finished at once.
    pub fn set_route(&mut self, route: Vec<WindowNode>) {
        self.route = route;
        self.cursor = usize::from(self.route.len() > 1);
        self.finished = self.route.len() < 2;
        self.first_visit = true;
        self.last_reported_progress = 0.0;
        self.rebuild_window();
        self.progress = LinkProgress::default();
    }

    /// Remaining nodes to visit (excluding already-passed nodes).
    #[must_use]
    pub fn remaining_count(&self) -> usize {
        if self.finished {
            0
        } else {
            self.route.len().saturating_sub(self.cursor)
        }
    }

    /// Updates with the current robot pose and advances on arrival. Returns
    /// `true` if progress should be reported.
    pub fn update(&mut self, pose: &Pose) -> bool {
        if self.finished || self.route.len() < 2 {
            return false;
        }

        let target = match self.window.target() {
            Some(n) => n.clone(),
            None => return false,
        };

        let dist_to_target = distance(pose.x, pose.y, target.x, target.y);

        // Update node state.
        let node_state = if dist_to_target < self.config.arrival_radius {
            NodeState::OnNode
        } else if dist_to_target < self.config.approach_radius {
            NodeState::Approaching
        } else {
            NodeState::Departed // in transit on the link
        };

        // Compute link progress (projection onto Passed→Target segment).
        let (progress, link_length) = if let Some(from) = self.window.passed() {
            let ll = distance(from.x, from.y, target.x, target.y);
            if ll > 1e-9 {
                let dx = target.x - from.x;
                let dy = target.y - from.y;
                let px = pose.x - from.x;
                let py = pose.y - from.y;
                let t = (px * dx + py * dy) / (ll * ll);
                (t.clamp(0.0, 1.0), ll)
            } else {
                (1.0, 0.0)
            }
        } else {
            // No passed node (at route start) — use distance to target.
            let first_target = &self.route[self.cursor];
            let ll = distance(pose.x, pose.y, first_target.x, first_target.y);
            (0.0, ll)
        };

        // Transition mode for upcoming junction.
        let transition = self.compute_transition();

        self.progress = LinkProgress {
            progress,
            remaining_distance: link_length * (1.0 - progress),
            link_length,
            node_state,
            transition,
        };

        // Arrival: advance window.
        if node_state == NodeState::OnNode {
            self.advance();
        }

        // Throttle: report if progress changed by >= interval, or near the node.
        let should_report = (progress - self.last_reported_progress).abs()
            >= self.config.progress_report_interval
            || node_state == NodeState::OnNode
            || node_state == NodeState::Approaching;

        if should_report {
            self.last_reported_progress = progress;
        }
        should_report
    }

    /// Current link progress.
    #[must_use]
    pub fn link_progress(&self) -> &LinkProgress {
        &self.progress
    }

    /// Current 5-Node window.
    #[must_use]
    pub fn window(&self) -> &NodeWindow {
        &self.window
    }

    /// Whether the route is fully traversed.
    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.finished
    }

    /// Current target node (convenience).
    #[must_use]
    pub fn target_waypoint(&self) -> Option<Waypoint> {
        self.window.target().map(|n| Waypoint::new(n.x, n.y))
    }

    /// Current target pose.
    #[must_use]
    pub fn target_pose(&self) -> Option<Pose> {
        self.window.target().map(WindowNode::pose)
    }

    // ── Private ───────────────────────────────────────────────────────

    fn advance(&mut self) {
        if self.cursor + 1 >= self.route.len() {
            self.finished = true;
            return;
        }
        self.cursor += 1;
        self.first_visit = false;
        self.last_reported_progress = 0.0;
        self.rebuild_window();
    }

    fn rebuild_window(&mut self) {
        self.window = NodeWindow::from_route(&self.route, self.cursor);
    }

    fn compute_transition(&self) -> TransitionMode {
        // Until the first arrival the robot has not been seen on the route, so
        // it may not be on the incoming link yet: safe default.
        if self.first_visit {
            return TransitionMode::StopAndTurn;
        }
        let Some(target) = self.window.target() else {
            return TransitionMode::StopAndTurn;
        };
        let Some(next) = self.window.next() else {
            return TransitionMode::StopAndTurn; // end of route
        };
        let Some(passed) = self.window.passed() else {
            return TransitionMode::StopAndTurn; // no prior segment — safe default
        };

        // Angle between incoming link (Passed→Target) and outgoing link (Target→Next).
        let in_angle = (target.y - passed.y).atan2(target.x - passed.x);
        let out_angle = (next.y - target.y).atan2(next.x - target.x);
        let bend = normalize_angle(out_angle - in_angle).abs();

        if bend < self.config.continuous_angle_threshold {
            TransitionMode::Continuous
        } else if bend < self.config.decelerate_angle_threshold {
            TransitionMode::Decelerate
        } else {
            TransitionMode::StopAndTurn
        }
    }
}

// ── NodeLinkNavigator (NavigationPort) ────────────────────────────────

/// Node-Link based [`NavigationPort`] implementation.
///
/// Follows a pre-resolved route of nodes and reports link progress. Velocity
/// comes from a simple proportional drive toward the target node, scaled by
/// the transition mode; it does not avoid obstacles.
pub struct NodeLinkNavigator {
    follower: NodeLinkFollower,
    last_output: NavigationOutput,
    goal: Option<Pose>,
}

impl NodeLinkNavigator {
    /// Creates a navigator with no route.
    #[must_use]
    pub fn new(config: NodeLinkConfig) -> Self {
        Self {
            follower: NodeLinkFollower::new(config),
            last_output: NavigationOutput {
                velocity: VelocityCommand::ZERO,
                remaining_waypoints: 0,
                goal_reached: false,
                timestamp_ms: 0,
            },
            goal: None,
        }
    }

    /// Sets the route to follow; its last node becomes the goal.
    pub fn set_route(&mut self, route: Vec<WindowNode>) {
        if let Some(last) = route.last() {
            self.goal = Some(last.pose());
        }
        self.follower.set_route(route);
        self.last_output.goal_reached = false;
    }

    /// Access the follower for progress/window queries.
    #[must_use]
    pub fn follower(&self) -> &NodeLinkFollower {
        &self.follower
    }

    /// Current link progress (for fleet reporting).
    #[must_use]
    pub fn link_progress(&self) -> &LinkProgress {
        self.follower.link_progress()
    }
}

impl NavigationPort for NodeLinkNavigator {
    fn name(&self) -> &'static str {
        "NodeLinkNavigator"
    }

    fn interval_ms(&self) -> u64 {
        50
    }

    fn update(&mut self, input: &NavigationInput) -> Result<(), NavigationError> {
        self.follower.update(&input.pose);

        if self.follower.is_finished() {
            self.last_output = NavigationOutput {
                velocity: VelocityCommand::ZERO,
                remaining_waypoints: 0,
                goal_reached: true,
                timestamp_ms: input.timestamp_ms,
            };
            return Ok(());
        }

        // Proportional drive toward the current target, no obstacle avoidance.
        let cmd = if let Some(target) = self.follower.target_pose() {
            let dx = target.x - input.pose.x;
            let dy = target.y - input.pose.y;
            let dist = (dx * dx + dy * dy).sqrt();
            let angle_to_target = dy.atan2(dx);
            let angle_err = normalize_angle(angle_to_target - input.pose.theta);

            // Speed modulation based on transition mode.
            let speed_factor = match self.follower.link_progress().transition {
                TransitionMode::Continuous => 1.0,
                TransitionMode::Decelerate => 0.5,
                TransitionMode::StopAndTurn => {
                    if self.follower.link_progress().node_state == NodeState::Approaching {
                        0.3
                    } else {
                        0.5
                    }
                }
            };

            let linear = (dist * 2.0).min(1.0) * speed_factor;
            let angular = (angle_err * 2.0).clamp(-2.0, 2.0);
            VelocityCommand::new(linear, angular)
        } else {
            VelocityCommand::ZERO
        };

        let remaining = self.follower.remaining_count();

        self.last_output = NavigationOutput {
            velocity: cmd,
            remaining_waypoints: remaining,
            goal_reached: false,
            timestamp_ms: input.timestamp_ms,
        };
        Ok(())
    }

    fn output(&self) -> NavigationOutput {
        self.last_output.clone()
    }

    fn set_goal(&mut self, goal: Pose) -> Result<(), NavigationError> {
        self.goal = Some(goal);
        // A goal alone is not enough: the route must already be loaded via
        // set_route().
        if self.follower.is_finished() {
            return Err(NavigationError::GoalUnreachable {
                reason: "no route loaded — call set_route() before set_goal()".to_owned(),
            });
        }
        Ok(())
    }

    fn cancel(&mut self) {
        self.goal = None;
        self.follower.set_route(Vec::new());
        self.last_output.velocity = VelocityCommand::ZERO;
        self.last_output.goal_reached = false;
    }

    fn has_goal(&self) -> bool {
        self.goal.is_some() && !self.follower.is_finished()
    }
}

// ── Utilities ─────────────────────────────────────────────────────────

fn distance(x1: f64, y1: f64, x2: f64, y2: f64) -> f64 {
    ((x2 - x1).powi(2) + (y2 - y1).powi(2)).sqrt()
}

// ══════════════════════════════════════════════════════════════════════
// Tests
// ══════════════════════════════════════════════════════════════════════

#[cfg(test)]
mod tests {
    use super::*;

    fn make_route() -> Vec<WindowNode> {
        vec![
            WindowNode::new("N1", 0.0, 0.0, 0.0),
            WindowNode::new("N2", 2.0, 0.0, 0.0),
            WindowNode::new("N3", 4.0, 0.0, 0.0),
            WindowNode::new("N4", 6.0, 0.0, 0.0),
            WindowNode::new("N5", 8.0, 0.0, 0.0),
        ]
    }

    fn make_angled_route() -> Vec<WindowNode> {
        // A → B straight, B → C turns 90°.
        vec![
            WindowNode::new("A", 0.0, 0.0, 0.0),
            WindowNode::new("B", 2.0, 0.0, 0.0),
            WindowNode::new("C", 2.0, 2.0, std::f64::consts::FRAC_PI_2),
        ]
    }

    // ── NodeWindow tests ──────────────────────────────────────────────

    #[test]
    fn window_accessors() {
        let route = make_route();
        let w = NodeWindow::from_route(&route, 2); // Target = N3
        assert_eq!(w.passed().unwrap().id, "N2");
        assert_eq!(w.target().unwrap().id, "N3");
        assert_eq!(w.next().unwrap().id, "N4");
        assert_eq!(w.lookahead(0).unwrap().id, "N5");
        assert!(w.lookahead(1).is_none());
    }

    #[test]
    fn window_at_start() {
        let route = make_route();
        let w = NodeWindow::from_route(&route, 1); // Target = N2
        // cursor=1 → Passed slot has route[0]=N1 (for progress calculation).
        assert_eq!(w.passed().unwrap().id, "N1");
        assert_eq!(w.target().unwrap().id, "N2");
    }

    #[test]
    fn window_at_end() {
        let route = make_route();
        let w = NodeWindow::from_route(&route, 4); // Target = N5
        assert_eq!(w.target().unwrap().id, "N5");
        assert!(w.next().is_none());
    }

    // ── NodeLinkFollower tests ────────────────────────────────────────

    #[test]
    fn follower_straight_line_progress() {
        let mut f = NodeLinkFollower::new(NodeLinkConfig::default());
        f.set_route(make_route());

        // Robot at midpoint of N1→N2 (1.0, 0.0).
        let pose = Pose::new(1.0, 0.0, 0.0);
        f.update(&pose);

        let p = f.link_progress();
        assert!(
            (p.progress - 0.5).abs() < 0.1,
            "should be ~50%, got {}",
            p.progress
        );
        assert!((p.remaining_distance - 1.0).abs() < 0.1);
        assert!((p.link_length - 2.0).abs() < 0.1);
    }

    #[test]
    fn follower_arrival_advances_window() {
        let mut f = NodeLinkFollower::new(NodeLinkConfig::default());
        f.set_route(make_route());

        // Arrive at N2.
        f.update(&Pose::new(2.0, 0.0, 0.0));
        assert!(!f.is_finished());

        // Target should have advanced to N3.
        assert_eq!(f.window().target().unwrap().id, "N3");
    }

    #[test]
    fn follower_completes_route() {
        let mut f = NodeLinkFollower::new(NodeLinkConfig::default());
        let route = vec![
            WindowNode::new("A", 0.0, 0.0, 0.0),
            WindowNode::new("B", 1.0, 0.0, 0.0),
        ];
        f.set_route(route);

        // Arrive at B.
        f.update(&Pose::new(1.0, 0.0, 0.0));
        assert!(f.is_finished());
    }

    #[test]
    fn follower_transition_first_visit_is_safe() {
        let mut f = NodeLinkFollower::new(NodeLinkConfig::default());
        // Before the first arrival no incoming link has been driven → safe
        // default StopAndTurn.
        f.set_route(make_route());
        f.update(&Pose::new(0.5, 0.0, 0.0));
        assert_eq!(f.link_progress().transition, TransitionMode::StopAndTurn);
    }

    #[test]
    fn follower_transition_continuous_after_advance() {
        let mut f = NodeLinkFollower::new(NodeLinkConfig::default());
        // Straight line: after arriving at first node, transitions become Continuous.
        f.set_route(make_route());
        f.update(&Pose::new(2.0, 0.0, 0.0)); // arrive at N2 → advance to N3
        f.update(&Pose::new(2.5, 0.0, 0.0)); // in transit to N3
        assert_eq!(f.link_progress().transition, TransitionMode::Continuous);
    }

    #[test]
    fn follower_transition_stop_and_turn() {
        let mut f = NodeLinkFollower::new(NodeLinkConfig::default());
        // A → B → C → D straight, then a 90° turn at D toward E.
        f.set_route(vec![
            WindowNode::new("A", 0.0, 0.0, 0.0),
            WindowNode::new("B", 1.0, 0.0, 0.0),
            WindowNode::new("C", 2.0, 0.0, 0.0),
            WindowNode::new("D", 3.0, 0.0, 0.0),
            WindowNode::new("E", 3.0, 2.0, std::f64::consts::FRAC_PI_2),
        ]);

        // Arriving at B ends the first visit; the bends below come from geometry.
        f.update(&Pose::new(1.0, 0.0, 0.0));
        f.update(&Pose::new(1.5, 0.0, 0.0)); // B → C, straight on through C
        assert_ne!(f.link_progress().transition, TransitionMode::StopAndTurn);

        f.update(&Pose::new(2.0, 0.0, 0.0)); // arrive at C
        f.update(&Pose::new(2.5, 0.0, 0.0)); // C → D, 90° turn at D
        assert_eq!(
            f.link_progress().transition,
            TransitionMode::StopAndTurn,
            "90° bend should be StopAndTurn"
        );
    }

    #[test]
    fn follower_progress_report_throttle() {
        let mut f = NodeLinkFollower::new(NodeLinkConfig {
            progress_report_interval: 0.1,
            ..NodeLinkConfig::default()
        });
        f.set_route(make_route()); // N1(0,0) → N2(2,0), link_length=2m

        // 5% progress — below the 10% threshold.
        assert!(!f.update(&Pose::new(0.1, 0.0, 0.0)), "5% must not report");
        // 15% progress — crossed 10% since the last report (0%).
        assert!(f.update(&Pose::new(0.3, 0.0, 0.0)), "15% must report");
        // 20% progress — only 5% past the last report (15%).
        assert!(!f.update(&Pose::new(0.4, 0.0, 0.0)), "20% must not report");
    }

    #[test]
    fn follower_node_state_approaching() {
        let mut f = NodeLinkFollower::new(NodeLinkConfig {
            approach_radius: 0.5,
            arrival_radius: 0.05,
            ..NodeLinkConfig::default()
        });
        f.set_route(make_route()); // Target = N2(2,0)

        // 0.3m from N2 — should be Approaching.
        f.update(&Pose::new(1.7, 0.0, 0.0));
        assert_eq!(f.link_progress().node_state, NodeState::Approaching);
    }

    #[test]
    fn follower_empty_route_is_finished() {
        let mut f = NodeLinkFollower::new(NodeLinkConfig::default());
        f.set_route(vec![]);
        assert!(f.is_finished());
    }

    #[test]
    fn follower_single_node_route_is_finished() {
        let mut f = NodeLinkFollower::new(NodeLinkConfig::default());
        f.set_route(vec![WindowNode::new("A", 0.0, 0.0, 0.0)]);
        assert!(f.is_finished());
    }

    // ── NodeLinkNavigator tests ───────────────────────────────────────

    #[test]
    fn navigator_produces_motion_toward_target() {
        let mut nav = NodeLinkNavigator::new(NodeLinkConfig::default());
        nav.set_route(make_route());

        let input = NavigationInput {
            pose: Pose::new(0.0, 0.0, 0.0),
            velocity: VelocityCommand::ZERO,
            nearest_obstacle: f64::INFINITY,
            timestamp_ms: 100,
        };
        nav.update(&input).expect("nav update");
        let out = nav.output();
        assert!(out.velocity.linear > 0.0, "should move forward");
        assert!(!out.goal_reached);
        assert!(nav.has_goal());
    }

    #[test]
    fn navigator_finishes_route() {
        let mut nav = NodeLinkNavigator::new(NodeLinkConfig::default());
        let route = vec![
            WindowNode::new("A", 0.0, 0.0, 0.0),
            WindowNode::new("B", 0.04, 0.0, 0.0), // within arrival radius
        ];
        nav.set_route(route);

        let input = NavigationInput {
            pose: Pose::new(0.04, 0.0, 0.0),
            velocity: VelocityCommand::ZERO,
            nearest_obstacle: f64::INFINITY,
            timestamp_ms: 100,
        };
        nav.update(&input).expect("nav update");
        assert!(nav.output().goal_reached);
    }

    #[test]
    fn navigator_cancel_stops() {
        let mut nav = NodeLinkNavigator::new(NodeLinkConfig::default());
        nav.set_route(make_route());
        assert!(nav.has_goal());

        nav.cancel();
        assert!(!nav.has_goal());
        assert!(nav.output().velocity.is_stopped());
    }

    #[test]
    fn navigator_no_route_returns_zero() {
        let mut nav = NodeLinkNavigator::new(NodeLinkConfig::default());
        let input = NavigationInput {
            pose: Pose::new(0.0, 0.0, 0.0),
            velocity: VelocityCommand::ZERO,
            nearest_obstacle: f64::INFINITY,
            timestamp_ms: 100,
        };
        nav.update(&input).expect("nav update");
        assert!(nav.output().velocity.is_stopped());
    }

    #[test]
    fn navigator_link_progress_accessible() {
        let mut nav = NodeLinkNavigator::new(NodeLinkConfig::default());
        nav.set_route(make_route());

        let input = NavigationInput {
            pose: Pose::new(1.0, 0.0, 0.0),
            velocity: VelocityCommand::ZERO,
            nearest_obstacle: f64::INFINITY,
            timestamp_ms: 100,
        };
        nav.update(&input).expect("nav update");

        let p = nav.link_progress();
        assert!(p.progress > 0.0, "should report non-zero progress");
        assert!(p.link_length > 0.0);
    }

    #[test]
    fn navigator_name_and_interval() {
        let nav = NodeLinkNavigator::new(NodeLinkConfig::default());
        assert_eq!(NavigationPort::name(&nav), "NodeLinkNavigator");
        assert_eq!(nav.interval_ms(), 50);
    }

    #[test]
    fn navigator_decelerate_near_bend() {
        let mut nav = NodeLinkNavigator::new(NodeLinkConfig::default());
        nav.set_route(make_angled_route());

        // Robot approaching B (0.3m away), 90° bend ahead.
        let input = NavigationInput {
            pose: Pose::new(1.7, 0.0, 0.0),
            velocity: VelocityCommand::ZERO,
            nearest_obstacle: f64::INFINITY,
            timestamp_ms: 100,
        };
        nav.update(&input).expect("nav update");

        let out = nav.output();
        // Should be moving but at reduced speed (StopAndTurn + Approaching = 0.3 factor).
        assert!(out.velocity.linear > 0.0);
        assert!(
            out.velocity.linear < 1.0,
            "should be speed-limited near bend"
        );
    }
}
