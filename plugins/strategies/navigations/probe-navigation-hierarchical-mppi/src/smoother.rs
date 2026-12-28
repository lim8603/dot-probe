//! Path smoothing — circular arc insertion + iterative weighted average.
//!
//! Converts sharp-angled A* waypoints into a smooth path that a
//! waypoint-following controller can track without stop-and-turn.
//!
//! # Pipeline
//!
//! ```text
//! AStarPlanner::plan()
//!       ↓ Vec<Waypoint> (direction-change points)
//!   PathSmoother::smooth()
//!     1. insert_arcs()   — fillet arcs at bend points
//!     2. iterative_smooth() — weighted average + obstacle check
//!       ↓ Vec<Waypoint> (smooth)
//!   PathFollower::set_waypoints()
//! ```
//!
//! The iterative phase follows the Nav2 Simple Smoother (weighted average of
//! a smoothing and a data-retention term). See ADR-007.

use std::f64::consts::PI;

use probe_perception_traversal_grid::TraversalGrid;
use probe_robot::Waypoint;

// ── Constants ────────────────────────────────────────────────────────

/// Bends below this angle are considered nearly straight (skip arc insertion).
const NEARLY_STRAIGHT_RAD: f64 = 0.087; // ~5°

/// Bends above this angle are considered near-U-turn (reflex arc around the
/// bend vertex).
const NEAR_U_TURN_RAD: f64 = 3.054; // ~175°

// ── Configuration ────────────────────────────────────────────────────

/// Configuration for path smoothing.
#[derive(Debug, Clone)]
pub struct SmootherConfig {
    /// Fillet arc radius in meters. Determines the rounding at bend points.
    ///
    /// - `0.0` = no arc insertion (straight connection, suitable for Mecanum).
    /// - For non-holonomic robots, set to the physical minimum turning radius.
    ///
    /// Default: `0.5`.
    pub arc_radius: f64,

    /// Distance between interpolated arc points in meters.
    /// Smaller = smoother arc, more points.
    /// Default: `0.05` (5 cm, matching grid resolution).
    pub arc_step_distance: f64,

    /// Smoothing weight — how strongly each point is pulled toward
    /// the midpoint of its neighbors. Range [0, 1].
    /// Default: `0.4`.
    pub w_smooth: f64,

    /// Data retention weight — how strongly each point is pulled back
    /// toward its original position. Range [0, 1].
    /// Default: `0.5`.
    pub w_data: f64,

    /// Maximum number of smoothing iterations.
    /// Default: `100`.
    pub max_iterations: usize,

    /// Convergence tolerance — stop when the maximum point displacement
    /// in an iteration is below this value (meters).
    /// Default: `1e-4`.
    pub tolerance: f64,
}

impl Default for SmootherConfig {
    fn default() -> Self {
        Self {
            arc_radius: 0.5,
            arc_step_distance: 0.05,
            w_smooth: 0.4,
            w_data: 0.5,
            max_iterations: 100,
            tolerance: 1e-4,
        }
    }
}

// ── PathSmoother ─────────────────────────────────────────────────────

/// Smooths a waypoint sequence using circular arc insertion followed
/// by iterative weighted average smoothing. Start and goal stay fixed.
#[derive(Debug, Clone)]
pub struct PathSmoother {
    config: SmootherConfig,
}

impl PathSmoother {
    /// Creates a smoother with the given configuration.
    #[must_use]
    pub fn new(config: SmootherConfig) -> Self {
        Self { config }
    }

    /// Smooths a waypoint sequence.
    ///
    /// 1. Insert fillet arcs at bend points.
    /// 2. Apply iterative weighted-average smoothing. With a grid, a point
    ///    keeps its previous position whenever the new one is not passable.
    #[must_use]
    pub fn smooth(&self, waypoints: &[Waypoint], grid: Option<&TraversalGrid>) -> Vec<Waypoint> {
        if waypoints.len() < 2 {
            return waypoints.to_vec();
        }

        let arc_points = self.insert_arcs(waypoints);
        self.iterative_smooth(&arc_points, grid)
    }

    // ── Phase 1: Circular Arc Insertion ──────────────────────────────

    /// Inserts fillet arcs at each interior waypoint (bend point).
    fn insert_arcs(&self, waypoints: &[Waypoint]) -> Vec<Waypoint> {
        if self.config.arc_radius <= 0.0 || waypoints.len() < 3 {
            return waypoints.to_vec();
        }

        let mut result = Vec::with_capacity(waypoints.len() * 20);
        result.push(waypoints[0].clone());

        for i in 1..waypoints.len() - 1 {
            let prev = &waypoints[i - 1];
            let curr = &waypoints[i];
            let next = &waypoints[i + 1];

            let arc_points = self.compute_fillet_arc(prev, curr, next);
            if arc_points.is_empty() {
                // No arc needed (nearly straight).
                result.push(curr.clone());
            } else {
                result.extend(arc_points);
            }
        }

        if let Some(last) = waypoints.last() {
            result.push(last.clone());
        }
        result
    }

    /// Computes fillet arc points for the bend at `curr` between segments
    /// prev→curr and curr→next.
    ///
    /// The tangent distance `d = r / tan(θ/2)` is clamped to half of each
    /// adjacent segment, shrinking the radius to fit. Returns no points for a
    /// nearly straight bend.
    // Step counts are at most about 10^5 (arc length over step distance) and
    // the `.max(2.0)` / `.max(4.0)` floor keeps them positive.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn compute_fillet_arc(
        &self,
        prev: &Waypoint,
        curr: &Waypoint,
        next: &Waypoint,
    ) -> Vec<Waypoint> {
        let dx1 = curr.x - prev.x;
        let dy1 = curr.y - prev.y;
        let dx2 = next.x - curr.x;
        let dy2 = next.y - curr.y;

        let len1 = (dx1 * dx1 + dy1 * dy1).sqrt();
        let len2 = (dx2 * dx2 + dy2 * dy2).sqrt();

        if len1 < 1e-9 || len2 < 1e-9 {
            return vec![];
        }

        // Unit vectors.
        let u1x = dx1 / len1;
        let u1y = dy1 / len1;
        let u2x = dx2 / len2;
        let u2y = dy2 / len2;

        // Bend angle (angle between the two directions).
        let dot = (u1x * u2x + u1y * u2y).clamp(-1.0, 1.0);
        let bend_angle = dot.acos(); // 0 = straight, π = U-turn

        // Skip if nearly straight.
        if bend_angle < NEARLY_STRAIGHT_RAD {
            return vec![];
        }

        // Near-U-turn: use semicircle with clamped radius.
        if bend_angle > NEAR_U_TURN_RAD {
            let actual_radius = self.config.arc_radius.min(len1 / 2.0).min(len2 / 2.0);
            if actual_radius < 1e-6 {
                return vec![];
            }
            // Tangent points along incoming/outgoing directions.
            let p1x = curr.x - u1x * actual_radius;
            let p1y = curr.y - u1y * actual_radius;
            let p2x = curr.x + u2x * actual_radius;
            let p2y = curr.y + u2y * actual_radius;

            // Arc center: perpendicular from curr at the bend vertex.
            let cross = u1x * u2y - u1y * u2x;
            let sign = if cross >= 0.0 { 1.0 } else { -1.0 };
            let n1x = -u1y * sign;
            let n1y = u1x * sign;
            let cx = curr.x + n1x * actual_radius;
            let cy = curr.y + n1y * actual_radius;

            let start_angle = (p1y - cy).atan2(p1x - cx);
            let end_angle = (p2y - cy).atan2(p2x - cx);
            let ccw = cross >= 0.0;
            let sweep = normalize_sweep(end_angle - start_angle, ccw, true);

            let arc_length = actual_radius * sweep.abs();
            let steps = (arc_length / self.config.arc_step_distance).ceil().max(4.0) as usize;
            let mut points = Vec::with_capacity(steps + 1);
            for s in 0..=steps {
                let t = s as f64 / steps as f64;
                let angle = start_angle + sweep * t;
                points.push(Waypoint::new(
                    cx + actual_radius * angle.cos(),
                    cy + actual_radius * angle.sin(),
                ));
            }
            return points;
        }

        let half_bend = bend_angle / 2.0;
        let tan_half = half_bend.tan();

        if tan_half < 1e-9 {
            return vec![];
        }

        // Tangent distance from curr to tangent points.
        let mut d = self.config.arc_radius / tan_half;

        // Clamp to half the length of adjacent segments.
        let max_d = (len1 / 2.0).min(len2 / 2.0);
        if d > max_d {
            d = max_d;
        }

        let actual_radius = d * tan_half;
        if actual_radius < 1e-6 {
            return vec![];
        }

        // Tangent points.
        let p1x = curr.x - u1x * d;
        let p1y = curr.y - u1y * d;
        let p2x = curr.x + u2x * d;
        let p2y = curr.y + u2y * d;

        // Arc center: perpendicular from tangent point, distance = actual_radius.
        // Determine which side (cross product sign).
        let cross = u1x * u2y - u1y * u2x;
        let sign = if cross >= 0.0 { 1.0 } else { -1.0 };

        // Normal to u1 at p1, pointing toward arc center.
        let n1x = -u1y * sign;
        let n1y = u1x * sign;
        let cx = p1x + n1x * actual_radius;
        let cy = p1y + n1y * actual_radius;

        // Angles from center to tangent points.
        let start_angle = (p1y - cy).atan2(p1x - cx);
        let end_angle = (p2y - cy).atan2(p2x - cx);

        // Sweep angle (shortest arc in the correct direction).
        let ccw = cross >= 0.0;
        let sweep = normalize_sweep(end_angle - start_angle, ccw, false);

        // Number of arc points.
        let arc_length = actual_radius * sweep.abs();
        let steps = (arc_length / self.config.arc_step_distance).ceil().max(2.0) as usize;

        let mut points = Vec::with_capacity(steps + 1);
        for s in 0..=steps {
            let t = s as f64 / steps as f64;
            let angle = start_angle + sweep * t;
            points.push(Waypoint::new(
                cx + actual_radius * angle.cos(),
                cy + actual_radius * angle.sin(),
            ));
        }

        points
    }

    // ── Phase 2: Iterative Weighted Average Smoothing ────────────────

    /// Applies iterative weighted-average smoothing (each pass reads the
    /// previous pass), stopping at `max_iterations` or when the largest move
    /// falls below `tolerance`.
    fn iterative_smooth(&self, points: &[Waypoint], grid: Option<&TraversalGrid>) -> Vec<Waypoint> {
        if points.len() < 3 || self.config.max_iterations == 0 {
            return points.to_vec();
        }

        let original: Vec<(f64, f64)> = points.iter().map(|w| (w.x, w.y)).collect();
        let mut current = original.clone();
        let mut previous = current.clone();
        let n = current.len();

        for _ in 0..self.config.max_iterations {
            let mut max_displacement: f64 = 0.0;
            previous.clone_from(&current);

            for i in 1..n - 1 {
                let mid_x = f64::midpoint(previous[i - 1].0, previous[i + 1].0);
                let mid_y = f64::midpoint(previous[i - 1].1, previous[i + 1].1);

                // Smooth: pull toward neighbor midpoint.
                // Data: pull back toward original position.
                let cx = previous[i].0
                    + self.config.w_smooth * (mid_x - previous[i].0)
                    + self.config.w_data * (original[i].0 - previous[i].0);
                let cy = previous[i].1
                    + self.config.w_smooth * (mid_y - previous[i].1)
                    + self.config.w_data * (original[i].1 - previous[i].1);

                // Obstacle safety check.
                let safe = grid.is_none_or(|g| g.is_passable(cx, cy));

                if safe {
                    let dx = cx - current[i].0;
                    let dy = cy - current[i].1;
                    max_displacement = max_displacement.max((dx * dx + dy * dy).sqrt());
                    current[i] = (cx, cy);
                }
            }

            if max_displacement < self.config.tolerance {
                break;
            }
        }

        current
            .into_iter()
            .map(|(x, y)| Waypoint::new(x, y))
            .collect()
    }
}

// ── Sweep normalization helper ───────────────────────────────────────

/// Normalizes a raw sweep angle into the correct arc direction.
///
/// - `ccw`: true for counter-clockwise, false for clockwise.
/// - `reflex`: true to force the reflex (long) arc for near-U-turns.
fn normalize_sweep(raw: f64, ccw: bool, reflex: bool) -> f64 {
    let two_pi = 2.0 * PI;
    let mut s = raw.rem_euclid(two_pi);
    if !ccw {
        s -= two_pi;
    }
    // For reflex arcs (near-U-turn), ensure |sweep| >= π.
    if reflex && s.abs() < PI {
        if ccw {
            s += two_pi;
        } else {
            s -= two_pi;
        }
    }
    s
}

// ── Tests ────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use probe_perception_traversal_grid::{TraversalGrid, TraversalLayer};
    use probe_robot::{GridMetadata, traversal_cost};

    fn default_smoother() -> PathSmoother {
        PathSmoother::new(SmootherConfig::default())
    }

    fn wp(x: f64, y: f64) -> Waypoint {
        Waypoint::new(x, y)
    }

    // ── Test helper: grid from cell pattern ──────────────────────────

    struct FixedLayer {
        cells: Vec<u8>,
    }

    impl TraversalLayer for FixedLayer {
        fn name(&self) -> &'static str {
            "FixedLayer"
        }
        fn apply(&self, cells: &mut [u8], _meta: &GridMetadata) {
            cells.copy_from_slice(&self.cells);
        }
        fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
            self
        }
    }

    fn grid_from_rows(rows: &[Vec<u8>]) -> TraversalGrid {
        let height = rows.len();
        let width = rows[0].len();
        let mut cells = vec![0u8; width * height];
        for (y, row) in rows.iter().enumerate() {
            for (x, &cost) in row.iter().enumerate() {
                cells[y * width + x] = cost;
            }
        }
        let meta = GridMetadata {
            width,
            height,
            resolution: 1.0,
            origin_x: 0.0,
            origin_y: 0.0,
        };
        TraversalGrid::new(meta, vec![Box::new(FixedLayer { cells })])
    }

    const F: u8 = traversal_cost::FREE;
    const L: u8 = traversal_cost::LETHAL;

    // ── Arc insertion tests ──────────────────────────────────────────

    #[test]
    fn arc_at_90_degree_bend() {
        let smoother = PathSmoother::new(SmootherConfig {
            arc_radius: 1.0,
            arc_step_distance: 0.1,
            max_iterations: 0, // arcs only, no smoothing
            ..Default::default()
        });
        // L-shaped path: right then up.
        let path = vec![wp(0.0, 0.0), wp(5.0, 0.0), wp(5.0, 5.0)];
        let result = smoother.smooth(&path, None);

        // Should have more points than original (arc inserted at bend).
        assert!(
            result.len() > 3,
            "expected arc points, got {} points",
            result.len(),
        );
        // First point should be start.
        assert!((result[0].x - 0.0).abs() < 1e-6);
        // Last point should be goal.
        assert!((result.last().unwrap().y - 5.0).abs() < 1e-6);
    }

    #[test]
    fn arc_at_45_degree_bend() {
        let smoother = PathSmoother::new(SmootherConfig {
            arc_radius: 0.5,
            arc_step_distance: 0.05,
            max_iterations: 0,
            ..Default::default()
        });
        let path = vec![wp(0.0, 0.0), wp(5.0, 0.0), wp(10.0, 5.0)];
        let result = smoother.smooth(&path, None);
        assert!(result.len() > 3, "should insert arc at 45° bend");
    }

    #[test]
    fn no_arc_when_nearly_straight() {
        let smoother = PathSmoother::new(SmootherConfig {
            arc_radius: 1.0,
            arc_step_distance: 0.1,
            max_iterations: 0,
            ..Default::default()
        });
        // Nearly straight path (tiny bend).
        let path = vec![wp(0.0, 0.0), wp(5.0, 0.01), wp(10.0, 0.0)];
        let result = smoother.smooth(&path, None);
        // Should keep original points (no arc needed).
        assert_eq!(result.len(), 3);
    }

    #[test]
    fn arc_radius_clamped_for_short_segments() {
        let smoother = PathSmoother::new(SmootherConfig {
            arc_radius: 10.0, // huge radius
            arc_step_distance: 0.1,
            max_iterations: 0,
            ..Default::default()
        });
        // Short segments: 2m each.
        let path = vec![wp(0.0, 0.0), wp(2.0, 0.0), wp(2.0, 2.0)];
        let result = smoother.smooth(&path, None);

        // Arc should be clamped — tangent distance limited to 1.0m (half of 2m).
        // The arc should still be inserted.
        assert!(result.len() > 3, "should still insert clamped arc");

        // Check no point goes outside reasonable bounds.
        for p in &result {
            assert!(p.x >= -0.5 && p.x <= 3.0, "x out of bounds: {}", p.x);
            assert!(p.y >= -0.5 && p.y <= 3.0, "y out of bounds: {}", p.y);
        }
    }

    #[test]
    fn zero_arc_radius_keeps_original() {
        let smoother = PathSmoother::new(SmootherConfig {
            arc_radius: 0.0, // Mecanum mode
            max_iterations: 0,
            ..Default::default()
        });
        let path = vec![wp(0.0, 0.0), wp(5.0, 0.0), wp(5.0, 5.0)];
        let result = smoother.smooth(&path, None);
        assert_eq!(result.len(), 3, "zero radius should keep original points");
    }

    #[test]
    fn two_points_unchanged() {
        let smoother = default_smoother();
        let path = vec![wp(0.0, 0.0), wp(5.0, 5.0)];
        let result = smoother.smooth(&path, None);
        assert_eq!(result.len(), 2);
    }

    #[test]
    fn single_point_unchanged() {
        let smoother = default_smoother();
        let path = vec![wp(1.0, 2.0)];
        let result = smoother.smooth(&path, None);
        assert_eq!(result.len(), 1);
    }

    // ── Iterative smoothing tests ────────────────────────────────────

    #[test]
    fn straight_path_unchanged_by_smoothing() {
        let smoother = PathSmoother::new(SmootherConfig {
            arc_radius: 0.0,
            max_iterations: 100,
            ..Default::default()
        });
        let path = vec![wp(0.0, 0.0), wp(1.0, 0.0), wp(2.0, 0.0), wp(3.0, 0.0)];
        let result = smoother.smooth(&path, None);
        // Points should barely move (already straight).
        for (orig, smoothed) in path.iter().zip(result.iter()) {
            assert!(
                (orig.x - smoothed.x).abs() < 0.01 && (orig.y - smoothed.y).abs() < 0.01,
                "straight path should not change significantly",
            );
        }
    }

    #[test]
    fn zigzag_becomes_smoother() {
        let smoother = PathSmoother::new(SmootherConfig {
            arc_radius: 0.0,
            w_smooth: 0.5,
            w_data: 0.1, // weak data pull → strong smoothing
            max_iterations: 200,
            tolerance: 1e-6,
            ..Default::default()
        });
        // Zigzag: up-down-up-down along x axis.
        let path = vec![
            wp(0.0, 0.0),
            wp(1.0, 1.0),
            wp(2.0, 0.0),
            wp(3.0, 1.0),
            wp(4.0, 0.0),
        ];
        let result = smoother.smooth(&path, None);

        // Interior points should move toward y=0.5 (average).
        let y_range_before: f64 = path.iter().map(|w| w.y).fold(0.0_f64, f64::max)
            - path.iter().map(|w| w.y).fold(f64::INFINITY, f64::min);
        let y_range_after: f64 = result.iter().map(|w| w.y).fold(0.0_f64, f64::max)
            - result.iter().map(|w| w.y).fold(f64::INFINITY, f64::min);

        assert!(
            y_range_after < y_range_before,
            "smoothing should reduce y-range: before={y_range_before}, after={y_range_after}",
        );
    }

    #[test]
    fn smoothing_respects_obstacles() {
        let smoother = PathSmoother::new(SmootherConfig {
            arc_radius: 0.0,
            w_smooth: 0.8,
            w_data: 0.1,
            max_iterations: 100,
            tolerance: 1e-6,
            ..Default::default()
        });

        // Grid: free except lethal wall at y=2.
        //
        // y=3: F F F F F
        // y=2: L L L L L  ← wall
        // y=1: F F F F F
        // y=0: F F F F F
        let grid = grid_from_rows(&[
            vec![F, F, F, F, F], // y=0
            vec![F, F, F, F, F], // y=1
            vec![L, L, L, L, L], // y=2
            vec![F, F, F, F, F], // y=3
        ]);

        // Path along y=1, with a detour upward.
        let path = vec![
            wp(0.5, 0.5),
            wp(1.5, 1.5), // pushed toward wall
            wp(2.5, 1.5),
            wp(3.5, 0.5),
        ];
        let result = smoother.smooth(&path, Some(&grid));

        // No point should be on the wall (y=2..3 cells).
        for p in &result {
            assert!(
                grid.is_passable(p.x, p.y),
                "point ({}, {}) is on obstacle",
                p.x,
                p.y,
            );
        }
    }

    #[test]
    fn convergence_by_tolerance() {
        let smoother = PathSmoother::new(SmootherConfig {
            arc_radius: 0.0,
            w_smooth: 0.1, // gentle
            w_data: 0.8,   // strong data retention
            max_iterations: 10000,
            tolerance: 0.01,
            ..Default::default()
        });
        // With strong data retention, should converge quickly.
        let path = vec![wp(0.0, 0.0), wp(1.0, 0.5), wp(2.0, 0.0), wp(3.0, 0.0)];
        let result = smoother.smooth(&path, None);
        // Should produce a result (not hang).
        assert_eq!(result.len(), 4);
    }

    // ── Integration tests ────────────────────────────────────────────

    #[test]
    fn full_pipeline_arc_plus_smoothing() {
        let smoother = PathSmoother::new(SmootherConfig {
            arc_radius: 0.5,
            arc_step_distance: 0.1,
            w_smooth: 0.4,
            w_data: 0.5,
            max_iterations: 50,
            tolerance: 1e-4,
        });
        // L-shaped path.
        let path = vec![wp(0.0, 0.0), wp(5.0, 0.0), wp(5.0, 5.0)];
        let result = smoother.smooth(&path, None);

        // Arc + smoothing should produce many points.
        assert!(result.len() > 3);
        // Start and goal should be preserved.
        assert!((result[0].x).abs() < 0.1);
        assert!((result[0].y).abs() < 0.1);
        assert!((result.last().unwrap().x - 5.0).abs() < 0.1);
        assert!((result.last().unwrap().y - 5.0).abs() < 0.1);
    }

    #[test]
    // `planned` / `smoothed` are the outputs of `planner` / `smoother`.
    #[allow(clippy::similar_names)]
    fn astar_output_to_smooth_to_planner() {
        use crate::astar::{AStarConfig, AStarPlanner};
        use probe_robot::KinematicsModel;
        use probe_robot::PathFollower;

        // Build a grid with obstacle.
        let grid = grid_from_rows(&[
            vec![F, F, F, F, F],
            vec![F, F, F, F, F],
            vec![L, L, L, L, F],
            vec![F, F, F, F, F],
            vec![F, F, F, F, F],
        ]);

        // A* plan.
        let planner = AStarPlanner::new(AStarConfig::default());
        let planned = planner.plan(&grid, (0.5, 0.5), (0.5, 4.5)).unwrap();

        // Smooth.
        let smoother = PathSmoother::new(SmootherConfig {
            arc_radius: 0.3,
            arc_step_distance: 0.1,
            ..Default::default()
        });
        let smoothed = smoother.smooth(&planned.waypoints, Some(&grid));

        // Feed to PathFollower.
        let mut follower = PathFollower::new(KinematicsModel::Differential, 1.5, 1.0);
        follower.set_waypoints(smoothed.clone());

        assert!(!follower.is_complete());
        assert!(
            follower.remaining() > 0,
            "follower should accept smoothed waypoints",
        );

        // All smoothed points should be passable.
        for p in &smoothed {
            assert!(
                grid.is_passable(p.x, p.y),
                "smoothed point ({}, {}) not passable",
                p.x,
                p.y,
            );
        }
    }

    #[test]
    fn mecanum_zero_radius_full_pipeline() {
        let smoother = PathSmoother::new(SmootherConfig {
            arc_radius: 0.0, // Mecanum: no arcs
            max_iterations: 50,
            ..Default::default()
        });
        let path = vec![wp(0.0, 0.0), wp(3.0, 0.0), wp(3.0, 3.0), wp(6.0, 3.0)];
        let result = smoother.smooth(&path, None);
        // No arcs inserted, but smoothing should still run.
        // Start and goal preserved.
        assert!((result[0].x).abs() < 1e-6);
        assert!((result.last().unwrap().x - 6.0).abs() < 0.1);
    }

    // ── U-turn test ─────────────────────────────────────────────────

    #[test]
    fn arc_at_u_turn() {
        let smoother = PathSmoother::new(SmootherConfig {
            arc_radius: 1.0,
            arc_step_distance: 0.1,
            max_iterations: 0,
            ..Default::default()
        });
        // U-turn: go right, then go left.
        let path = vec![wp(0.0, 0.0), wp(5.0, 0.0), wp(0.0, 0.0)];
        let result = smoother.smooth(&path, None);
        // Should insert a semicircular arc.
        assert!(result.len() > 10, "U-turn should have many arc points");
    }

    // ── Multiple bends ──────────────────────────────────────────────

    #[test]
    fn multiple_bends_all_get_arcs() {
        let smoother = PathSmoother::new(SmootherConfig {
            arc_radius: 0.3,
            arc_step_distance: 0.05,
            max_iterations: 0,
            ..Default::default()
        });
        // S-shaped path with two 90° bends.
        let path = vec![
            wp(0.0, 0.0),
            wp(3.0, 0.0), // bend 1
            wp(3.0, 3.0), // bend 2
            wp(6.0, 3.0),
        ];
        let result = smoother.smooth(&path, None);
        // Two arcs should be inserted.
        assert!(
            result.len() > 10,
            "S-shape with two bends should have many points, got {}",
            result.len(),
        );
    }
}
