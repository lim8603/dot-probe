//! Default navigation stack: the in-tree `NavigationPort` implementation.
//!
//! A stack of cost-aware A*, path smoothing, MPPI local planning, and
//! Node-Link graph following. See ADR-013.
//!
//! `TraversalGrid`, the local costmap these planners read, lives in the
//! `probe-perception-traversal-grid` crate.
//!
//! # Crate contents
//!
//! - [`AStarPlanner`] — cost-aware A* path planner
//! - [`PathSmoother`] — circular-arc iterative path smoother
//! - [`MppiPlanner`] / [`MppiNavigator`] — MPPI local planner
//! - [`NodeLinkFollower`] / [`NodeLinkNavigator`] — Node-Link graph follower

pub mod astar;
pub mod mppi;
pub mod node_link;
pub mod smoother;

pub use astar::{AStarConfig, AStarPlanner, PlanError, PlannedPath};
pub use mppi::{
    CostContext, CostFn, DifferentialModel, DoubleSteerModel, DynamicsModel, MecanumModel,
    MppiConfig, MppiNavigator, MppiPlanner, SingleSteerModel, create_dynamics_model, default_costs,
};
pub use node_link::{
    LinkProgress, NodeLinkConfig, NodeLinkFollower, NodeLinkNavigator, NodeState, NodeWindow,
    TransitionMode, WindowNode,
};
pub use smoother::{PathSmoother, SmootherConfig};
