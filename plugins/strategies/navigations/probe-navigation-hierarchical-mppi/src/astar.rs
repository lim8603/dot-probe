//! Cost-Aware A* path planner for 2D traversal grids.
//!
//! Implements an 8-directional A* search with:
//! - Full costmap weight integration (inflation costs → traversal penalty)
//! - Direction change penalty (reduces zigzag)
//! - Octile distance heuristic (admissible + consistent)
//! - Diagonal corner-cut prevention
//! - Collinear waypoint reduction
//!
//! # Architecture
//!
//! This module provides the **global path planning** algorithm. The output
//! is a sequence of [`Waypoint`]s that can be fed into [`PathFollower`]
//! (waypoint follower) or a future `NavigationPort` implementation.
//!
//! ```text
//! TraversalGrid + (start, goal)
//!       ↓
//!   AStarPlanner::plan()
//!       ↓
//!   PlannedPath { waypoints, total_cost, expansions }
//!       ↓
//!   PathFollower::set_waypoints()  →  VelocityCommand
//! ```
//!
//! # References
//!
//! - ADR-007 (Path Planning Algorithm Selection)
//! - TASK-030 (Cost-Aware A* Path Planner)

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

use probe_perception_traversal_grid::TraversalGrid;
use probe_robot::{GridMetadata, Waypoint, traversal_cost};

// ── 8-directional neighbors ──────────────────────────────────────────

/// (dx, dy, `base_distance`) for each of 8 directions.
const NEIGHBORS: [(i32, i32, f64); 8] = [
    (1, 0, 1.0),                        // East
    (-1, 0, 1.0),                       // West
    (0, 1, 1.0),                        // North
    (0, -1, 1.0),                       // South
    (1, 1, std::f64::consts::SQRT_2),   // NE
    (1, -1, std::f64::consts::SQRT_2),  // SE
    (-1, 1, std::f64::consts::SQRT_2),  // NW
    (-1, -1, std::f64::consts::SQRT_2), // SW
];

/// Sentinel direction value for the start node (no incoming direction).
const NO_DIRECTION: u8 = u8::MAX;

// ── Configuration ────────────────────────────────────────────────────

/// Configuration for the A* planner.
#[derive(Debug, Clone)]
pub struct AStarConfig {
    /// Weight for traversal cost from the costmap.
    ///
    /// The traversal penalty for a cell with cost `c` (0–252) is:
    /// `cost_weight * (c as f64) / 252.0`
    ///
    /// Higher values make the planner avoid inflation zones more strongly.
    /// Default: `2.0`.
    pub cost_weight: f64,

    /// Extra cost added when the path changes direction (reduces zigzag).
    /// Default: `0.5`.
    pub direction_change_penalty: f64,

    /// Whether to allow planning through UNKNOWN (255) cells.
    /// When true, UNKNOWN cells are treated as maximum traversal cost.
    /// Default: `false`.
    pub allow_unknown: bool,

    /// Maximum number of node expansions before giving up.
    /// `0` = unlimited.
    /// Default: `0`.
    pub max_expansions: usize,
}

impl Default for AStarConfig {
    fn default() -> Self {
        Self {
            cost_weight: 2.0,
            direction_change_penalty: 0.5,
            allow_unknown: false,
            max_expansions: 0,
        }
    }
}

// ── Result types ─────────────────────────────────────────────────────

/// Successfully planned path.
#[derive(Debug, Clone, PartialEq)]
pub struct PlannedPath {
    /// Waypoints from start to goal (in world coordinates).
    /// Collinear intermediate points are removed — only direction-change
    /// points, start, and goal are included.
    pub waypoints: Vec<Waypoint>,
    /// Total traversal cost (g-cost at goal node).
    pub total_cost: f64,
    /// Number of nodes expanded during the search.
    pub expansions: usize,
}

/// Path planning errors.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PlanError {
    #[error("start position is outside the grid")]
    StartOutOfBounds,
    #[error("goal position is outside the grid")]
    GoalOutOfBounds,
    #[error("start position is on an unknown cell")]
    StartBlocked,
    #[error("goal position is blocked (INSCRIBED/LETHAL/UNKNOWN)")]
    GoalBlocked,
    #[error("no path found between start and goal")]
    NoPath,
    #[error("search terminated after reaching expansion limit")]
    MaxExpansionsReached,
}

// ── Planner ──────────────────────────────────────────────────────────

/// Cost-Aware A* path planner.
///
/// Operates on a [`TraversalGrid`] to find optimal paths that respect
/// costmap weights. The planner is stateless — each `plan()` call is
/// independent. Configuration is shared across calls.
#[derive(Debug, Clone)]
pub struct AStarPlanner {
    config: AStarConfig,
}

impl AStarPlanner {
    #[must_use]
    pub fn new(config: AStarConfig) -> Self {
        Self { config }
    }

    /// Plan a path from `start` to `goal` on the given traversal grid.
    ///
    /// Coordinates are in world frame (meters). Returns a simplified
    /// waypoint sequence with collinear points removed.
    ///
    /// # Errors
    ///
    /// Returns [`PlanError`] if start/goal are out of bounds, blocked,
    /// or no path exists.
    pub fn plan(
        &self,
        grid: &TraversalGrid,
        start: (f64, f64),
        goal: (f64, f64),
    ) -> Result<PlannedPath, PlanError> {
        let meta = grid.metadata();
        let cells = grid.cells();

        // Convert to grid coordinates.
        let (sx, sy) = meta
            .world_to_grid(start.0, start.1)
            .ok_or(PlanError::StartOutOfBounds)?;
        let (gx, gy) = meta
            .world_to_grid(goal.0, goal.1)
            .ok_or(PlanError::GoalOutOfBounds)?;

        let start_idx = meta.index(sx, sy);
        let goal_idx = meta.index(gx, gy);

        // Validate start — allow LETHAL/INSCRIBED (robot may already be there)
        // but reject UNKNOWN unless allow_unknown is enabled.
        if cells[start_idx] == traversal_cost::UNKNOWN && !self.config.allow_unknown {
            return Err(PlanError::StartBlocked);
        }

        // Validate goal — must be safely reachable (below INSCRIBED).
        if cells[goal_idx] >= traversal_cost::INSCRIBED {
            return Err(PlanError::GoalBlocked);
        }

        // Same cell → return single waypoint.
        if start_idx == goal_idx {
            let (wx, wy) = meta.grid_to_world(gx, gy);
            return Ok(PlannedPath {
                waypoints: vec![Waypoint::new(wx, wy)],
                total_cost: 0.0,
                expansions: 0,
            });
        }

        self.search(cells, meta, start_idx, goal_idx, gx, gy)
    }

    /// Core A* loop.
    // RATIONALE: A* grid coordinates round-trip through `i32` for bounds-checked
    // neighbor offsets (x/y ± 1), then back to `usize` after the 3-guard check
    // (`< 0`, `>= width as i32`, `>= height as i32`). `dir_idx` ranges 0..8
    // (NEIGHBORS len), safely fits `u8`. `similar_names` covers `sx/sy/gx/gy`
    // (start/goal grid coordinates) and `nx/ny` (neighbor) — A* convention.
    #[allow(
        clippy::similar_names,
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_sign_loss
    )]
    fn search(
        &self,
        cells: &[u8],
        meta: &GridMetadata,
        start_idx: usize,
        goal_idx: usize,
        goal_gx: usize,
        goal_gy: usize,
    ) -> Result<PlannedPath, PlanError> {
        let width = meta.width;
        let height = meta.height;

        let capacity = width * height;
        let mut open = BinaryHeap::new();
        let mut g_scores: HashMap<usize, f64> = HashMap::with_capacity(capacity);
        // parent_index, incoming direction index
        let mut parents: HashMap<usize, (usize, u8)> = HashMap::with_capacity(capacity);
        let mut expansions: usize = 0;

        let sx = start_idx % width;
        let sy = start_idx / width;
        let h = octile_heuristic(sx, sy, goal_gx, goal_gy);
        open.push(Node {
            f_cost: h,
            g_cost: 0.0,
            index: start_idx,
            direction: NO_DIRECTION,
        });
        g_scores.insert(start_idx, 0.0);

        while let Some(current) = open.pop() {
            // Skip stale entries (a shorter path was already found).
            if g_scores
                .get(&current.index)
                .is_some_and(|&best_g| current.g_cost > best_g)
            {
                continue;
            }

            // Goal reached — guaranteed optimal after stale check.
            if current.index == goal_idx {
                let path = reconstruct_and_simplify(&parents, start_idx, goal_idx, meta);
                return Ok(PlannedPath {
                    waypoints: path,
                    total_cost: current.g_cost,
                    expansions,
                });
            }

            expansions += 1;
            if self.config.max_expansions > 0 && expansions >= self.config.max_expansions {
                return Err(PlanError::MaxExpansionsReached);
            }

            let cx = current.index % width;
            let cy = current.index / width;

            for (dir_idx, &(dx, dy, base_dist)) in NEIGHBORS.iter().enumerate() {
                let nx_i32 = cx as i32 + dx;
                let ny_i32 = cy as i32 + dy;

                // Bounds check.
                if nx_i32 < 0 || ny_i32 < 0 || nx_i32 >= width as i32 || ny_i32 >= height as i32 {
                    continue;
                }

                let nx = nx_i32 as usize;
                let ny = ny_i32 as usize;
                let n_idx = ny * width + nx;
                let cell_cost = cells[n_idx];

                // Passability check.
                if !self.is_traversable(cell_cost) {
                    continue;
                }

                // Diagonal corner-cut prevention: both orthogonal neighbors
                // must be passable to prevent slicing through obstacles.
                if dx != 0 && dy != 0 {
                    let adj_x = cells[cy * width + nx]; // (nx, cy)
                    let adj_y = cells[ny * width + cx]; // (cx, ny)
                    if !self.is_traversable(adj_x) || !self.is_traversable(adj_y) {
                        continue;
                    }
                }

                // ── Cost calculation ──
                // 1. Base distance: 1.0 (cardinal) or √2 (diagonal).
                // 2. Traversal penalty: proportional to cell cost.
                // 3. Direction change penalty: added when direction differs.
                let max_traversable = f64::from(traversal_cost::INSCRIBED) - 1.0;
                let traversal_penalty = if cell_cost == traversal_cost::UNKNOWN {
                    self.config.cost_weight
                } else {
                    self.config.cost_weight * f64::from(cell_cost) / max_traversable
                };

                let dir_penalty =
                    if current.direction != NO_DIRECTION && current.direction != dir_idx as u8 {
                        self.config.direction_change_penalty
                    } else {
                        0.0
                    };

                let new_g = current.g_cost + base_dist + traversal_penalty + dir_penalty;

                if g_scores
                    .get(&n_idx)
                    .is_some_and(|&existing_g| new_g >= existing_g)
                {
                    continue;
                }

                g_scores.insert(n_idx, new_g);
                parents.insert(n_idx, (current.index, dir_idx as u8));

                let h = octile_heuristic(nx, ny, goal_gx, goal_gy);
                open.push(Node {
                    f_cost: new_g + h,
                    g_cost: new_g,
                    index: n_idx,
                    direction: dir_idx as u8,
                });
            }
        }

        Err(PlanError::NoPath)
    }

    /// Whether a cell with the given cost is traversable under current config.
    fn is_traversable(&self, cost: u8) -> bool {
        if cost < traversal_cost::INSCRIBED {
            return true;
        }
        // UNKNOWN cells allowed only when configured.
        cost == traversal_cost::UNKNOWN && self.config.allow_unknown
    }
}

// ── Internal: priority queue node ────────────────────────────────────

struct Node {
    f_cost: f64,
    g_cost: f64,
    index: usize,
    direction: u8,
}

impl PartialEq for Node {
    fn eq(&self, other: &Self) -> bool {
        self.index == other.index
    }
}
impl Eq for Node {}

// BinaryHeap is a max-heap, so we reverse the ordering for min-cost.
impl Ord for Node {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .f_cost
            .partial_cmp(&self.f_cost)
            .unwrap_or(Ordering::Equal)
            .then_with(|| {
                // Tie-break: prefer higher g (closer to goal).
                self.g_cost
                    .partial_cmp(&other.g_cost)
                    .unwrap_or(Ordering::Equal)
            })
    }
}

impl PartialOrd for Node {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

// ── Internal: heuristic ──────────────────────────────────────────────

/// Octile distance heuristic — admissible and consistent for 8-dir grids.
// SAFETY: grid coordinates `(x, y, gx, gy)` are bounded by `GridMetadata`
// width/height; typical maps ≤ 10^4 cells per axis, far below `f64`
// mantissa (2^52).
#[inline]
#[allow(clippy::cast_precision_loss)]
fn octile_heuristic(x: usize, y: usize, gx: usize, gy: usize) -> f64 {
    let dx = (x as f64 - gx as f64).abs();
    let dy = (y as f64 - gy as f64).abs();
    let (min, max) = if dx < dy { (dx, dy) } else { (dy, dx) };
    max + (std::f64::consts::SQRT_2 - 1.0) * min
}

// ── Internal: path reconstruction + simplification ───────────────────

/// Trace parents from goal to start, then simplify by removing collinear points.
fn reconstruct_and_simplify(
    parents: &HashMap<usize, (usize, u8)>,
    start_idx: usize,
    goal_idx: usize,
    meta: &GridMetadata,
) -> Vec<Waypoint> {
    // Collect grid indices from goal back to start.
    let mut indices = vec![goal_idx];
    let mut current = goal_idx;
    while current != start_idx {
        match parents.get(&current) {
            Some(&(parent, _)) => {
                indices.push(parent);
                current = parent;
            }
            None => unreachable!(
                "A* path reconstruction: node {current} has no parent (start={start_idx})"
            ),
        }
    }
    indices.reverse();

    simplify_collinear(&indices, meta)
}

/// Remove collinear intermediate waypoints, keeping only direction-change
/// points plus start and goal.
// SAFETY: `dir_of` casts `usize → i32` for grid coordinates. Grids are
// bounded by `GridMetadata::width × height`, typically ≤ 10^4 cells per
// axis — well within `i32::MAX` (~2.1×10^9). Deltas `bx - ax` / `by - ay`
// stay in `{-1, 0, +1}` because consecutive A* waypoints are 8-neighbors,
// so wrap is impossible.
#[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
fn simplify_collinear(indices: &[usize], meta: &GridMetadata) -> Vec<Waypoint> {
    let to_waypoint = |idx: usize| {
        let gx = idx % meta.width;
        let gy = idx / meta.width;
        let (wx, wy) = meta.grid_to_world(gx, gy);
        Waypoint::new(wx, wy)
    };

    if indices.len() <= 2 {
        return indices.iter().map(|&i| to_waypoint(i)).collect();
    }

    let width = meta.width;
    let mut result = vec![to_waypoint(indices[0])];

    let dir_of = |a: usize, b: usize| -> (i32, i32) {
        let ax = (a % width) as i32;
        let ay = (a / width) as i32;
        let bx = (b % width) as i32;
        let by = (b / width) as i32;
        (bx - ax, by - ay)
    };

    let mut prev_dir = dir_of(indices[0], indices[1]);

    for i in 2..indices.len() {
        let cur_dir = dir_of(indices[i - 1], indices[i]);
        if cur_dir != prev_dir {
            // Direction changed — emit the bend point.
            result.push(to_waypoint(indices[i - 1]));
            prev_dir = cur_dir;
        }
    }

    // Always include goal. (`indices.len() > 2` here — the short cases
    // returned above — but the total form costs nothing.)
    if let Some(&goal) = indices.last() {
        result.push(to_waypoint(goal));
    }
    result
}

// ── Tests ────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use probe_perception_traversal_grid::{TraversalGrid, TraversalLayer};

    // ── Test helper: grid from a cell pattern ────────────────────────

    /// A fixed-value layer for testing — overwrites cells with a predefined buffer.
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

    /// Build a test grid from a 2D pattern.
    ///
    /// Each inner vec is a **row** (y), read top-to-bottom:
    /// `rows[0]` = y=0, `rows[1]` = y=1, etc.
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

    fn default_planner() -> AStarPlanner {
        AStarPlanner::new(AStarConfig::default())
    }

    /// Cell aliases.
    const F: u8 = traversal_cost::FREE; // 0
    const L: u8 = traversal_cost::LETHAL; // 254
    const U: u8 = traversal_cost::UNKNOWN; // 255

    // ── Basic path finding ──────────────────────────────────────────

    #[test]
    fn straight_line_path() {
        // 5×1 corridor: all free.
        let grid = grid_from_rows(&[vec![F, F, F, F, F]]);
        let planner = default_planner();
        let result = planner.plan(&grid, (0.5, 0.5), (4.5, 0.5)).unwrap();
        assert!(!result.waypoints.is_empty());
        assert_eq!(result.expansions, 4); // expand 4 nodes to reach goal
        // Start and goal should be the only waypoints (collinear simplification).
        assert_eq!(result.waypoints.len(), 2);
    }

    #[test]
    fn diagonal_path() {
        // 3×3 grid, all free. Path from (0,0) to (2,2) should be diagonal.
        let grid = grid_from_rows(&[vec![F, F, F], vec![F, F, F], vec![F, F, F]]);
        let planner = default_planner();
        let result = planner.plan(&grid, (0.5, 0.5), (2.5, 2.5)).unwrap();
        assert!(!result.waypoints.is_empty());
        // Direct diagonal = 2 waypoints (start + goal).
        assert_eq!(result.waypoints.len(), 2);
    }

    #[test]
    fn path_around_obstacle() {
        // 5×5 grid with wall across the middle.
        //
        // y=4: F F F F F
        // y=3: F F F F F
        // y=2: L L L L F   ← wall with opening at (4,2)
        // y=1: F F F F F
        // y=0: F F F F F
        let grid = grid_from_rows(&[
            vec![F, F, F, F, F], // y=0
            vec![F, F, F, F, F], // y=1
            vec![L, L, L, L, F], // y=2
            vec![F, F, F, F, F], // y=3
            vec![F, F, F, F, F], // y=4
        ]);
        let planner = default_planner();
        // Start at (0.5, 0.5) = cell (0,0), goal at (0.5, 4.5) = cell (0,4).
        let result = planner.plan(&grid, (0.5, 0.5), (0.5, 4.5)).unwrap();

        // Path must go around the wall.
        assert!(result.waypoints.len() >= 3, "should detour around wall");
        assert!(result.total_cost > 0.0);
    }

    #[test]
    // RATIONALE: same-cell short-circuit returns bit-exact `0.0` sentinel
    // (see `plan()` early-return before `search`) — not a computed float.
    #[allow(clippy::float_cmp)]
    fn same_cell_returns_single_waypoint() {
        let grid = grid_from_rows(&[vec![F, F], vec![F, F]]);
        let planner = default_planner();
        let result = planner.plan(&grid, (0.1, 0.1), (0.9, 0.9)).unwrap();
        // Both points map to cell (0,0) → single waypoint.
        assert_eq!(result.waypoints.len(), 1);
        assert_eq!(result.total_cost, 0.0);
        assert_eq!(result.expansions, 0);
    }

    // ── Error cases ─────────────────────────────────────────────────

    #[test]
    fn start_out_of_bounds() {
        let grid = grid_from_rows(&[vec![F, F]]);
        let planner = default_planner();
        assert_eq!(
            planner.plan(&grid, (-1.0, 0.5), (1.5, 0.5)),
            Err(PlanError::StartOutOfBounds),
        );
    }

    #[test]
    fn goal_out_of_bounds() {
        let grid = grid_from_rows(&[vec![F, F]]);
        let planner = default_planner();
        assert_eq!(
            planner.plan(&grid, (0.5, 0.5), (99.0, 0.5)),
            Err(PlanError::GoalOutOfBounds),
        );
    }

    #[test]
    fn start_on_unknown_cell() {
        let grid = grid_from_rows(&[vec![U, F]]);
        let planner = default_planner();
        assert_eq!(
            planner.plan(&grid, (0.5, 0.5), (1.5, 0.5)),
            Err(PlanError::StartBlocked),
        );
    }

    #[test]
    fn goal_on_lethal_cell() {
        let grid = grid_from_rows(&[vec![F, L]]);
        let planner = default_planner();
        assert_eq!(
            planner.plan(&grid, (0.5, 0.5), (1.5, 0.5)),
            Err(PlanError::GoalBlocked),
        );
    }

    #[test]
    fn goal_on_inscribed_cell() {
        let grid = grid_from_rows(&[vec![F, traversal_cost::INSCRIBED]]);
        let planner = default_planner();
        assert_eq!(
            planner.plan(&grid, (0.5, 0.5), (1.5, 0.5)),
            Err(PlanError::GoalBlocked),
        );
    }

    #[test]
    fn no_path_when_fully_blocked() {
        // Start and goal separated by a full wall, no opening.
        let grid = grid_from_rows(&[vec![F, F, F], vec![L, L, L], vec![F, F, F]]);
        let planner = default_planner();
        assert_eq!(
            planner.plan(&grid, (0.5, 0.5), (0.5, 2.5)),
            Err(PlanError::NoPath),
        );
    }

    #[test]
    fn max_expansions_limit() {
        // Large-ish open grid — the search should hit the expansion limit.
        let row = vec![F; 50];
        let rows: Vec<Vec<u8>> = (0..50).map(|_| row.clone()).collect();
        let grid = grid_from_rows(&rows);

        let planner = AStarPlanner::new(AStarConfig {
            max_expansions: 10,
            ..Default::default()
        });
        assert_eq!(
            planner.plan(&grid, (0.5, 0.5), (49.5, 49.5)),
            Err(PlanError::MaxExpansionsReached),
        );
    }

    // ── Start on blocked cell (robot already there) ─────────────────

    #[test]
    fn start_on_lethal_plans_escape() {
        // Robot is on a LETHAL cell but neighbors are free.
        let grid = grid_from_rows(&[vec![F, F, F], vec![F, L, F], vec![F, F, F]]);
        let planner = default_planner();
        // Start at (1,1) = LETHAL, goal at (2,2) = FREE.
        let result = planner.plan(&grid, (1.5, 1.5), (2.5, 2.5));
        assert!(result.is_ok(), "should allow planning from LETHAL start");
    }

    #[test]
    fn start_on_inscribed_plans_escape() {
        let grid = grid_from_rows(&[vec![F, F], vec![traversal_cost::INSCRIBED, F]]);
        let planner = default_planner();
        let result = planner.plan(&grid, (0.5, 1.5), (1.5, 0.5));
        assert!(result.is_ok(), "should allow planning from INSCRIBED start");
    }

    // ── Cost awareness ──────────────────────────────────────────────

    #[test]
    fn prefers_low_cost_path() {
        // Two corridors: top row has high inflation cost, bottom is free.
        //
        // y=2: F   F   F   F   F
        // y=1: 200 200 200 200 200   ← high inflation
        // y=0: F   F   F   F   F
        //
        // From (0,1) to (4,1): going through y=1 is costly.
        // Planner should prefer going via y=0 or y=2.
        let grid = grid_from_rows(&[
            vec![F, F, F, F, F],           // y=0
            vec![200, 200, 200, 200, 200], // y=1
            vec![F, F, F, F, F],           // y=2
        ]);
        let planner = AStarPlanner::new(AStarConfig {
            cost_weight: 5.0, // strong cost avoidance
            direction_change_penalty: 0.0,
            ..Default::default()
        });

        let result = planner.plan(&grid, (0.5, 1.5), (4.5, 1.5)).unwrap();

        // The path should NOT go straight through the high-cost row.
        // Check that at least one waypoint is on y=0 or y=2.
        let detoured = result
            .waypoints
            .iter()
            .any(|wp| (wp.y - 0.5).abs() < 0.01 || (wp.y - 2.5).abs() < 0.01);
        assert!(detoured, "planner should detour around high-cost row");
    }

    #[test]
    fn zero_cost_weight_ignores_inflation() {
        // Same grid as above, but with zero cost_weight → goes straight.
        let grid = grid_from_rows(&[
            vec![F, F, F, F, F],
            vec![200, 200, 200, 200, 200],
            vec![F, F, F, F, F],
        ]);
        let planner = AStarPlanner::new(AStarConfig {
            cost_weight: 0.0,
            direction_change_penalty: 0.0,
            ..Default::default()
        });

        let result = planner.plan(&grid, (0.5, 1.5), (4.5, 1.5)).unwrap();

        // With zero cost weight, straight path is cheapest.
        assert_eq!(result.waypoints.len(), 2, "should go straight");
    }

    // ── Direction change penalty ────────────────────────────────────

    #[test]
    fn direction_penalty_produces_straighter_path() {
        // Open 10×10 grid. Compare path straightness with/without penalty.
        let row = vec![F; 10];
        let rows: Vec<Vec<u8>> = (0..10).map(|_| row.clone()).collect();
        let grid = grid_from_rows(&rows);

        let no_penalty = AStarPlanner::new(AStarConfig {
            direction_change_penalty: 0.0,
            ..Default::default()
        });
        let with_penalty = AStarPlanner::new(AStarConfig {
            direction_change_penalty: 2.0,
            ..Default::default()
        });

        let r1 = no_penalty.plan(&grid, (0.5, 0.5), (9.5, 9.5)).unwrap();
        let r2 = with_penalty.plan(&grid, (0.5, 0.5), (9.5, 9.5)).unwrap();

        // With high penalty, path should have fewer direction changes → fewer waypoints.
        assert!(
            r2.waypoints.len() <= r1.waypoints.len(),
            "penalty path ({} wps) should be <= no-penalty ({} wps)",
            r2.waypoints.len(),
            r1.waypoints.len(),
        );
    }

    // ── Diagonal corner-cut prevention ──────────────────────────────

    #[test]
    fn no_diagonal_cut_through_wall() {
        // Grid where diagonal would cut through a wall corner:
        //
        // y=1: F  L
        // y=0: L  F
        //
        // Path from (0,1) to (1,0) should NOT go diagonally.
        let grid = grid_from_rows(&[
            vec![L, F], // y=0
            vec![F, L], // y=1
        ]);
        let planner = default_planner();
        let result = planner.plan(&grid, (0.5, 1.5), (1.5, 0.5));
        // No valid path exists because diagonal is blocked and there's
        // no cardinal route through only free cells.
        assert_eq!(result, Err(PlanError::NoPath));
    }

    // ── allow_unknown config ────────────────────────────────────────

    #[test]
    fn unknown_cells_blocked_by_default() {
        let grid = grid_from_rows(&[vec![F, U, F]]);
        let planner = default_planner();
        assert_eq!(
            planner.plan(&grid, (0.5, 0.5), (2.5, 0.5)),
            Err(PlanError::NoPath),
        );
    }

    #[test]
    fn allow_unknown_traverses_through() {
        let grid = grid_from_rows(&[vec![F, U, F]]);
        let planner = AStarPlanner::new(AStarConfig {
            allow_unknown: true,
            ..Default::default()
        });
        let result = planner.plan(&grid, (0.5, 0.5), (2.5, 0.5));
        assert!(result.is_ok());
    }

    // ── Path simplification ─────────────────────────────────────────

    #[test]
    fn collinear_points_removed() {
        // 10×1 corridor → raw path has 10 cells, simplified to 2 (start + goal).
        let grid = grid_from_rows(&[vec![F; 10]]);
        let planner = AStarPlanner::new(AStarConfig {
            direction_change_penalty: 0.0,
            ..Default::default()
        });
        let result = planner.plan(&grid, (0.5, 0.5), (9.5, 0.5)).unwrap();
        assert_eq!(result.waypoints.len(), 2);
    }

    #[test]
    fn bend_points_preserved() {
        // L-shaped path: must have at least 3 waypoints (start, bend, goal).
        //
        // y=2: L  L  F
        // y=1: L  L  F
        // y=0: F  F  F
        let grid = grid_from_rows(&[
            vec![F, F, F], // y=0
            vec![L, L, F], // y=1
            vec![L, L, F], // y=2
        ]);
        let planner = default_planner();
        let result = planner.plan(&grid, (0.5, 0.5), (2.5, 2.5)).unwrap();
        assert!(
            result.waypoints.len() >= 3,
            "L-shaped path needs >= 3 waypoints, got {}",
            result.waypoints.len(),
        );
    }

    // ── Heuristic ───────────────────────────────────────────────────

    #[test]
    fn octile_heuristic_cardinal() {
        // Horizontal distance of 5 cells.
        let h = octile_heuristic(0, 0, 5, 0);
        assert!((h - 5.0).abs() < 1e-10);
    }

    #[test]
    fn octile_heuristic_diagonal() {
        // Pure diagonal of 3 cells.
        let h = octile_heuristic(0, 0, 3, 3);
        let expected = 3.0 * std::f64::consts::SQRT_2;
        assert!((h - expected).abs() < 1e-10);
    }

    #[test]
    fn octile_heuristic_mixed() {
        // 4 horizontal + 2 diagonal.
        let h = octile_heuristic(0, 0, 4, 2);
        let expected = 4.0 + (std::f64::consts::SQRT_2 - 1.0) * 2.0;
        assert!((h - expected).abs() < 1e-10);
    }

    // ── Error display ───────────────────────────────────────────────

    #[test]
    fn error_display() {
        assert_eq!(
            PlanError::NoPath.to_string(),
            "no path found between start and goal",
        );
        assert_eq!(
            PlanError::GoalBlocked.to_string(),
            "goal position is blocked (INSCRIBED/LETHAL/UNKNOWN)",
        );
    }

    // ── Integration: PlannedPath feeds into PathFollower ─────────────

    #[test]
    // RATIONALE: `planned`/`planner` share a stem ("plan") by design —
    // `planner` is the A* planner instance, `planned` is its output.
    #[allow(clippy::similar_names)]
    fn planned_path_feeds_into_waypoint_planner() {
        use probe_robot::KinematicsModel;
        use probe_robot::PathFollower;

        // Plan a path on a simple grid.
        let grid = grid_from_rows(&[
            vec![F, F, F, F, F],
            vec![F, F, F, F, F],
            vec![L, L, L, L, F],
            vec![F, F, F, F, F],
            vec![F, F, F, F, F],
        ]);
        let planner = default_planner();
        let planned = planner.plan(&grid, (0.5, 0.5), (0.5, 4.5)).unwrap();

        // Feed into PathFollower.
        let mut follower = PathFollower::new(KinematicsModel::Differential, 1.5, 1.0);
        follower.set_waypoints(planned.waypoints.clone());

        assert!(!follower.is_complete());
        assert_eq!(follower.remaining(), planned.waypoints.len());

        // Robot at start → should produce a velocity command.
        let cmd = follower.compute_velocity(0.5, 0.5, 0.0);
        // Near the first waypoint, so it depends on threshold, but
        // the integration point is that set_waypoints works.
        assert!(
            follower.remaining() > 0 || cmd.is_stopped(),
            "planner integration: follower should accept planned waypoints",
        );
    }
}
