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
    /// How the robot spends time driving, for a route that takes it the least
    /// time. `None` asks for the shortest route, as a caller that knows nothing
    /// of the robot's drive does. See ADR-109.
    #[serde(default)]
    pub travel: Option<DriveTimes>,
    /// What stands in the way right now, for a route by time to weigh against
    /// the time it saves. Read only with `travel`. See ADR-109.
    #[serde(default)]
    pub busy: Busy,
    /// The node behind a robot that stands on the link from it into
    /// `origin`: a route by time counts the turn at `origin` from that link
    /// onto the first link of the route, as at any node a route passes.
    /// `None` for a robot on `origin`, whose facing there is not counted.
    /// Read only with `travel`. See ADR-109.
    #[serde(default)]
    pub arriving_from: Option<String>,
}

/// What stands in the way of a route right now, as the time it adds: the
/// caller's reading of how busy each place is. See ADR-109.
///
/// A route adds a node's milliseconds for each node it enters after its start
/// and a link's for each link it drives. Both lists are sorted by id and name
/// a place once, so two requests over the same reading compare equal.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Busy {
    /// Milliseconds added for entering a node, by node id.
    pub nodes: Vec<(String, u32)>,
    /// Milliseconds added for driving a link, by link id.
    pub links: Vec<(String, u32)>,
}

/// How a robot spends time driving a route: what a planner reads the route's
/// links and corners as seconds by. See ADR-109.
///
/// Whole millimetres per second and milliseconds: a request is compared for
/// equality, and a float would leave it without `Eq`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DriveTimes {
    /// The speed it drives a link at where the link's limit allows it, mm/s.
    pub cruise_mm_s: u32,
    /// How long it takes to turn one radian on a node, ms.
    pub turn_ms_per_rad: u32,
    /// What a turn on a node costs beyond the turning, ms: braking to a stop
    /// before it and getting back to speed after.
    pub stop_ms: u32,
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
            travel: None,
            busy: Busy::default(),
            arriving_from: None,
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
