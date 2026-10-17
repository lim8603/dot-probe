//! `PlannerPort` — Task → execution plan (route) conversion.

use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

/// A request to plan a route for an allocated task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanRequest {
    /// The task being planned.
    pub task_id: Uuid,
    /// The robot the task is allocated to.
    pub robot_id: Uuid,
    /// Start node identifier.
    pub origin: String,
    /// Goal node identifier.
    pub destination: String,
    /// Nodes switched off right now, by id: the route neither passes nor ends
    /// on them. A planner keeps the graph it was built on, which does not
    /// change when the site switches something off, so the caller names what
    /// is off with every request.
    #[serde(default)]
    pub closed_nodes: Vec<String>,
    /// Links switched off right now, by id: the route does not take them.
    #[serde(default)]
    pub closed_links: Vec<String>,
}

/// A planned route: an ordered list of node identifiers.
///
/// Seam-first: waypoints are opaque node ids; the graph model stays inside the
/// planner implementation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionPlan {
    /// The planned task.
    pub task_id: Uuid,
    /// The robot the plan is for.
    pub robot_id: Uuid,
    /// Ordered node ids from `origin` to `destination` (inclusive).
    pub waypoints: Vec<String>,
}

/// Reasons a route could not be produced.
///
/// `#[non_exhaustive]`: ports are semver-stable API (ADR-019 §4).
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum PlanError {
    /// No path exists between the endpoints.
    #[error("no route from {origin} to {destination}")]
    NoRoute {
        /// Requested origin node.
        origin: String,
        /// Requested destination node.
        destination: String,
    },
    /// An endpoint is not a known node in the graph.
    #[error("unknown node: {0}")]
    UnknownNode(String),
}

/// Strategy that converts a task into an execution plan (Tier 1 routing,
/// ADR-009).
///
/// The trait method is synchronous. ADR-015 §6 allows the Fleet Server to move
/// planning to `spawn_blocking` when it can exceed the tick budget; today the
/// server calls it directly. Implementations must be deterministic (BR-004).
pub trait PlannerPort: Send {
    /// Plan a route for `req`.
    ///
    /// # Errors
    /// Returns [`PlanError::NoRoute`] if the endpoints are not connected, or
    /// [`PlanError::UnknownNode`] if an endpoint is not in the graph.
    fn plan(&mut self, req: &PlanRequest) -> Result<ExecutionPlan, PlanError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(origin: &str, destination: &str) -> PlanRequest {
        PlanRequest {
            task_id: Uuid::new_v4(),
            robot_id: Uuid::new_v4(),
            origin: origin.into(),
            destination: destination.into(),
            closed_nodes: Vec::new(),
            closed_links: Vec::new(),
        }
    }

    /// A minimal in-test strategy proves the trait is object-safe and
    /// implementable.
    #[test]
    fn port_is_object_safe_and_implementable() {
        struct DirectPlanner;
        impl PlannerPort for DirectPlanner {
            fn plan(&mut self, req: &PlanRequest) -> Result<ExecutionPlan, PlanError> {
                if req.destination.is_empty() {
                    return Err(PlanError::UnknownNode(req.destination.clone()));
                }
                Ok(ExecutionPlan {
                    task_id: req.task_id,
                    robot_id: req.robot_id,
                    waypoints: vec![req.origin.clone(), req.destination.clone()],
                })
            }
        }

        let mut planner: Box<dyn PlannerPort> = Box::new(DirectPlanner);
        let plan = planner.plan(&request("A", "B")).unwrap();
        assert_eq!(plan.waypoints, vec!["A".to_string(), "B".to_string()]);

        let err = planner.plan(&request("A", "")).unwrap_err();
        assert_eq!(err, PlanError::UnknownNode(String::new()));
    }
}
