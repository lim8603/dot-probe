//! Navigation algorithm implementations for Probe — default stack.
//!
//! Per ADR-013, this crate is the in-tree builtin implementation of
//! `NavigationPort`. Contains a stack of cost-aware A*, path smoothing,
//! MPPI local planning, and Node-Link graph following.
//!
//! `TraversalGrid` (the local costmap used by these planners) is a
//! `PerceptionPort` implementation and lives in
//! `algorithms/perceptions/probe-perception-traversal-grid/`.
//!
//! # Crate contents
//!
//! - [`AStarPlanner`] — cost-aware A* path planner
//! - [`PathSmoother`] — circular-arc iterative path smoother
//! - [`MppiPlanner`] / [`MppiNavigator`] — MPPI local planner
//! - [`NodeLinkFollower`] / [`NodeLinkNavigator`] — Node-Link graph follower

pub mod astar;
pub mod smoother;
pub mod mppi;
pub mod node_link;

pub use astar::{AStarPlanner, AStarConfig, PlannedPath, PlanError};
pub use smoother::{PathSmoother, SmootherConfig};
pub use node_link::{
    NodeLinkFollower, NodeLinkNavigator, NodeLinkConfig,
    NodeWindow, WindowNode, LinkProgress, NodeState, TransitionMode,
};
pub use mppi::{
    MppiPlanner, MppiConfig, MppiNavigator,
    DynamicsModel, CostFn, CostContext,
    DifferentialModel, SingleSteerModel, DoubleSteerModel, MecanumModel,
    create_dynamics_model, default_costs,
};
