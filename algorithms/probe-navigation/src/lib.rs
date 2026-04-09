//! Navigation algorithm implementations for Probe.
//!
//! Contains `NavigationPort` and `PerceptionPort` implementations that were
//! extracted from `probe-robot` per ADR-006 ("core contains only traits,
//! implementations live in separate crates").
//!
//! # Crate contents
//!
//! - [`TraversalGrid`] — layered 2D cost grid (local costmap)
//! - [`AStarPlanner`] — cost-aware A* path planner
//! - [`PathSmoother`] — circular-arc iterative path smoother
//! - [`MppiPlanner`] / [`MppiNavigator`] — MPPI local planner
//! - [`NodeLinkFollower`] / [`NodeLinkNavigator`] — Node-Link graph follower

pub mod traversal;
pub mod astar;
pub mod smoother;
pub mod mppi;
pub mod node_link;

pub use traversal::{TraversalGrid, TraversalConfig, TraversalLayer};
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
