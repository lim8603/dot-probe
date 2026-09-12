//! `TraversalGrid` — layered 2D cost grid for path planning and obstacle avoidance.
//!
//! The grid is a robot-owned runtime artifact (not part of [`WorldModel`]).
//! It is built from the world model's geometry/semantic layers at startup,
//! updated with sensor data every perception cycle, and queried by
//! navigation algorithms (A*, DWA) and safety checks.
//!
//! # Layer pipeline
//!
//! ```text
//! recompute()
//!   1. reset all cells to FREE
//!   2. StaticTraversalLayer  — rasterize walls/obstacles/keepout zones
//!   3. DynamicObstacleLayer  — stamp sensor-detected obstacles
//!   4. InflationLayer        — expand LETHAL cells with exponential decay
//! ```
//!
//! # References
//!
//! - ADR-006 §1.1 (Algorithm Port architecture)
//! - TASK-029 plan (session #016)

use std::any::Any;

use probe_robot::{GridMetadata, ObstaclePoint, traversal_cost};
use probe_world::layer::{GeometryLayer, SemanticLayer};
use probe_world::types::ZoneTaxonomy;

// ── TraversalLayer trait ──────────────────────────────────────────────

/// A pluggable layer that contributes cost values to the traversal grid.
///
/// Layers are applied in registration order during [`TraversalGrid::recompute`].
/// Each layer reads the current cell buffer and writes higher costs via `max`.
pub trait TraversalLayer: Send + Sync {
    /// Layer name for diagnostics / logging.
    fn name(&self) -> &str;

    /// Paint this layer's costs onto `cells`.
    ///
    /// Implementations should use `cells[i] = cells[i].max(cost)` to avoid
    /// overwriting higher costs from earlier layers.
    fn apply(&self, cells: &mut [u8], meta: &GridMetadata);

    /// Downcast to concrete type for layer-specific mutation.
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

// ── TraversalGrid ─────────────────────────────────────────────────────

/// Configuration for constructing a [`TraversalGrid`].
#[derive(Debug, Clone)]
pub struct TraversalConfig {
    /// Meters per cell edge (e.g. 0.05 = 5 cm).
    pub resolution: f64,
    /// Robot inscribed radius in meters — cells within this distance of
    /// a LETHAL cell are marked INSCRIBED.
    pub inscribed_radius: f64,
    /// Inflation radius in meters — cells beyond inscribed but within
    /// this distance get exponentially decaying costs.
    pub inflation_radius: f64,
    /// Dynamic obstacle time-to-live in milliseconds.
    pub obstacle_ttl_ms: u64,
    /// Half-width of the rolling window in meters. The grid covers a
    /// square of `2 × window_radius` centered on the robot.
    ///
    /// Set to `0.0` to cover the entire map (legacy behavior).
    /// Default: `25.0` (50 m × 50 m window → 1000×1000 cells at 5 cm).
    pub window_radius: f64,
}

impl Default for TraversalConfig {
    fn default() -> Self {
        Self {
            resolution: 0.05,
            inscribed_radius: 0.35,
            inflation_radius: 0.8,
            obstacle_ttl_ms: 3000,
            window_radius: 25.0,
        }
    }
}

/// A 2D cost grid for navigation — fuses static map data and dynamic
/// sensor observations through a layered architecture.
pub struct TraversalGrid {
    meta: GridMetadata,
    cells: Vec<u8>,
    layers: Vec<Box<dyn TraversalLayer>>,
}

impl TraversalGrid {
    /// Build a traversal grid from world model layers.
    ///
    /// `center` is the initial robot position (world frame). When
    /// `config.window_radius > 0`, the grid covers a rolling window
    /// of `2 × window_radius` centered on this point.
    ///
    /// When `window_radius == 0`, the grid covers the full map bounds
    /// (legacy behavior, suitable for small maps and tests).
    ///
    /// 1. Computes grid bounds (windowed or full).
    /// 2. Creates the three standard layers (static → dynamic → inflation).
    /// 3. Runs initial [`recompute`](Self::recompute).
    #[must_use]
    pub fn from_world_model(
        geometry: &GeometryLayer,
        semantic: &SemanticLayer,
        config: &TraversalConfig,
        center: (f64, f64),
    ) -> Self {
        let meta = Self::compute_window_meta(geometry, config, center);

        let static_layer = StaticTraversalLayer::new(geometry, semantic, &meta);
        let dynamic_layer = DynamicObstacleLayer::new(config.obstacle_ttl_ms);
        let inflation_layer = InflationLayer::new(
            config.inscribed_radius,
            config.inflation_radius,
            config.resolution,
        );

        let cells = vec![traversal_cost::FREE; meta.cell_count()];
        let layers: Vec<Box<dyn TraversalLayer>> = vec![
            Box::new(static_layer),
            Box::new(dynamic_layer),
            Box::new(inflation_layer),
        ];

        let mut grid = Self {
            meta,
            cells,
            layers,
        };
        grid.recompute();
        grid
    }

    /// Move the grid window to a new center position.
    ///
    /// Rebuilds the static layer for the new window area and runs
    /// [`recompute`](Self::recompute). Dynamic obstacles outside the
    /// new window are naturally clipped during layer application.
    ///
    /// Call this when the robot moves significantly (e.g., > 5 m from
    /// the current center). Frequent small moves don't need recentering.
    pub fn recenter(
        &mut self,
        center: (f64, f64),
        geometry: &GeometryLayer,
        semantic: &SemanticLayer,
        config: &TraversalConfig,
    ) {
        let new_meta = Self::compute_window_meta(geometry, config, center);

        // Rebuild static layer for new window.
        for layer in &mut self.layers {
            if let Some(static_layer) = layer.as_any_mut().downcast_mut::<StaticTraversalLayer>() {
                static_layer.rebuild(geometry, semantic, &new_meta);
                break;
            }
        }

        // Reallocate cell buffer for new dimensions.
        let new_count = new_meta.cell_count();
        self.cells = vec![traversal_cost::FREE; new_count];
        self.meta = new_meta;
        self.recompute();
    }

    /// Current window center in world coordinates.
    ///
    /// SAFETY: `width`/`height` are grid cell counts. Practical grids stay
    /// well under 10^6 cells, which is inside the f64 mantissa (2^52).
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn center(&self) -> (f64, f64) {
        let cx = self.meta.origin_x + (self.meta.width as f64 * self.meta.resolution) / 2.0;
        let cy = self.meta.origin_y + (self.meta.height as f64 * self.meta.resolution) / 2.0;
        (cx, cy)
    }

    /// Compute grid metadata for a window centered on `center`.
    ///
    /// SAFETY: `.ceil() as usize` is applied to non-negative quantities
    /// (`max - min`, `side = 2r`) divided by a positive `resolution`. Sign-loss
    /// is impossible (`.ceil()` on non-negative f64); truncation is bounded
    /// by practical map dimensions (≤ 10^5 cells).
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn compute_window_meta(
        geometry: &GeometryLayer,
        config: &TraversalConfig,
        center: (f64, f64),
    ) -> GridMetadata {
        if config.window_radius <= 0.0 {
            // Legacy: full-map bounds.
            let (min_x, min_y, max_x, max_y) = compute_bounds(geometry, config.resolution);
            let width = (((max_x - min_x) / config.resolution).ceil() as usize).max(1);
            let height = (((max_y - min_y) / config.resolution).ceil() as usize).max(1);
            GridMetadata {
                width,
                height,
                resolution: config.resolution,
                origin_x: min_x,
                origin_y: min_y,
            }
        } else {
            let r = config.window_radius;
            let side = 2.0 * r;
            let width = (side / config.resolution).ceil() as usize;
            let height = width; // square window
            GridMetadata {
                width: width.max(1),
                height: height.max(1),
                resolution: config.resolution,
                origin_x: center.0 - r,
                origin_y: center.1 - r,
            }
        }
    }

    /// Build from pre-computed metadata and layers (for testing / custom setups).
    #[must_use]
    pub fn new(meta: GridMetadata, layers: Vec<Box<dyn TraversalLayer>>) -> Self {
        let cells = vec![traversal_cost::FREE; meta.cell_count()];
        let mut grid = Self {
            meta,
            cells,
            layers,
        };
        grid.recompute();
        grid
    }

    // ── Queries ────────────────────────────────────────────────────────

    /// Cost at a world coordinate. Returns `UNKNOWN` if outside the grid.
    #[must_use]
    pub fn traversal_at(&self, wx: f64, wy: f64) -> u8 {
        match self.meta.world_to_grid(wx, wy) {
            Some((gx, gy)) => self.cells[self.meta.index(gx, gy)],
            None => traversal_cost::UNKNOWN,
        }
    }

    /// Whether a world point is definitely blocked (LETHAL or UNKNOWN).
    #[must_use]
    pub fn is_lethal(&self, wx: f64, wy: f64) -> bool {
        let cost = self.traversal_at(wx, wy);
        cost >= traversal_cost::LETHAL
    }

    /// Whether a world point is safely passable (below INSCRIBED).
    #[must_use]
    pub fn is_passable(&self, wx: f64, wy: f64) -> bool {
        self.traversal_at(wx, wy) < traversal_cost::INSCRIBED
    }

    /// Grid metadata (dimensions, resolution, origin).
    #[must_use]
    pub fn metadata(&self) -> &GridMetadata {
        &self.meta
    }

    /// Raw cell buffer (read-only).
    #[must_use]
    pub fn cells(&self) -> &[u8] {
        &self.cells
    }

    /// Grid width in cells.
    #[must_use]
    pub fn width(&self) -> usize {
        self.meta.width
    }

    /// Grid height in cells.
    #[must_use]
    pub fn height(&self) -> usize {
        self.meta.height
    }

    // ── Mutation ───────────────────────────────────────────────────────

    /// Add dynamic obstacle points (from sensor data).
    ///
    /// Call this before [`recompute`](Self::recompute) each perception cycle.
    pub fn add_dynamic_obstacles(&mut self, obstacles: &[ObstaclePoint]) {
        for layer in &mut self.layers {
            if let Some(dynamic) = as_dynamic_mut(layer.as_mut()) {
                dynamic.add_obstacles(obstacles);
                return;
            }
        }
    }

    /// Expire old dynamic obstacles based on the current timestamp.
    pub fn expire_dynamic(&mut self, now_ms: u64) {
        for layer in &mut self.layers {
            if let Some(dynamic) = as_dynamic_mut(layer.as_mut()) {
                dynamic.expire(now_ms);
                return;
            }
        }
    }

    /// Reset all cells and re-apply every layer in order.
    pub fn recompute(&mut self) {
        self.cells.fill(traversal_cost::FREE);
        for layer in &self.layers {
            layer.apply(&mut self.cells, &self.meta);
        }
    }
}

// RATIONALE: `cells: Vec<u8>` is intentionally omitted from Debug output.
// A rolling-window grid holds up to ~10^5 cells; dumping the raw buffer
// would flood diagnostic logs. The summary (width × height × resolution +
// layer count) gives enough context for debugging.
#[allow(clippy::missing_fields_in_debug)]
impl std::fmt::Debug for TraversalGrid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TraversalGrid")
            .field("width", &self.meta.width)
            .field("height", &self.meta.height)
            .field("resolution", &self.meta.resolution)
            .field("layers", &self.layers.len())
            .finish()
    }
}

// ── StaticTraversalLayer ──────────────────────────────────────────────

/// Rasterizes walls, obstacles, walkable boundaries, and keepout zones
/// from the world model into a cached cell buffer.
///
/// The cache is rebuilt when the window moves via [`rebuild`](Self::rebuild).
pub struct StaticTraversalLayer {
    cached_cells: Vec<u8>,
}

impl StaticTraversalLayer {
    /// Rasterize geometry + semantic layers into a cell buffer.
    fn new(geometry: &GeometryLayer, semantic: &SemanticLayer, meta: &GridMetadata) -> Self {
        let cached_cells = Self::rasterize(geometry, semantic, meta);
        Self { cached_cells }
    }

    /// Rebuild the static cache for a new window position.
    fn rebuild(&mut self, geometry: &GeometryLayer, semantic: &SemanticLayer, meta: &GridMetadata) {
        self.cached_cells = Self::rasterize(geometry, semantic, meta);
    }

    fn rasterize(
        geometry: &GeometryLayer,
        semantic: &SemanticLayer,
        meta: &GridMetadata,
    ) -> Vec<u8> {
        let mut cached_cells = vec![traversal_cost::UNKNOWN; meta.cell_count()];

        // 1. Mark walkable areas as FREE.
        for wa in &geometry.walkable_areas {
            stamp_polygon(&mut cached_cells, &wa.polygon, meta, traversal_cost::FREE);
        }

        // 2. Mark obstacles as LETHAL.
        for obs in &geometry.obstacles {
            stamp_polygon(
                &mut cached_cells,
                &obs.polygon,
                meta,
                traversal_cost::LETHAL,
            );
        }

        // 3. Mark structures (walls, columns) as LETHAL.
        for structure in &geometry.structures {
            stamp_polygon(
                &mut cached_cells,
                &structure.polygon,
                meta,
                traversal_cost::LETHAL,
            );
        }

        // 4. Mark Safety zones as LETHAL (keepout).
        for zone in &semantic.zones {
            if zone.tags.contains(&ZoneTaxonomy::Safety) {
                stamp_polygon(
                    &mut cached_cells,
                    &zone.polygon,
                    meta,
                    traversal_cost::LETHAL,
                );
            }
        }

        cached_cells
    }
}

impl TraversalLayer for StaticTraversalLayer {
    fn name(&self) -> &'static str {
        "StaticTraversalLayer"
    }

    fn apply(&self, cells: &mut [u8], _meta: &GridMetadata) {
        debug_assert_eq!(cells.len(), self.cached_cells.len());
        for (dst, &src) in cells.iter_mut().zip(self.cached_cells.iter()) {
            *dst = (*dst).max(src);
        }
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

// ── DynamicObstacleLayer ──────────────────────────────────────────────

/// Tracks sensor-detected obstacles with time-based expiration.
pub struct DynamicObstacleLayer {
    points: Vec<ObstaclePoint>,
    ttl_ms: u64,
}

impl DynamicObstacleLayer {
    fn new(ttl_ms: u64) -> Self {
        Self {
            points: Vec::new(),
            ttl_ms,
        }
    }

    /// Add new obstacle observations.
    pub fn add_obstacles(&mut self, obstacles: &[ObstaclePoint]) {
        self.points.extend_from_slice(obstacles);
    }

    /// Remove observations older than `now_ms - ttl`.
    pub fn expire(&mut self, now_ms: u64) {
        let cutoff = now_ms.saturating_sub(self.ttl_ms);
        self.points.retain(|p| p.timestamp_ms >= cutoff);
    }

    /// Number of currently tracked points.
    #[must_use]
    pub fn point_count(&self) -> usize {
        self.points.len()
    }
}

impl TraversalLayer for DynamicObstacleLayer {
    fn name(&self) -> &'static str {
        "DynamicObstacleLayer"
    }

    fn apply(&self, cells: &mut [u8], meta: &GridMetadata) {
        for pt in &self.points {
            if let Some((gx, gy)) = meta.world_to_grid(pt.x, pt.y) {
                let idx = meta.index(gx, gy);
                cells[idx] = cells[idx].max(traversal_cost::LETHAL);
            }
        }
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

// ── InflationLayer ────────────────────────────────────────────────────

/// Expands LETHAL cells outward with exponential cost decay.
///
/// - Cells within `inscribed_radius` → `INSCRIBED` (253).
/// - Cells within `inflation_radius` → exponentially decaying (252 → 1).
/// - Cells beyond `inflation_radius` → unchanged.
///
/// The inflation kernel (cell offset → cost) is pre-computed at construction
/// time, so `apply()` requires no `sqrt` calls.
pub struct InflationLayer {
    /// Pre-computed kernel: `(dx_cells, dy_cells, cost)` for every cell offset
    /// within `inflation_radius` that has cost > FREE.
    kernel: Vec<(isize, isize, u8)>,
}

impl InflationLayer {
    // SAFETY: `(inflation_radius / resolution).ceil() as usize` — both inputs
    // are non-negative meters, `.ceil()` keeps the value non-negative; cell
    // radius stays well under usize max (practical ≤ 10^3).
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn new(inscribed_radius: f64, inflation_radius: f64, resolution: f64) -> Self {
        let cell_inflation_radius = (inflation_radius / resolution).ceil() as usize;
        let kernel = Self::build_kernel(
            inscribed_radius,
            inflation_radius,
            resolution,
            cell_inflation_radius,
        );
        Self { kernel }
    }

    /// Pre-compute all (dx, dy, cost) entries for the inflation kernel.
    ///
    /// SAFETY:
    /// - `cell_radius as isize`: practical ≤ ~10^3 (inflation radius divided
    ///   by meter-scale resolution), well under `isize::MAX`.
    /// - `((2*r + 1)^2) as usize`: `r ≥ 0`, product is non-negative and
    ///   bounded by `(2*10^3 + 1)^2 ≈ 4×10^6`, inside usize.
    /// - `dx`/`dy as f64`: range `[-r, r]`, `|r| ≤ 10^3`, inside f64 mantissa.
    #[allow(
        clippy::cast_possible_wrap,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn build_kernel(
        inscribed_radius: f64,
        inflation_radius: f64,
        resolution: f64,
        cell_radius: usize,
    ) -> Vec<(isize, isize, u8)> {
        let r = cell_radius as isize;
        let mut kernel = Vec::with_capacity(((2 * r + 1) * (2 * r + 1)) as usize);
        for dy in -r..=r {
            for dx in -r..=r {
                let dist =
                    ((dx as f64 * resolution).powi(2) + (dy as f64 * resolution).powi(2)).sqrt();
                let cost = cost_at_distance(inscribed_radius, inflation_radius, dist);
                if cost > traversal_cost::FREE {
                    kernel.push((dx, dy, cost));
                }
            }
        }
        kernel
    }
}

impl TraversalLayer for InflationLayer {
    fn name(&self) -> &'static str {
        "InflationLayer"
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    // SAFETY: `usize ↔ isize` casts are bounded by the grid cell count
    // (meta.width × meta.height ≤ ~10^5), well within isize range. The
    // `as usize` casts at the inner loop are guarded by the explicit
    // `gx >= 0 && gy >= 0 && gx < w && gy < h` range check directly above.
    #[allow(clippy::cast_possible_wrap, clippy::cast_sign_loss)]
    fn apply(&self, cells: &mut [u8], meta: &GridMetadata) {
        // Collect LETHAL cell positions first (avoid aliasing issues).
        let mut lethal_positions = Vec::with_capacity(256);
        for gy in 0..meta.height {
            for gx in 0..meta.width {
                if cells[gy * meta.width + gx] == traversal_cost::LETHAL {
                    lethal_positions.push((gx as isize, gy as isize));
                }
            }
        }

        let w = meta.width as isize;
        let h = meta.height as isize;

        // Apply pre-computed kernel around each LETHAL cell — no sqrt needed.
        for &(lx, ly) in &lethal_positions {
            for &(dx, dy, cost) in &self.kernel {
                let gx = lx + dx;
                let gy = ly + dy;
                if gx >= 0 && gy >= 0 && gx < w && gy < h {
                    let idx = (gy as usize) * meta.width + (gx as usize);
                    cells[idx] = cells[idx].max(cost);
                }
            }
        }
    }
}

// ── Helpers ───────────────────────────────────────────────────────────

/// Compute inflated cost for a cell at `distance` meters from a LETHAL cell.
///
/// SAFETY: `(252.0 * decay) as u8` — `decay = exp(-2*ratio)` ∈ (0, 1] for
/// `ratio ∈ [0, 1]`, so the product is in `(0, 252]`, inside u8 range and
/// always non-negative.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn cost_at_distance(inscribed_radius: f64, inflation_radius: f64, distance: f64) -> u8 {
    if distance <= inscribed_radius {
        return traversal_cost::INSCRIBED;
    }
    if distance >= inflation_radius {
        return traversal_cost::FREE;
    }
    let denom = inflation_radius - inscribed_radius;
    if denom < 1e-12 {
        return traversal_cost::INSCRIBED;
    }
    // Exponential decay from INSCRIBED-1 (252) down to 1.
    let ratio = (distance - inscribed_radius) / denom;
    let decay = (-2.0 * ratio).exp();
    let cost = (252.0 * decay) as u8;
    cost.max(1) // minimum 1 in inflation zone
}

/// Compute grid bounding box from walkable areas (with one-cell padding).
fn compute_bounds(geometry: &GeometryLayer, resolution: f64) -> (f64, f64, f64, f64) {
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;

    for wa in &geometry.walkable_areas {
        for &[x, y] in &wa.polygon.vertices {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
    }

    // Fallback: use obstacles/structures if no walkable areas defined.
    if min_x == f64::INFINITY {
        for obs in &geometry.obstacles {
            for &[x, y] in &obs.polygon.vertices {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
        for s in &geometry.structures {
            for &[x, y] in &s.polygon.vertices {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }

    // Default 1×1 meter if completely empty.
    if min_x == f64::INFINITY {
        return (0.0, 0.0, 1.0, 1.0);
    }

    // One-cell padding.
    min_x -= resolution;
    min_y -= resolution;
    max_x += resolution;
    max_y += resolution;

    (min_x, min_y, max_x, max_y)
}

/// Compute grid-space bounding box for a polygon's vertices.
///
/// RATIONALE: `min_wx`/`min_wy`/`max_wx`/`max_wy` follow the conventional
/// axis-aligned bounding-box naming for 2D world coordinates; the `w`
/// (world) prefix disambiguates from grid-space indices.
#[allow(clippy::similar_names)]
fn polygon_grid_bounds(
    vertices: &[[f64; 2]],
    meta: &GridMetadata,
) -> ((usize, usize), (usize, usize)) {
    let mut min_wx = f64::INFINITY;
    let mut min_wy = f64::INFINITY;
    let mut max_wx = f64::NEG_INFINITY;
    let mut max_wy = f64::NEG_INFINITY;

    for &[x, y] in vertices {
        min_wx = min_wx.min(x);
        min_wy = min_wy.min(y);
        max_wx = max_wx.max(x);
        max_wy = max_wy.max(y);
    }

    let min = meta.world_to_grid(min_wx, min_wy).unwrap_or((0, 0));
    let max = meta
        .world_to_grid(max_wx, max_wy)
        .unwrap_or((meta.width.saturating_sub(1), meta.height.saturating_sub(1)));

    (min, max)
}

/// Rasterize a polygon into cells, setting each covered cell to `cost`.
fn stamp_polygon(
    cells: &mut [u8],
    polygon: &probe_world::types::Polygon,
    meta: &GridMetadata,
    cost: u8,
) {
    let (bb_min, bb_max) = polygon_grid_bounds(&polygon.vertices, meta);
    for gy in bb_min.1..=bb_max.1 {
        for gx in bb_min.0..=bb_max.0 {
            let (wx, wy) = meta.grid_to_world(gx, gy);
            if polygon.contains_point(wx, wy) {
                cells[meta.index(gx, gy)] = cost;
            }
        }
    }
}

/// Downcast helper — access the dynamic obstacle layer for mutation.
fn as_dynamic_mut(layer: &mut dyn TraversalLayer) -> Option<&mut DynamicObstacleLayer> {
    layer.as_any_mut().downcast_mut::<DynamicObstacleLayer>()
}

// ── Tests ─────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use probe_world::layer::{Obstacle, Structure, WalkableArea};
    use probe_world::types::Polygon;

    fn simple_geometry() -> GeometryLayer {
        GeometryLayer {
            walkable_areas: vec![WalkableArea {
                id: "wa-1".into(),
                polygon: Polygon::new(vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]]),
            }],
            obstacles: vec![Obstacle {
                id: "obs-1".into(),
                polygon: Polygon::new(vec![[4.0, 4.0], [6.0, 4.0], [6.0, 6.0], [4.0, 6.0]]),
                obstacle_type: Some("column".into()),
            }],
            structures: vec![],
        }
    }

    fn simple_semantic() -> SemanticLayer {
        SemanticLayer {
            zones: vec![],
            equipments: vec![],
            ports: vec![],
        }
    }

    fn default_config() -> TraversalConfig {
        TraversalConfig {
            resolution: 0.5,
            inscribed_radius: 0.3,
            inflation_radius: 1.0,
            obstacle_ttl_ms: 3000,
            window_radius: 0.0, // full-map for legacy tests
        }
    }

    // ── GridMetadata tests ──────────────────────────────────────────

    #[test]
    fn world_to_grid_basic() {
        let meta = GridMetadata {
            width: 20,
            height: 20,
            resolution: 0.5,
            origin_x: 0.0,
            origin_y: 0.0,
        };
        assert_eq!(meta.world_to_grid(0.0, 0.0), Some((0, 0)));
        assert_eq!(meta.world_to_grid(0.5, 0.5), Some((1, 1)));
        assert_eq!(meta.world_to_grid(9.9, 9.9), Some((19, 19)));
    }

    #[test]
    fn world_to_grid_out_of_bounds() {
        let meta = GridMetadata {
            width: 10,
            height: 10,
            resolution: 1.0,
            origin_x: 0.0,
            origin_y: 0.0,
        };
        assert_eq!(meta.world_to_grid(-0.1, 0.0), None);
        assert_eq!(meta.world_to_grid(10.0, 0.0), None);
        assert_eq!(meta.world_to_grid(0.0, -0.1), None);
    }

    #[test]
    fn grid_to_world_cell_center() {
        let meta = GridMetadata {
            width: 10,
            height: 10,
            resolution: 1.0,
            origin_x: 0.0,
            origin_y: 0.0,
        };
        let (wx, wy) = meta.grid_to_world(0, 0);
        assert!((wx - 0.5).abs() < 1e-10);
        assert!((wy - 0.5).abs() < 1e-10);
    }

    #[test]
    fn world_grid_roundtrip() {
        let meta = GridMetadata {
            width: 100,
            height: 100,
            resolution: 0.1,
            origin_x: -5.0,
            origin_y: -5.0,
        };
        let (gx, gy) = meta.world_to_grid(0.0, 0.0).unwrap();
        let (wx, wy) = meta.grid_to_world(gx, gy);
        assert!((wx - 0.05).abs() < 1e-10); // cell center
        assert!((wy - 0.05).abs() < 1e-10);
    }

    // ── TraversalGrid construction ──────────────────────────────────

    #[test]
    fn from_world_model_creates_grid() {
        let grid = TraversalGrid::from_world_model(
            &simple_geometry(),
            &simple_semantic(),
            &default_config(),
            (5.0, 5.0),
        );
        assert!(grid.width() > 0);
        assert!(grid.height() > 0);
        assert_eq!(grid.cells().len(), grid.width() * grid.height());
    }

    #[test]
    fn free_space_is_passable() {
        let grid = TraversalGrid::from_world_model(
            &simple_geometry(),
            &simple_semantic(),
            &default_config(),
            (5.0, 5.0),
        );
        // Center of walkable area, away from obstacle
        assert!(grid.is_passable(1.0, 1.0));
        assert!(!grid.is_lethal(1.0, 1.0));
    }

    #[test]
    fn obstacle_is_lethal() {
        let grid = TraversalGrid::from_world_model(
            &simple_geometry(),
            &simple_semantic(),
            &default_config(),
            (5.0, 5.0),
        );
        // Center of obstacle (4..6, 4..6)
        assert!(grid.is_lethal(5.0, 5.0));
        assert!(!grid.is_passable(5.0, 5.0));
    }

    #[test]
    fn outside_grid_is_unknown() {
        let grid = TraversalGrid::from_world_model(
            &simple_geometry(),
            &simple_semantic(),
            &default_config(),
            (5.0, 5.0),
        );
        assert_eq!(grid.traversal_at(100.0, 100.0), traversal_cost::UNKNOWN);
        assert!(grid.is_lethal(100.0, 100.0)); // UNKNOWN >= LETHAL
    }

    #[test]
    fn outside_walkable_is_unknown() {
        let config = TraversalConfig {
            inflation_radius: 0.0,
            inscribed_radius: 0.0,
            ..default_config()
        };
        let grid = TraversalGrid::from_world_model(
            &simple_geometry(),
            &simple_semantic(),
            &config,
            (5.0, 5.0),
        );
        // Outside walkable area but within grid bounds — still UNKNOWN
        // because compute_bounds adds padding beyond the walkable polygon.
        assert_eq!(grid.traversal_at(-0.4, -0.4), traversal_cost::UNKNOWN);
    }

    // ── StaticTraversalLayer: structures ─────────────────────────────

    #[test]
    fn structures_marked_lethal() {
        let geo = GeometryLayer {
            walkable_areas: vec![WalkableArea {
                id: "wa".into(),
                polygon: Polygon::new(vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]]),
            }],
            obstacles: vec![],
            structures: vec![Structure {
                id: "wall-1".into(),
                polygon: Polygon::new(vec![[2.0, 2.0], [3.0, 2.0], [3.0, 3.0], [2.0, 3.0]]),
                structure_type: Some("wall".into()),
            }],
        };
        let config = TraversalConfig {
            inflation_radius: 0.0,
            inscribed_radius: 0.0,
            ..default_config()
        };
        let grid = TraversalGrid::from_world_model(&geo, &simple_semantic(), &config, (5.0, 5.0));
        assert!(grid.is_lethal(2.5, 2.5));
    }

    // ── StaticTraversalLayer: safety zones ───────────────────────────

    #[test]
    fn safety_zone_marked_lethal() {
        use probe_world::entity::Zone;

        let semantic = SemanticLayer {
            zones: vec![Zone {
                enabled: true,
                id: "keepout".into(),
                label: None,
                polygon: Polygon::new(vec![[7.0, 7.0], [9.0, 7.0], [9.0, 9.0], [7.0, 9.0]]),
                tags: vec![ZoneTaxonomy::Safety],
                rules_ref: None,
                work_instruction_ref: None,
            }],
            equipments: vec![],
            ports: vec![],
        };
        let config = TraversalConfig {
            inflation_radius: 0.0,
            inscribed_radius: 0.0,
            ..default_config()
        };
        let grid =
            TraversalGrid::from_world_model(&simple_geometry(), &semantic, &config, (5.0, 5.0));
        assert!(grid.is_lethal(8.0, 8.0));
    }

    // ── DynamicObstacleLayer ────────────────────────────────────────

    #[test]
    fn dynamic_obstacle_marks_lethal() {
        let config = TraversalConfig {
            inflation_radius: 0.0,
            inscribed_radius: 0.0,
            ..default_config()
        };
        let mut grid = TraversalGrid::from_world_model(
            &simple_geometry(),
            &simple_semantic(),
            &config,
            (5.0, 5.0),
        );
        assert!(grid.is_passable(1.0, 1.0));

        grid.add_dynamic_obstacles(&[ObstaclePoint {
            x: 1.0,
            y: 1.0,
            timestamp_ms: 1000,
        }]);
        grid.recompute();

        assert!(grid.is_lethal(1.0, 1.0));
    }

    #[test]
    fn dynamic_obstacle_expires() {
        let config = TraversalConfig {
            inflation_radius: 0.0,
            inscribed_radius: 0.0,
            obstacle_ttl_ms: 1000,
            ..default_config()
        };
        let mut grid = TraversalGrid::from_world_model(
            &simple_geometry(),
            &simple_semantic(),
            &config,
            (5.0, 5.0),
        );

        grid.add_dynamic_obstacles(&[ObstaclePoint {
            x: 1.0,
            y: 1.0,
            timestamp_ms: 1000,
        }]);
        grid.recompute();
        assert!(grid.is_lethal(1.0, 1.0));

        grid.expire_dynamic(2500);
        grid.recompute();
        assert!(grid.is_passable(1.0, 1.0));
    }

    // ── InflationLayer ──────────────────────────────────────────────

    #[test]
    fn inflation_expands_around_obstacle() {
        let config = TraversalConfig {
            resolution: 0.5,
            inscribed_radius: 0.3,
            inflation_radius: 1.5,
            obstacle_ttl_ms: 3000,
            window_radius: 0.0,
        };
        let grid = TraversalGrid::from_world_model(
            &simple_geometry(),
            &simple_semantic(),
            &config,
            (5.0, 5.0),
        );

        // Cell right next to obstacle edge should have non-zero cost.
        let cost_near = grid.traversal_at(3.5, 5.0);
        // Cell far from obstacle should be free.
        let cost_far = grid.traversal_at(1.0, 1.0);

        assert!(
            cost_near > traversal_cost::FREE,
            "near obstacle: {cost_near}"
        );
        assert_eq!(cost_far, traversal_cost::FREE);
    }

    #[test]
    fn inflation_cost_decreases_with_distance() {
        let config = TraversalConfig {
            resolution: 0.25,
            inscribed_radius: 0.2,
            inflation_radius: 2.0,
            obstacle_ttl_ms: 3000,
            window_radius: 0.0,
        };
        let grid = TraversalGrid::from_world_model(
            &simple_geometry(),
            &simple_semantic(),
            &config,
            (5.0, 5.0),
        );

        let cost_close = grid.traversal_at(3.5, 5.0);
        let cost_mid = grid.traversal_at(2.5, 5.0);
        let cost_far = grid.traversal_at(1.5, 5.0);

        assert!(cost_close >= cost_mid, "close={cost_close}, mid={cost_mid}");
        assert!(cost_mid >= cost_far, "mid={cost_mid}, far={cost_far}");
    }

    #[test]
    fn inflation_layer_cost_at_distance() {
        let (inscribed, inflation) = (0.3, 1.0);
        assert_eq!(
            cost_at_distance(inscribed, inflation, 0.0),
            traversal_cost::INSCRIBED
        );
        assert_eq!(
            cost_at_distance(inscribed, inflation, 0.3),
            traversal_cost::INSCRIBED
        );
        assert_eq!(
            cost_at_distance(inscribed, inflation, 1.5),
            traversal_cost::FREE
        );
        let mid_cost = cost_at_distance(inscribed, inflation, 0.5);
        assert!(mid_cost > 0 && mid_cost < traversal_cost::INSCRIBED);
    }

    // ── Recompute idempotency ───────────────────────────────────────

    #[test]
    fn recompute_is_idempotent() {
        let mut grid = TraversalGrid::from_world_model(
            &simple_geometry(),
            &simple_semantic(),
            &default_config(),
            (5.0, 5.0),
        );
        let cells_first = grid.cells().to_vec();
        grid.recompute();
        let cells_second = grid.cells().to_vec();
        assert_eq!(cells_first, cells_second);
    }

    // ── Empty world ─────────────────────────────────────────────────

    #[test]
    fn empty_geometry_produces_minimal_grid() {
        let grid = TraversalGrid::from_world_model(
            &GeometryLayer::default(),
            &simple_semantic(),
            &default_config(),
            (0.0, 0.0),
        );
        assert!(grid.width() >= 1);
        assert!(grid.height() >= 1);
    }

    // ── Debug output ────────────────────────────────────────────────

    #[test]
    fn debug_format() {
        let grid = TraversalGrid::from_world_model(
            &simple_geometry(),
            &simple_semantic(),
            &default_config(),
            (5.0, 5.0),
        );
        let debug = format!("{grid:?}");
        assert!(debug.contains("TraversalGrid"));
        assert!(debug.contains("layers: 3"));
    }

    // ── Rolling window (TASK-030A) ──────────────────────────────────

    #[test]
    fn windowed_grid_has_fixed_size() {
        let config = TraversalConfig {
            resolution: 0.5,
            inscribed_radius: 0.0,
            inflation_radius: 0.0,
            obstacle_ttl_ms: 3000,
            window_radius: 5.0, // 10m × 10m window = 20×20 cells
        };
        let grid = TraversalGrid::from_world_model(
            &simple_geometry(),
            &simple_semantic(),
            &config,
            (5.0, 5.0),
        );
        assert_eq!(grid.width(), 20);
        assert_eq!(grid.height(), 20);
    }

    #[test]
    fn windowed_grid_center() {
        let config = TraversalConfig {
            resolution: 0.5,
            window_radius: 5.0,
            ..default_config()
        };
        let grid = TraversalGrid::from_world_model(
            &simple_geometry(),
            &simple_semantic(),
            &config,
            (3.0, 4.0),
        );
        let (cx, cy) = grid.center();
        assert!((cx - 3.0).abs() < 0.01, "center x: {cx}");
        assert!((cy - 4.0).abs() < 0.01, "center y: {cy}");
    }

    #[test]
    fn windowed_grid_sees_obstacle_within_window() {
        let config = TraversalConfig {
            resolution: 0.5,
            inscribed_radius: 0.0,
            inflation_radius: 0.0,
            obstacle_ttl_ms: 3000,
            window_radius: 10.0, // 20m × 20m — covers the 10×10 map
        };
        let grid = TraversalGrid::from_world_model(
            &simple_geometry(),
            &simple_semantic(),
            &config,
            (5.0, 5.0),
        );
        // Obstacle at (4..6, 4..6) — within window.
        assert!(grid.is_lethal(5.0, 5.0));
        // Free space also within window.
        assert!(grid.is_passable(1.0, 1.0));
    }

    #[test]
    fn windowed_grid_outside_window_is_unknown() {
        let config = TraversalConfig {
            resolution: 0.5,
            inscribed_radius: 0.0,
            inflation_radius: 0.0,
            obstacle_ttl_ms: 3000,
            window_radius: 2.0, // 4m × 4m — small window at center
        };
        let grid = TraversalGrid::from_world_model(
            &simple_geometry(),
            &simple_semantic(),
            &config,
            (5.0, 5.0), // window covers 3..7
        );
        // Point outside window.
        assert_eq!(grid.traversal_at(0.5, 0.5), traversal_cost::UNKNOWN);
    }

    #[test]
    fn recenter_moves_window() {
        let config = TraversalConfig {
            resolution: 0.5,
            inscribed_radius: 0.0,
            inflation_radius: 0.0,
            obstacle_ttl_ms: 3000,
            window_radius: 3.0, // 6m × 6m window
        };
        let geo = simple_geometry();
        let sem = simple_semantic();
        let mut grid = TraversalGrid::from_world_model(&geo, &sem, &config, (2.0, 2.0));
        // Center at (2,2), window covers (-1..5). Obstacle at (4..6) partially visible.
        let (cx, cy) = grid.center();
        assert!((cx - 2.0).abs() < 0.01);
        assert!((cy - 2.0).abs() < 0.01);

        // Recenter to (8, 8) — window covers (5..11). Free space at (9,9).
        grid.recenter((8.0, 8.0), &geo, &sem, &config);
        let (cx2, cy2) = grid.center();
        assert!((cx2 - 8.0).abs() < 0.01, "recentered x: {cx2}");
        assert!((cy2 - 8.0).abs() < 0.01, "recentered y: {cy2}");
        // Point (9,9) should now be within window and passable.
        assert!(grid.is_passable(9.0, 9.0));
    }

    #[test]
    fn recenter_rebuilds_static_layer() {
        let config = TraversalConfig {
            resolution: 0.5,
            inscribed_radius: 0.0,
            inflation_radius: 0.0,
            obstacle_ttl_ms: 3000,
            window_radius: 1.5, // 3m×3m window — very small
        };
        let geo = simple_geometry();
        let sem = simple_semantic();
        // Window at (8,8) covers (6.5..9.5). Obstacle at (4..6) fully outside.
        let mut grid = TraversalGrid::from_world_model(&geo, &sem, &config, (8.0, 8.0));
        // Point (5.0, 5.0) is outside window → UNKNOWN (not LETHAL from obstacle).
        assert_eq!(grid.traversal_at(5.0, 5.0), traversal_cost::UNKNOWN);

        // Recenter to (5, 5) — window covers (3.5..6.5). Obstacle now visible.
        grid.recenter((5.0, 5.0), &geo, &sem, &config);
        assert!(
            grid.is_lethal(5.0, 5.0),
            "obstacle should be visible after recenter"
        );
    }

    #[test]
    fn full_map_mode_when_window_radius_zero() {
        // window_radius = 0 → legacy full-map behavior.
        let config = TraversalConfig {
            resolution: 0.5,
            inscribed_radius: 0.0,
            inflation_radius: 0.0,
            obstacle_ttl_ms: 3000,
            window_radius: 0.0,
        };
        let grid = TraversalGrid::from_world_model(
            &simple_geometry(),
            &simple_semantic(),
            &config,
            (0.0, 0.0), // center ignored in full-map mode
        );
        // Grid should cover the full walkable area (10×10m → 22×22 cells with padding).
        assert!(grid.width() > 20);
        assert!(grid.is_lethal(5.0, 5.0)); // obstacle visible
        assert!(grid.is_passable(1.0, 1.0)); // free space visible
    }
}
