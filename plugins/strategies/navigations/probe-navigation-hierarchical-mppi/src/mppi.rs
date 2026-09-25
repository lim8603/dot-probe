//! MPPI Local Planner — Model Predictive Path Integral Control.
//!
//! Tier 3 local planner that tracks a global path while avoiding dynamic
//! obstacles in real-time.  Outputs [`VelocityCommand`] at a configurable
//! cadence (default 50 ms / 20 Hz).
//!
//! # Algorithm (Williams, Aldrich & Theodorou 2017)
//!
//! Each cycle:
//! 1. Sample K perturbed control sequences around the current optimum.
//! 2. Forward-rollout each through a [`DynamicsModel`] for T timesteps.
//! 3. Score each trajectory via pluggable [`CostFn`] functions.
//! 4. Update the control sequence with an exponential-weighted average of the
//!    noise, weights `exp(-(S_k - min S) / λ)`.
//! 5. Execute the first control, shift the rest left (warm-start).
//!
//! The control-cost term of the information-theoretic formulation is not
//! added; trajectory cost comes from the cost functions alone.
//!
//! See ADR-010, ADR-009 (Tier 3) and `docs/algorithms/mppi-local-planner.md`.

use std::f64::consts::PI;

use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use rand_distr::StandardNormal;
use rayon::prelude::*;

use probe_perception_traversal_grid::TraversalGrid;
use probe_robot::{KinematicsModel, Pose, VelocityCommand, Waypoint};

// ── Constants ─────────────────────────────────────────────────────────

/// State dimension: [x, y, theta].
const STATE_DIM: usize = 3;
/// Maximum control dimension across all models (DoubleSteer/Mecanum = 3).
const MAX_CTRL: usize = 3;

// ── DynamicsModel ─────────────────────────────────────────────────────

/// Forward dynamics model for MPPI trajectory rollout.
///
/// Given the current state and a control input, produce the next state
/// after `dt` seconds.  Kinematic constraints are embedded in the model
/// so that every sampled trajectory is physically feasible by construction.
pub trait DynamicsModel: Send + Sync {
    /// Number of control dimensions (2 for Diff/SingleSteer, 3 for Mecanum/DoubleSteer).
    fn control_dim(&self) -> usize;

    /// Forward step: state `[x, y, θ]` × control × `dt` → new state.
    fn step(&self, state: [f64; STATE_DIM], control: &[f64], dt: f64) -> [f64; STATE_DIM];
}

// ── Differential Drive ────────────────────────────────────────────────

/// Differential drive: control = [v, ω].
#[derive(Debug, Clone)]
pub struct DifferentialModel;

impl DynamicsModel for DifferentialModel {
    fn control_dim(&self) -> usize {
        2
    }

    fn step(&self, s: [f64; 3], u: &[f64], dt: f64) -> [f64; 3] {
        let (v, omega) = (u[0], u[1]);
        let theta = s[2];
        [
            s[0] + v * theta.cos() * dt,
            s[1] + v * theta.sin() * dt,
            normalize_angle(theta + omega * dt),
        ]
    }
}

// ── SingleSteer (Ackermann) ───────────────────────────────────────────

/// Ackermann-like: control = [v, ω], with ω clamped to `|v| / min_turning_radius`
/// (no turning in place).
#[derive(Debug, Clone)]
pub struct SingleSteerModel {
    pub min_turning_radius: f64,
}

impl DynamicsModel for SingleSteerModel {
    fn control_dim(&self) -> usize {
        2
    }

    fn step(&self, s: [f64; 3], u: &[f64], dt: f64) -> [f64; 3] {
        let v = u[0];
        let max_omega = if v.abs() > 1e-9 {
            v.abs() / self.min_turning_radius
        } else {
            0.0
        };
        let omega = u[1].clamp(-max_omega, max_omega);
        let theta = s[2];
        [
            s[0] + v * theta.cos() * dt,
            s[1] + v * theta.sin() * dt,
            normalize_angle(theta + omega * dt),
        ]
    }
}

// ── DoubleSteer (4WIS) ────────────────────────────────────────────────

/// `DoubleSteer`: control = [v, `ω_front`, `ω_rear`].
///
/// `ω_total  = ω_front + ω_rear`  (rotation)
/// `lateral  = (ω_front − ω_rear) × half_wheelbase` (crab)
///
/// `CounterSteer`, `CrabSteer`, `FrontSteer` modes emerge naturally from
/// the signs/magnitudes of `ω_front` and `ω_rear` — no explicit mode switch.
#[derive(Debug, Clone)]
pub struct DoubleSteerModel {
    pub half_wheelbase: f64,
    pub max_steer_rate: f64,
}

impl DynamicsModel for DoubleSteerModel {
    fn control_dim(&self) -> usize {
        3
    }

    fn step(&self, s: [f64; 3], u: &[f64], dt: f64) -> [f64; 3] {
        let v = u[0];
        let omega_f = u[1].clamp(-self.max_steer_rate, self.max_steer_rate);
        let omega_r = u[2].clamp(-self.max_steer_rate, self.max_steer_rate);

        let omega_total = omega_f + omega_r;
        let lateral = (omega_f - omega_r) * self.half_wheelbase;
        let theta = s[2];
        [
            s[0] + (v * theta.cos() - lateral * theta.sin()) * dt,
            s[1] + (v * theta.sin() + lateral * theta.cos()) * dt,
            normalize_angle(theta + omega_total * dt),
        ]
    }
}

// ── Mecanum (Omnidirectional) ─────────────────────────────────────────

/// Mecanum/Omni: control = [vx, vy, ω].
#[derive(Debug, Clone)]
pub struct MecanumModel;

impl DynamicsModel for MecanumModel {
    fn control_dim(&self) -> usize {
        3
    }

    fn step(&self, s: [f64; 3], u: &[f64], dt: f64) -> [f64; 3] {
        let (vx, vy, omega) = (u[0], u[1], u[2]);
        let theta = s[2];
        [
            s[0] + (vx * theta.cos() - vy * theta.sin()) * dt,
            s[1] + (vx * theta.sin() + vy * theta.cos()) * dt,
            normalize_angle(theta + omega * dt),
        ]
    }
}

// ── Factory ───────────────────────────────────────────────────────────

/// Creates the dynamics model for a kinematics type.
///
/// `wheelbase` (m) doubles as the single-steer minimum turning radius and
/// gives the double-steer half wheelbase; double-steer rates are capped at
/// 2.0 rad/s.
#[must_use]
pub fn create_dynamics_model(model: KinematicsModel, wheelbase: f64) -> Box<dyn DynamicsModel> {
    match model {
        KinematicsModel::SingleSteer => Box::new(SingleSteerModel {
            min_turning_radius: wheelbase,
        }),
        KinematicsModel::DoubleSteer => Box::new(DoubleSteerModel {
            half_wheelbase: wheelbase / 2.0,
            max_steer_rate: 2.0,
        }),
        KinematicsModel::Mecanum => Box::new(MecanumModel),
        // Differential, and any future drive of the `#[non_exhaustive]` enum:
        // rolling out with the wrong dynamics would plan infeasible
        // trajectories, so the differential model is the conservative floor
        // (fewest degrees of freedom).
        _ => Box::new(DifferentialModel),
    }
}

// ── CostFn ────────────────────────────────────────────────────────────

/// A pluggable cost function that scores a rolled-out trajectory.
pub trait CostFn: Send + Sync {
    /// Name for diagnostics.
    fn name(&self) -> &str;

    /// Scores a single rolled-out trajectory. Lower is better.
    ///
    /// - `trajectory`: T+1 states `[x, y, θ]` (index 0 = initial state).
    /// - `controls`:   T controls applied at each step.
    fn cost(
        &self,
        trajectory: &[[f64; STATE_DIM]],
        controls: &[[f64; MAX_CTRL]],
        context: &CostContext,
    ) -> f64;
}

/// Shared context passed to every cost function.
pub struct CostContext<'a> {
    pub grid: &'a TraversalGrid,
    pub path: &'a [Waypoint],
    pub goal: Pose,
    pub dt: f64,
    pub ctrl_dim: usize,
}

// ── Built-in cost functions ───────────────────────────────────────────

/// Penalizes trajectories passing through high-cost / lethal cells.
///
/// Any state on an INSCRIBED, LETHAL or UNKNOWN cell (including outside the
/// grid) returns `collision_cost`; otherwise the mean cell cost times `weight`.
pub struct ObstacleCost {
    pub weight: f64,
    pub collision_cost: f64,
}

impl Default for ObstacleCost {
    fn default() -> Self {
        Self {
            weight: 3.8,
            collision_cost: 1e6,
        }
    }
}

impl CostFn for ObstacleCost {
    fn name(&self) -> &'static str {
        "ObstacleCost"
    }

    // `traj.len() - 1` is at most `time_steps` (≤ 128), exact in f64.
    #[allow(clippy::cast_precision_loss)]
    fn cost(&self, traj: &[[f64; 3]], _ctrl: &[[f64; MAX_CTRL]], ctx: &CostContext) -> f64 {
        let mut total = 0.0;
        for state in &traj[1..] {
            let cell = ctx.grid.traversal_at(state[0], state[1]);
            if cell >= probe_robot::traversal_cost::INSCRIBED {
                return self.collision_cost;
            }
            total += f64::from(cell);
        }
        self.weight * total / (traj.len() - 1) as f64
    }
}

/// Encourages the trajectory to make progress along the global path.
///
/// Scores the endpoint: distance to its nearest waypoint plus 0.1 per
/// waypoint still ahead of that one, times `weight`.
pub struct PathFollowCost {
    pub weight: f64,
}

impl Default for PathFollowCost {
    fn default() -> Self {
        Self { weight: 5.0 }
    }
}

impl CostFn for PathFollowCost {
    fn name(&self) -> &'static str {
        "PathFollowCost"
    }

    // Waypoint counts are far below the f64 mantissa.
    #[allow(clippy::cast_precision_loss)]
    fn cost(&self, traj: &[[f64; 3]], _ctrl: &[[f64; MAX_CTRL]], ctx: &CostContext) -> f64 {
        if ctx.path.is_empty() {
            return 0.0;
        }
        // An empty rollout carries no information about this cost, so it
        // scores neutral rather than panicking mid-plan.
        let Some(end) = traj.last() else {
            return 0.0;
        };
        let Some((nearest_idx, nearest_dist)) = ctx
            .path
            .iter()
            .enumerate()
            .map(|(idx, wp)| {
                (
                    idx,
                    ((wp.x - end[0]).powi(2) + (wp.y - end[1]).powi(2)).sqrt(),
                )
            })
            .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
        else {
            // Unreachable given the `path.is_empty()` guard above, but scoring
            // neutral keeps the guard and this line from drifting apart.
            return 0.0;
        };
        // Distance to the path + waypoints left (inverse progress).
        let remaining = ctx.path.len().saturating_sub(nearest_idx + 1) as f64;
        self.weight * (nearest_dist + remaining * 0.1)
    }
}

/// Penalizes deviation from the global path: the mean distance from each
/// rolled-out state to its nearest waypoint, times `weight`.
pub struct PathAlignCost {
    pub weight: f64,
}

impl Default for PathAlignCost {
    fn default() -> Self {
        Self { weight: 10.0 }
    }
}

impl CostFn for PathAlignCost {
    fn name(&self) -> &'static str {
        "PathAlignCost"
    }

    // `traj.len() - 1` is at most `time_steps` (≤ 128), exact in f64.
    #[allow(clippy::cast_precision_loss)]
    fn cost(&self, traj: &[[f64; 3]], _ctrl: &[[f64; MAX_CTRL]], ctx: &CostContext) -> f64 {
        if ctx.path.is_empty() {
            return 0.0;
        }
        let mut total = 0.0;
        for state in &traj[1..] {
            let min_dist = ctx
                .path
                .iter()
                .map(|wp| ((wp.x - state[0]).powi(2) + (wp.y - state[1]).powi(2)).sqrt())
                .fold(f64::INFINITY, f64::min);
            total += min_dist;
        }
        self.weight * total / (traj.len() - 1) as f64
    }
}

/// Penalizes heading deviation from the direction of the nearest path segment.
pub struct PathAngleCost {
    pub weight: f64,
}

impl Default for PathAngleCost {
    fn default() -> Self {
        Self { weight: 2.2 }
    }
}

impl CostFn for PathAngleCost {
    fn name(&self) -> &'static str {
        "PathAngleCost"
    }

    // `traj.len() - 1` is at most `time_steps` (≤ 128), exact in f64.
    #[allow(clippy::cast_precision_loss)]
    fn cost(&self, traj: &[[f64; 3]], _ctrl: &[[f64; MAX_CTRL]], ctx: &CostContext) -> f64 {
        if ctx.path.len() < 2 {
            return 0.0;
        }
        let mut total = 0.0;
        for state in &traj[1..] {
            let path_angle = nearest_segment_angle(state[0], state[1], ctx.path);
            let angle_err = normalize_angle(state[2] - path_angle).abs();
            total += angle_err;
        }
        self.weight * total / (traj.len() - 1) as f64
    }
}

/// Attracts the trajectory endpoint toward the goal position, only when the
/// endpoint is within `threshold` (m) of the goal.
pub struct GoalCost {
    pub weight: f64,
    pub threshold: f64,
}

impl Default for GoalCost {
    fn default() -> Self {
        Self {
            weight: 5.0,
            threshold: 1.4,
        }
    }
}

impl CostFn for GoalCost {
    fn name(&self) -> &'static str {
        "GoalCost"
    }

    fn cost(&self, traj: &[[f64; 3]], _ctrl: &[[f64; MAX_CTRL]], ctx: &CostContext) -> f64 {
        // An empty rollout carries no information about this cost, so it
        // scores neutral rather than panicking mid-plan.
        let Some(end) = traj.last() else {
            return 0.0;
        };
        let dist = ((ctx.goal.x - end[0]).powi(2) + (ctx.goal.y - end[1]).powi(2)).sqrt();
        if dist > self.threshold {
            return 0.0;
        }
        self.weight * dist
    }
}

/// Aligns the endpoint heading with the goal orientation, only when the
/// endpoint is within `threshold` (m) of the goal.
pub struct GoalAngleCost {
    pub weight: f64,
    pub threshold: f64,
}

impl Default for GoalAngleCost {
    fn default() -> Self {
        Self {
            weight: 3.0,
            threshold: 0.5,
        }
    }
}

impl CostFn for GoalAngleCost {
    fn name(&self) -> &'static str {
        "GoalAngleCost"
    }

    fn cost(&self, traj: &[[f64; 3]], _ctrl: &[[f64; MAX_CTRL]], ctx: &CostContext) -> f64 {
        // An empty rollout carries no information about this cost, so it
        // scores neutral rather than panicking mid-plan.
        let Some(end) = traj.last() else {
            return 0.0;
        };
        let dist = ((ctx.goal.x - end[0]).powi(2) + (ctx.goal.y - end[1]).powi(2)).sqrt();
        if dist > self.threshold {
            return 0.0;
        }
        self.weight * normalize_angle(end[2] - ctx.goal.theta).abs()
    }
}

/// Penalizes kinematic constraint violations as a soft backup.
///
/// Squares the excess of `|u[0]|` over `max_linear` and of `|u[1]|` over
/// `max_angular`. Sampled controls are already clamped to
/// `MppiConfig::max_velocity`, so this only bites when these limits are
/// tighter.
pub struct ConstraintCost {
    pub weight: f64,
    pub max_linear: f64,
    pub max_angular: f64,
}

impl Default for ConstraintCost {
    fn default() -> Self {
        Self {
            weight: 4.0,
            max_linear: 1.5,
            max_angular: 2.0,
        }
    }
}

impl CostFn for ConstraintCost {
    fn name(&self) -> &'static str {
        "ConstraintCost"
    }

    // `ctrl.len()` is at most `time_steps` (≤ 128), exact in f64.
    #[allow(clippy::cast_precision_loss)]
    fn cost(&self, _traj: &[[f64; 3]], ctrl: &[[f64; MAX_CTRL]], _ctx: &CostContext) -> f64 {
        let mut total = 0.0;
        for c in ctrl {
            let v_over = (c[0].abs() - self.max_linear).max(0.0);
            let w_over = (c[1].abs() - self.max_angular).max(0.0);
            total += v_over.powi(2) + w_over.powi(2);
        }
        self.weight * total / ctrl.len() as f64
    }
}

/// Penalizes abrupt control changes (Δu) for smooth trajectories, covering
/// what an oscillation critic does in a DWA-style planner.
pub struct SmoothnessCost {
    pub weight: f64,
}

impl Default for SmoothnessCost {
    fn default() -> Self {
        Self { weight: 15.0 }
    }
}

impl CostFn for SmoothnessCost {
    fn name(&self) -> &'static str {
        "SmoothnessCost"
    }

    // `ctrl.len() - 1` is at most `time_steps` (≤ 128), exact in f64.
    #[allow(clippy::cast_precision_loss)]
    fn cost(&self, _traj: &[[f64; 3]], ctrl: &[[f64; MAX_CTRL]], _ctx: &CostContext) -> f64 {
        if ctrl.len() < 2 {
            return 0.0;
        }
        let mut total = 0.0;
        for i in 1..ctrl.len() {
            for (cd, cp) in ctrl[i].iter().zip(ctrl[i - 1].iter()).take(MAX_CTRL) {
                total += (cd - cp).powi(2);
            }
        }
        self.weight * total / (ctrl.len() - 1) as f64
    }
}

/// Penalizes backward motion (for non-holonomic robots) while the endpoint is
/// farther than `threshold` (m) from the goal; within it, reversing is free so
/// the robot can make its final adjustment.
pub struct PreferForwardCost {
    pub weight: f64,
    pub threshold: f64,
}

impl Default for PreferForwardCost {
    fn default() -> Self {
        Self {
            weight: 5.0,
            threshold: 0.5,
        }
    }
}

impl CostFn for PreferForwardCost {
    fn name(&self) -> &'static str {
        "PreferForwardCost"
    }

    // `ctrl.len()` is at most `time_steps` (≤ 128), exact in f64.
    #[allow(clippy::cast_precision_loss)]
    fn cost(&self, traj: &[[f64; 3]], ctrl: &[[f64; MAX_CTRL]], ctx: &CostContext) -> f64 {
        // An empty rollout carries no information about this cost, so it
        // scores neutral rather than panicking mid-plan.
        let Some(end) = traj.last() else {
            return 0.0;
        };
        let dist = ((ctx.goal.x - end[0]).powi(2) + (ctx.goal.y - end[1]).powi(2)).sqrt();
        if dist <= self.threshold {
            return 0.0;
        }
        let backward: f64 = ctrl
            .iter()
            .map(|c| if c[0] < 0.0 { -c[0] } else { 0.0 })
            .sum();
        self.weight * backward / ctrl.len() as f64
    }
}

/// Penalizes excessive rotation (for omnidirectional robots): the mean of
/// `|u[ctrl_dim - 1]|`, which is ω for the Mecanum model.
pub struct TwirlingCost {
    pub weight: f64,
}

impl Default for TwirlingCost {
    fn default() -> Self {
        Self { weight: 10.0 }
    }
}

impl CostFn for TwirlingCost {
    fn name(&self) -> &'static str {
        "TwirlingCost"
    }

    // `ctrl.len()` is at most `time_steps` (≤ 128), exact in f64.
    #[allow(clippy::cast_precision_loss)]
    fn cost(&self, _traj: &[[f64; 3]], ctrl: &[[f64; MAX_CTRL]], ctx: &CostContext) -> f64 {
        let omega_idx = ctx.ctrl_dim - 1;
        let total: f64 = ctrl.iter().map(|c| c[omega_idx].abs()).sum();
        self.weight * total / ctrl.len() as f64
    }
}

// ── MppiConfig ────────────────────────────────────────────────────────

/// MPPI planner configuration.
#[derive(Debug, Clone)]
pub struct MppiConfig {
    /// Number of sampled trajectories (K). Default: 2000.
    pub num_samples: usize,
    /// Number of timesteps per trajectory (T). Default: 40. At most 128, the
    /// size of the per-sample rollout buffer.
    pub time_steps: usize,
    /// Duration of each timestep in seconds. Default: 0.05 (50 ms).
    pub dt: f64,
    /// Temperature (inverse selectiveness). Default: 0.3.
    pub lambda: f64,
    /// Noise standard deviations per control dimension, in control-vector
    /// order. A non-positive or non-finite value means no noise on that axis.
    pub noise_sigma: [f64; MAX_CTRL],
    /// Symmetric per-dimension control limits, in control-vector order
    /// (`[v, ω]`, `[vx, vy, ω]` or `[v, ω_front, ω_rear]`).
    pub max_velocity: [f64; MAX_CTRL],
    /// RNG seed for deterministic simulation. `None` for random.
    pub seed: Option<u64>,
}

impl Default for MppiConfig {
    fn default() -> Self {
        Self {
            num_samples: 2000,
            time_steps: 40,
            dt: 0.05,
            lambda: 0.3,
            noise_sigma: [0.2, 0.4, 0.4],
            max_velocity: [1.5, 2.0, 2.0],
            seed: None,
        }
    }
}

// ── MppiPlanner ───────────────────────────────────────────────────────

/// MPPI local planner — Tier 3 of the navigation stack.
pub struct MppiPlanner {
    config: MppiConfig,
    dynamics: Box<dyn DynamicsModel>,
    costs: Vec<Box<dyn CostFn>>,
    /// Optimal control sequence [T × `MAX_CTRL`]. Warm-started across cycles.
    control_seq: Vec<[f64; MAX_CTRL]>,
    /// RNG for noise generation.
    rng: StdRng,
    ctrl_dim: usize,
}

impl MppiPlanner {
    /// Creates an MPPI planner with a zeroed control sequence.
    #[must_use]
    pub fn new(
        config: MppiConfig,
        dynamics: Box<dyn DynamicsModel>,
        costs: Vec<Box<dyn CostFn>>,
    ) -> Self {
        let t = config.time_steps;
        let ctrl_dim = dynamics.control_dim();
        let rng = match config.seed {
            Some(s) => StdRng::seed_from_u64(s),
            None => StdRng::from_entropy(),
        };
        Self {
            config,
            dynamics,
            costs,
            control_seq: vec![[0.0; MAX_CTRL]; t],
            rng,
            ctrl_dim,
        }
    }

    /// Runs one MPPI cycle: sample → rollout → weight → update → return first
    /// control. Returns zero velocity and resets the sequence when every
    /// weight underflows.
    pub fn plan(
        &mut self,
        state: [f64; STATE_DIM],
        grid: &TraversalGrid,
        path: &[Waypoint],
        goal: Pose,
    ) -> VelocityCommand {
        let k = self.config.num_samples;
        let t = self.config.time_steps;
        let dt = self.config.dt;
        let lambda = self.config.lambda;
        let ctrl_dim = self.ctrl_dim;

        // 1. Generate noise — deterministic per-trajectory seeding.
        let base_seed = self.rng.r#gen::<u64>();
        let noise = self.generate_noise(k, t, ctrl_dim, base_seed);

        // 2. Snapshot the nominal sequence the samples perturb.
        let nominal = self.control_seq.clone();

        // 3. Parallel rollout + cost evaluation (rayon).
        let context = CostContext {
            grid,
            path,
            goal,
            dt,
            ctrl_dim,
        };
        let costs_ref = &self.costs;
        let dynamics_ref = &*self.dynamics;
        let max_vel = self.config.max_velocity;

        let sample_costs: Vec<f64> = (0..k)
            .into_par_iter()
            .map(|i| {
                let base = i * t * ctrl_dim;

                // Build perturbed controls for this sample (no heap alloc).
                let mut controls = [[0.0; MAX_CTRL]; 128];
                debug_assert!(t <= 128, "time_steps exceeds inline buffer size");
                for j in 0..t {
                    for d in 0..ctrl_dim {
                        let perturbed = nominal[j][d] + noise[base + j * ctrl_dim + d];
                        controls[j][d] = perturbed.clamp(-max_vel[d], max_vel[d]);
                    }
                }
                let controls_slice = &controls[..t];

                // Forward rollout (no heap alloc).
                let mut trajectory = [[0.0; STATE_DIM]; 129];
                trajectory[0] = state;
                let mut s = state;
                for (j, ctrl_step) in controls_slice.iter().enumerate() {
                    s = dynamics_ref.step(s, &ctrl_step[..ctrl_dim], dt);
                    trajectory[j + 1] = s;
                }
                let traj_slice = &trajectory[..=t];

                // Sum cost functions.
                let mut total = 0.0;
                for cost_fn in costs_ref {
                    total += cost_fn.cost(traj_slice, controls_slice, &context);
                }
                total
            })
            .collect();

        // 4. Exponential weighting.
        let min_cost = sample_costs.iter().copied().fold(f64::INFINITY, f64::min);
        let weights: Vec<f64> = sample_costs
            .iter()
            .map(|c| (-(c - min_cost) / lambda).exp())
            .collect();
        let weight_sum: f64 = weights.iter().sum();

        // 5. Weighted update of the nominal control sequence.
        //    Loop order: i (sample) outer for sequential noise access.
        if weight_sum > 1e-30 {
            let mut deltas = vec![[0.0; MAX_CTRL]; t];
            for (i, &w) in weights.iter().enumerate().take(k) {
                let base = i * t * ctrl_dim;
                for j in 0..t {
                    for d in 0..ctrl_dim {
                        deltas[j][d] += w * noise[base + j * ctrl_dim + d];
                    }
                }
            }
            for j in 0..t {
                for d in 0..ctrl_dim {
                    self.control_seq[j][d] =
                        (nominal[j][d] + deltas[j][d] / weight_sum).clamp(-max_vel[d], max_vel[d]);
                }
            }
        } else {
            // Degenerate weights — reset to zero rather than using stale controls.
            self.reset();
            return VelocityCommand::ZERO;
        }

        // 6. Extract first control and shift sequence left (warm-start).
        let first = self.control_seq[0];
        for j in 0..t - 1 {
            self.control_seq[j] = self.control_seq[j + 1];
        }
        self.control_seq[t - 1] = [0.0; MAX_CTRL];

        // 7. Convert to VelocityCommand.
        self.to_velocity_command(first)
    }

    /// Resets the control sequence to zero (e.g. after a goal change).
    pub fn reset(&mut self) {
        for ctrl in &mut self.control_seq {
            *ctrl = [0.0; MAX_CTRL];
        }
    }

    /// Current config.
    #[must_use]
    pub fn config(&self) -> &MppiConfig {
        &self.config
    }

    // ── Private helpers ───────────────────────────────────────────────

    fn generate_noise(&self, k: usize, t: usize, ctrl_dim: usize, base_seed: u64) -> Vec<f64> {
        let total = k * t * ctrl_dim;
        let sigma = &self.config.noise_sigma;

        // Sample `StandardNormal` and scale, rather than building a
        // `Normal { mean: 0, std_dev: sigma }` per dimension: `Normal::new`
        // rejects a non-positive or non-finite sigma, and `noise_sigma` is
        // operator-supplied config, so that constructor would be a real
        // failure to panic through. `Normal::sample` is
        // `mean + std_dev * StandardNormal`, so the draws are bit-identical and
        // seeded runs stay reproducible. An unusable sigma degrades to "no
        // noise on this axis".
        let scale: Vec<f64> = (0..ctrl_dim)
            .map(|d| {
                if sigma[d].is_finite() && sigma[d] > 0.0 {
                    sigma[d]
                } else {
                    0.0
                }
            })
            .collect();

        // Parallel noise generation — each trajectory gets its own deterministic RNG.
        let mut noise = vec![0.0; total];
        let chunk_size = t * ctrl_dim;
        noise
            .par_chunks_mut(chunk_size)
            .enumerate()
            .for_each(|(i, chunk)| {
                let mut rng = StdRng::seed_from_u64(base_seed ^ (i as u64));
                for j in 0..t {
                    for d in 0..ctrl_dim {
                        let z: f64 = rng.sample(StandardNormal);
                        chunk[j * ctrl_dim + d] = scale[d] * z;
                    }
                }
            });
        noise
    }

    fn to_velocity_command(&self, ctrl: [f64; MAX_CTRL]) -> VelocityCommand {
        match self.ctrl_dim {
            2 => VelocityCommand::new(ctrl[0], ctrl[1]),
            3 => VelocityCommand::new_3axis(ctrl[0], ctrl[1], ctrl[2]),
            _ => unreachable!("unexpected ctrl_dim: {}", self.ctrl_dim),
        }
    }
}

// ── Default cost set builders ─────────────────────────────────────────

/// Builds the default cost function set for a given kinematics model.
#[must_use]
pub fn default_costs(model: KinematicsModel) -> Vec<Box<dyn CostFn>> {
    let mut costs: Vec<Box<dyn CostFn>> = vec![
        Box::new(ObstacleCost::default()),
        Box::new(PathFollowCost::default()),
        Box::new(PathAlignCost::default()),
        Box::new(PathAngleCost::default()),
        Box::new(GoalCost::default()),
        Box::new(GoalAngleCost::default()),
        Box::new(ConstraintCost::default()),
        Box::new(SmoothnessCost::default()),
    ];
    match model {
        KinematicsModel::Differential | KinematicsModel::SingleSteer => {
            costs.push(Box::new(PreferForwardCost::default()));
        }
        KinematicsModel::Mecanum | KinematicsModel::DoubleSteer => {
            costs.push(Box::new(TwirlingCost::default()));
        }
        // A future model of the `#[non_exhaustive]` enum gets the base cost
        // stack with no drive-style shaping.
        _ => {}
    }
    costs
}

// ── NavigationPort adapter ─────────────────────────────────────────────

use probe_navigation::{NavigationError, NavigationInput, NavigationOutput, NavigationPort};

/// MPPI-based [`NavigationPort`] implementation.
///
/// Wraps [`MppiPlanner`] with path/grid state management so it can be
/// driven by the standard `AlgorithmThread` loop in `probe-runtime`.
pub struct MppiNavigator {
    planner: MppiPlanner,
    grid: TraversalGrid,
    path: Vec<Waypoint>,
    goal: Option<Pose>,
    last_output: NavigationOutput,
    arrival_threshold: f64,
}

impl MppiNavigator {
    /// Creates a navigator over its own traversal grid, with no goal and a
    /// 0.05 m arrival threshold.
    #[must_use]
    pub fn new(
        config: MppiConfig,
        dynamics: Box<dyn DynamicsModel>,
        costs: Vec<Box<dyn CostFn>>,
        grid: TraversalGrid,
    ) -> Self {
        Self {
            planner: MppiPlanner::new(config, dynamics, costs),
            grid,
            path: Vec::new(),
            goal: None,
            last_output: NavigationOutput {
                velocity: VelocityCommand::ZERO,
                remaining_waypoints: 0,
                goal_reached: false,
                timestamp_ms: 0,
            },
            arrival_threshold: 0.05,
        }
    }

    /// Sets the global path for MPPI to follow.
    pub fn set_path(&mut self, path: Vec<Waypoint>) {
        self.path = path;
    }

    /// Mutable access to the internal traversal grid (for dynamic obstacle updates).
    pub fn grid_mut(&mut self) -> &mut TraversalGrid {
        &mut self.grid
    }
}

impl NavigationPort for MppiNavigator {
    fn name(&self) -> &'static str {
        "MppiNavigator"
    }

    fn interval_ms(&self) -> u64 {
        50
    }

    fn update(&mut self, input: &NavigationInput) -> Result<(), NavigationError> {
        let Some(goal) = self.goal else {
            self.last_output.velocity = VelocityCommand::ZERO;
            self.last_output.timestamp_ms = input.timestamp_ms;
            return Ok(());
        };

        // Check arrival.
        let dist = ((goal.x - input.pose.x).powi(2) + (goal.y - input.pose.y).powi(2)).sqrt();
        if dist < self.arrival_threshold {
            self.goal = None;
            self.last_output.velocity = VelocityCommand::ZERO;
            self.last_output.goal_reached = true;
            self.last_output.remaining_waypoints = 0;
            self.last_output.timestamp_ms = input.timestamp_ms;
            return Ok(());
        }

        let state = [input.pose.x, input.pose.y, input.pose.theta];
        let cmd = self.planner.plan(state, &self.grid, &self.path, goal);

        self.last_output = NavigationOutput {
            velocity: cmd,
            remaining_waypoints: remaining_waypoints(state[0], state[1], &self.path),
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
        self.planner.reset();
        self.last_output.goal_reached = false;
        Ok(())
    }

    fn cancel(&mut self) {
        self.goal = None;
        self.planner.reset();
        self.last_output.velocity = VelocityCommand::ZERO;
        self.last_output.goal_reached = false;
    }

    fn has_goal(&self) -> bool {
        self.goal.is_some() && !self.last_output.goal_reached
    }
}

// ── Angle utility ─────────────────────────────────────────────────────

/// Wraps an angle into `[-π, π]`.
fn normalize_angle(a: f64) -> f64 {
    let mut r = a % (2.0 * PI);
    if r > PI {
        r -= 2.0 * PI;
    }
    if r < -PI {
        r += 2.0 * PI;
    }
    r
}

/// Index of the path segment (`path[i]` → `path[i + 1]`) nearest to a point,
/// or `None` for a path with fewer than two waypoints.
fn nearest_segment(x: f64, y: f64, path: &[Waypoint]) -> Option<usize> {
    let mut best: Option<(usize, f64)> = None;
    for (i, seg) in path.windows(2).enumerate() {
        let dx = seg[1].x - seg[0].x;
        let dy = seg[1].y - seg[0].y;
        let seg_len_sq = dx * dx + dy * dy;
        let t = if seg_len_sq > 1e-12 {
            ((x - seg[0].x) * dx + (y - seg[0].y) * dy) / seg_len_sq
        } else {
            0.0
        };
        let t_clamped = t.clamp(0.0, 1.0);
        let px = seg[0].x + t_clamped * dx;
        let py = seg[0].y + t_clamped * dy;
        let dist = (x - px).powi(2) + (y - py).powi(2);
        if best.is_none_or(|(_, d)| dist < d) {
            best = Some((i, dist));
        }
    }
    best.map(|(i, _)| i)
}

/// Returns the direction angle of the path segment nearest to a point.
fn nearest_segment_angle(x: f64, y: f64, path: &[Waypoint]) -> f64 {
    debug_assert!(path.len() >= 2);
    nearest_segment(x, y, path).map_or(0.0, |i| {
        (path[i + 1].y - path[i].y).atan2(path[i + 1].x - path[i].x)
    })
}

/// Waypoints still ahead of a point: those after the start of the nearest
/// segment. A path too short to have a segment counts whole.
fn remaining_waypoints(x: f64, y: f64, path: &[Waypoint]) -> usize {
    nearest_segment(x, y, path).map_or(path.len(), |i| path.len() - (i + 1))
}

// ══════════════════════════════════════════════════════════════════════
// Tests
// ══════════════════════════════════════════════════════════════════════

#[cfg(test)]
mod tests {
    use super::*;
    use probe_perception_traversal_grid::TraversalGrid;
    use probe_robot::GridMetadata;

    fn empty_grid() -> TraversalGrid {
        let meta = GridMetadata {
            width: 200,
            height: 200,
            resolution: 0.05,
            origin_x: -5.0,
            origin_y: -5.0,
        };
        TraversalGrid::new(meta, vec![])
    }

    fn simple_path() -> Vec<Waypoint> {
        vec![
            Waypoint::new(0.0, 0.0),
            Waypoint::new(1.0, 0.0),
            Waypoint::new(2.0, 0.0),
        ]
    }

    fn goal_ahead() -> Pose {
        Pose::new(2.0, 0.0, 0.0)
    }

    // ── DynamicsModel tests ───────────────────────────────────────────

    #[test]
    fn differential_straight_line() {
        let m = DifferentialModel;
        let s = m.step([0.0, 0.0, 0.0], &[1.0, 0.0], 1.0);
        assert!((s[0] - 1.0).abs() < 1e-9);
        assert!(s[1].abs() < 1e-9);
        assert!(s[2].abs() < 1e-9);
    }

    #[test]
    fn differential_turn() {
        let m = DifferentialModel;
        let s = m.step([0.0, 0.0, 0.0], &[0.0, 1.0], 1.0);
        assert!(s[0].abs() < 1e-9);
        assert!(s[1].abs() < 1e-9);
        assert!((s[2] - 1.0).abs() < 1e-9);
    }

    #[test]
    fn single_steer_curvature_clamp() {
        let m = SingleSteerModel {
            min_turning_radius: 1.0,
        };
        // v=1.0, omega=5.0 should be clamped to 1.0
        let s = m.step([0.0, 0.0, 0.0], &[1.0, 5.0], 1.0);
        assert!(
            (s[2] - 1.0).abs() < 1e-9,
            "omega should be clamped to v/R = 1.0"
        );
    }

    #[test]
    fn double_steer_counter_steer() {
        let m = DoubleSteerModel {
            half_wheelbase: 0.5,
            max_steer_rate: 2.0,
        };
        // Opposite rates: omega_f=1, omega_r=-1 → lateral only, no rotation.
        let s = m.step([0.0, 0.0, 0.0], &[1.0, 1.0, -1.0], 0.1);
        // omega_total = 0, lateral = (1-(-1))*0.5 = 1.0
        // x += 1.0*cos(0)*0.1 - 1.0*sin(0)*0.1 = 0.1
        assert!((s[0] - 0.1).abs() < 1e-9);
        assert!(s[2].abs() < 1e-9, "omega_total should be 0");
    }

    #[test]
    fn double_steer_parallel_steer() {
        let m = DoubleSteerModel {
            half_wheelbase: 0.5,
            max_steer_rate: 2.0,
        };
        // Equal rates: omega_f=1, omega_r=1 → rotation, no lateral.
        let s = m.step([0.0, 0.0, 0.0], &[0.0, 1.0, 1.0], 0.1);
        // omega_total = 2, lateral = 0
        assert!((s[2] - 0.2).abs() < 1e-9, "pure rotation");
    }

    #[test]
    fn mecanum_lateral() {
        let m = MecanumModel;
        // Pure lateral movement: vx=0, vy=1, omega=0
        let s = m.step([0.0, 0.0, 0.0], &[0.0, 1.0, 0.0], 1.0);
        assert!(s[0].abs() < 1e-9, "no forward");
        assert!((s[1] - 1.0).abs() < 1e-9, "lateral 1m");
    }

    #[test]
    fn dynamics_factory_creates_correct_dim() {
        assert_eq!(
            create_dynamics_model(KinematicsModel::Differential, 1.0).control_dim(),
            2
        );
        assert_eq!(
            create_dynamics_model(KinematicsModel::SingleSteer, 1.0).control_dim(),
            2
        );
        assert_eq!(
            create_dynamics_model(KinematicsModel::DoubleSteer, 1.0).control_dim(),
            3
        );
        assert_eq!(
            create_dynamics_model(KinematicsModel::Mecanum, 1.0).control_dim(),
            3
        );
    }

    // ── MppiPlanner tests ─────────────────────────────────────────────

    fn make_planner(model: KinematicsModel) -> MppiPlanner {
        let dynamics = create_dynamics_model(model, 1.0);
        let costs = default_costs(model);
        let config = MppiConfig {
            num_samples: 200,
            time_steps: 20,
            seed: Some(42),
            ..MppiConfig::default()
        };
        MppiPlanner::new(config, dynamics, costs)
    }

    #[test]
    fn planner_produces_nonzero_command() {
        let mut planner = make_planner(KinematicsModel::Differential);
        let grid = empty_grid();
        let path = simple_path();
        let goal = goal_ahead();
        let cmd = planner.plan([0.0, 0.0, 0.0], &grid, &path, goal);
        assert!(
            cmd.linear > 0.0,
            "should move forward toward goal, got {}",
            cmd.linear
        );
    }

    #[test]
    // Determinism test: the same seed must yield bit-identical outputs, so an
    // exact float comparison is intended.
    #[allow(clippy::float_cmp)]
    fn planner_deterministic_with_seed() {
        let grid = empty_grid();
        let path = simple_path();
        let goal = goal_ahead();

        let mut p1 = make_planner(KinematicsModel::Differential);
        let cmd1 = p1.plan([0.0, 0.0, 0.0], &grid, &path, goal);

        let mut p2 = make_planner(KinematicsModel::Differential);
        let cmd2 = p2.plan([0.0, 0.0, 0.0], &grid, &path, goal);

        assert_eq!(cmd1.linear, cmd2.linear, "same seed → same result");
        assert_eq!(cmd1.angular, cmd2.angular, "same seed → same result");
    }

    #[test]
    fn planner_warm_starts() {
        let mut planner = make_planner(KinematicsModel::Differential);
        let grid = empty_grid();
        let path = simple_path();
        let goal = goal_ahead();

        let cmd1 = planner.plan([0.0, 0.0, 0.0], &grid, &path, goal);
        let cmd2 = planner.plan([0.1, 0.0, 0.0], &grid, &path, goal);
        // Second call should still produce forward motion.
        assert!(cmd2.linear > 0.0, "warm-start should still move forward");
        let _ = cmd1;
    }

    #[test]
    fn planner_reset_clears_control_seq() {
        let mut planner = make_planner(KinematicsModel::Differential);
        let grid = empty_grid();
        let path = simple_path();
        let goal = goal_ahead();

        let _ = planner.plan([0.0, 0.0, 0.0], &grid, &path, goal);
        assert!(
            planner
                .control_seq
                .iter()
                .any(|c| c.iter().any(|v| *v != 0.0)),
            "planning must leave a non-zero warm start for reset to clear"
        );
        planner.reset();
        // Zeroed in place: the horizon length survives for the next plan().
        assert_eq!(planner.control_seq.len(), planner.config.time_steps);
        assert!(
            planner
                .control_seq
                .iter()
                .all(|c| c.iter().all(|v| *v == 0.0))
        );
        let _ = planner.plan([0.0, 0.0, 0.0], &grid, &path, goal);
    }

    #[test]
    fn planner_mecanum_produces_command() {
        let mut planner = make_planner(KinematicsModel::Mecanum);
        let grid = empty_grid();
        let path = simple_path();
        let goal = goal_ahead();
        let cmd = planner.plan([0.0, 0.0, 0.0], &grid, &path, goal);
        // Mecanum returns 3-axis command.
        assert!(cmd.ground_speed() > 0.0, "should move toward goal");
    }

    #[test]
    fn planner_double_steer_produces_command() {
        let mut planner = make_planner(KinematicsModel::DoubleSteer);
        let grid = empty_grid();
        let path = simple_path();
        let goal = goal_ahead();
        let cmd = planner.plan([0.0, 0.0, 0.0], &grid, &path, goal);
        assert!(cmd.ground_speed() > 0.0, "should move toward goal");
    }

    #[test]
    fn planner_single_steer_produces_command() {
        let mut planner = make_planner(KinematicsModel::SingleSteer);
        let grid = empty_grid();
        let path = simple_path();
        let goal = goal_ahead();
        let cmd = planner.plan([0.0, 0.0, 0.0], &grid, &path, goal);
        assert!(cmd.linear > 0.0, "should move forward");
    }

    #[test]
    fn default_costs_includes_model_specific() {
        let diff = default_costs(KinematicsModel::Differential);
        assert!(diff.iter().any(|c| c.name() == "PreferForwardCost"));
        assert!(!diff.iter().any(|c| c.name() == "TwirlingCost"));

        let mec = default_costs(KinematicsModel::Mecanum);
        assert!(mec.iter().any(|c| c.name() == "TwirlingCost"));
        assert!(!mec.iter().any(|c| c.name() == "PreferForwardCost"));
    }

    // ── CostFn unit tests ─────────────────────────────────────────────

    #[test]
    fn obstacle_cost_collision_returns_high() {
        let cost_fn = ObstacleCost::default();
        // Trajectory endpoint lands outside the grid → UNKNOWN ≥ INSCRIBED.
        let grid = empty_grid();
        let traj = [[0.0, 0.0, 0.0], [999.0, 999.0, 0.0]];
        let ctrl = [[1.0, 0.0, 0.0]];
        let ctx = CostContext {
            grid: &grid,
            path: &[],
            goal: Pose::new(2.0, 0.0, 0.0),
            dt: 0.05,
            ctrl_dim: 2,
        };
        let c = cost_fn.cost(&traj, &ctrl, &ctx);
        assert!(
            c >= 1e5,
            "out-of-bounds should return collision cost, got {c}"
        );
    }

    #[test]
    fn obstacle_cost_free_space_is_low() {
        let cost_fn = ObstacleCost::default();
        let grid = empty_grid();
        // Trajectory within grid, all cells FREE.
        let traj = [[0.0, 0.0, 0.0], [0.1, 0.0, 0.0], [0.2, 0.0, 0.0]];
        let ctrl = [[1.0, 0.0, 0.0], [1.0, 0.0, 0.0]];
        let ctx = CostContext {
            grid: &grid,
            path: &[],
            goal: Pose::new(2.0, 0.0, 0.0),
            dt: 0.05,
            ctrl_dim: 2,
        };
        let c = cost_fn.cost(&traj, &ctrl, &ctx);
        assert!(c < 1.0, "free space should have near-zero cost, got {c}");
    }

    #[test]
    fn smoothness_cost_penalizes_jerk() {
        let cost_fn = SmoothnessCost::default();
        let grid = empty_grid();
        let ctx = CostContext {
            grid: &grid,
            path: &[],
            goal: Pose::new(0.0, 0.0, 0.0),
            dt: 0.05,
            ctrl_dim: 2,
        };

        let smooth = [[1.0, 0.0, 0.0], [1.0, 0.0, 0.0]];
        let jerky = [[1.0, 0.0, 0.0], [-1.0, 0.0, 0.0]];
        let traj = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]];

        let c_smooth = cost_fn.cost(&traj, &smooth, &ctx);
        let c_jerky = cost_fn.cost(&traj, &jerky, &ctx);
        assert!(c_jerky > c_smooth, "jerky controls should cost more");
    }

    #[test]
    // `GoalCost::cost` returns a literal `0.0` when far from the goal.
    #[allow(clippy::float_cmp)]
    fn goal_cost_activates_near_goal() {
        let cost_fn = GoalCost {
            weight: 5.0,
            threshold: 1.0,
        };
        let grid = empty_grid();
        let goal = Pose::new(10.0, 0.0, 0.0);
        let ctx = CostContext {
            grid: &grid,
            path: &[],
            goal,
            dt: 0.05,
            ctrl_dim: 2,
        };

        // Far from goal — inactive (endpoint 10m away).
        let far = [[0.0, 0.0, 0.0], [0.0, 0.0, 0.0]];
        assert_eq!(cost_fn.cost(&far, &[[0.0; 3]], &ctx), 0.0);

        // Near goal — active (endpoint 0.4 m away).
        let near = [[0.0, 0.0, 0.0], [9.6, 0.0, 0.0]];
        assert!(cost_fn.cost(&near, &[[0.0; 3]], &ctx) > 0.0);
    }

    #[test]
    // A cost that does not apply returns a literal `0.0`.
    #[allow(clippy::float_cmp)]
    fn prefer_forward_penalizes_reversing_away_from_the_goal_only() {
        let cost_fn = PreferForwardCost {
            weight: 5.0,
            threshold: 0.5,
        };
        let grid = empty_grid();
        let goal = Pose::new(10.0, 0.0, 0.0);
        let ctx = CostContext {
            grid: &grid,
            path: &[],
            goal,
            dt: 0.05,
            ctrl_dim: 2,
        };
        let reverse = [[-0.5, 0.0, 0.0]; 4];
        let forward = [[0.5, 0.0, 0.0]; 4];

        // Endpoint 10 m from the goal: reversing is penalized, driving forward is not.
        let far = [[0.0, 0.0, 0.0], [0.0, 0.0, 0.0]];
        assert!(cost_fn.cost(&far, &reverse, &ctx) > 0.0);
        assert_eq!(cost_fn.cost(&far, &forward, &ctx), 0.0);

        // Endpoint 0.4 m from the goal: reversing is allowed for the final adjustment.
        let near = [[0.0, 0.0, 0.0], [9.6, 0.0, 0.0]];
        assert_eq!(cost_fn.cost(&near, &reverse, &ctx), 0.0);
    }

    // ── MppiNavigator (NavigationPort) tests ──────────────────────────

    fn make_navigator() -> MppiNavigator {
        let dynamics = create_dynamics_model(KinematicsModel::Differential, 1.0);
        let costs = default_costs(KinematicsModel::Differential);
        let config = MppiConfig {
            num_samples: 200,
            time_steps: 20,
            seed: Some(42),
            ..MppiConfig::default()
        };
        let grid = empty_grid();
        MppiNavigator::new(config, dynamics, costs, grid)
    }

    #[test]
    fn navigator_no_goal_returns_zero() {
        use probe_navigation::NavigationPort;
        let mut nav = make_navigator();
        let input = NavigationInput {
            pose: Pose::new(0.0, 0.0, 0.0),
            velocity: VelocityCommand::ZERO,
            nearest_obstacle: f64::INFINITY,
            timestamp_ms: 100,
        };
        nav.update(&input).expect("nav update");
        let out = nav.output();
        assert!(out.velocity.is_stopped(), "no goal → zero velocity");
        assert!(!out.goal_reached);
    }

    #[test]
    fn navigator_with_goal_produces_motion() {
        use probe_navigation::NavigationPort;
        let mut nav = make_navigator();
        nav.set_goal(Pose::new(2.0, 0.0, 0.0)).expect("set goal");
        nav.set_path(simple_path());

        let input = NavigationInput {
            pose: Pose::new(0.0, 0.0, 0.0),
            velocity: VelocityCommand::ZERO,
            nearest_obstacle: f64::INFINITY,
            timestamp_ms: 100,
        };
        nav.update(&input).expect("nav update");
        let out = nav.output();
        assert!(out.velocity.linear > 0.0, "should move toward goal");
        assert!(!out.goal_reached);
        assert!(nav.has_goal());
    }

    #[test]
    fn navigator_remaining_waypoints_shrink_as_the_path_is_followed() {
        use probe_navigation::NavigationPort;
        let mut nav = make_navigator();
        nav.set_goal(Pose::new(3.0, 0.0, 0.0)).expect("set goal");
        nav.set_path(vec![
            Waypoint::new(0.0, 0.0),
            Waypoint::new(1.0, 0.0),
            Waypoint::new(2.0, 0.0),
            Waypoint::new(3.0, 0.0),
        ]);
        let at = |x: f64| NavigationInput {
            pose: Pose::new(x, 0.0, 0.0),
            velocity: VelocityCommand::ZERO,
            nearest_obstacle: f64::INFINITY,
            timestamp_ms: 100,
        };

        // On the first segment every waypoint but the start is still ahead.
        nav.update(&at(0.2)).expect("nav update");
        assert_eq!(nav.output().remaining_waypoints, 3);
        // On the last segment only the goal is left.
        nav.update(&at(2.5)).expect("nav update");
        assert_eq!(nav.output().remaining_waypoints, 1);
    }

    #[test]
    fn navigator_detects_arrival() {
        use probe_navigation::NavigationPort;
        let mut nav = make_navigator();
        nav.set_goal(Pose::new(1.0, 0.0, 0.0)).expect("set goal");

        let input = NavigationInput {
            pose: Pose::new(1.0, 0.0, 0.0), // already at goal
            velocity: VelocityCommand::ZERO,
            nearest_obstacle: f64::INFINITY,
            timestamp_ms: 100,
        };
        nav.update(&input).expect("nav update");
        let out = nav.output();
        assert!(out.goal_reached, "should detect arrival");
        assert!(out.velocity.is_stopped());
    }

    #[test]
    fn navigator_cancel_stops() {
        use probe_navigation::NavigationPort;
        let mut nav = make_navigator();
        nav.set_goal(Pose::new(2.0, 0.0, 0.0)).expect("set goal");
        assert!(nav.has_goal());

        nav.cancel();
        assert!(!nav.has_goal());
        assert!(nav.output().velocity.is_stopped());
    }

    #[test]
    fn navigator_name_and_interval() {
        use probe_navigation::NavigationPort;
        let nav = make_navigator();
        assert_eq!(nav.name(), "MppiNavigator");
        assert_eq!(nav.interval_ms(), 50);
    }
}
