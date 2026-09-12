//! A* Fleet-routing [`PlannerPort`] reference implementation (TASK-047).
//!
//! This is a thin adapter, not a new pathfinder: it delegates to the tested A*
//! in [`probe_world::RouteGraph::shortest_path`] (shared kernel) and maps the
//! result into the orchestration port's [`ExecutionPlan`] / [`PlanError`].
//! Reusing the kernel graph keeps Fleet routing consistent with the world IR
//! and avoids a second A* to maintain.
//!
//! The route graph is injected at construction; the Fleet Server builds it from
//! the active `WorldModel` at assembly time (`TASK-049`). The `PlannerPort::plan`
//! signature carries only the request, so the graph is held as state.

use probe_orchestration::{ExecutionPlan, PlanError, PlanRequest, PlannerPort};
use probe_world::{RouteGraph, WorldError};

/// A* router backed by a `probe-world` [`RouteGraph`].
#[derive(Debug, Clone)]
pub struct AstarRouter {
    graph: RouteGraph,
}

impl AstarRouter {
    /// Build a router over an existing route graph.
    #[must_use]
    pub fn new(graph: RouteGraph) -> Self {
        Self { graph }
    }

    /// The underlying route graph.
    #[must_use]
    pub fn graph(&self) -> &RouteGraph {
        &self.graph
    }
}

impl PlannerPort for AstarRouter {
    fn plan(&mut self, req: &PlanRequest) -> Result<ExecutionPlan, PlanError> {
        match self.graph.shortest_path(&req.origin, &req.destination) {
            Ok(path) => Ok(ExecutionPlan {
                task_id: req.task_id,
                robot_id: req.robot_id,
                waypoints: path.node_ids,
            }),
            Err(WorldError::RouteNodeNotFound(id)) => Err(PlanError::UnknownNode(id)),
            Err(WorldError::NoPath { from, to }) => Err(PlanError::NoRoute {
                origin: from,
                destination: to,
            }),
            // `shortest_path` only returns `RouteNodeNotFound` or `NoPath`; any
            // other variant is treated as "no usable route" rather than panicking.
            Err(_) => Err(PlanError::NoRoute {
                origin: req.origin.clone(),
                destination: req.destination.clone(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_world::{Direction, Pose, RouteLink, RouteNode};
    use uuid::Uuid;

    fn node(id: &str, x: f64, y: f64) -> RouteNode {
        RouteNode {
            enabled: true,
            id: id.to_owned(),
            label: None,
            position: Pose::new(x, y, 0.0),
            constraints: vec![],
            service_point: false,
        }
    }

    fn link(id: &str, from: &str, to: &str) -> RouteLink {
        RouteLink {
            enabled: true,
            id: id.to_owned(),
            from: from.to_owned(),
            to: to.to_owned(),
            direction: Direction::Bidirectional,
            speed_limit: None,
            cost: None,
        }
    }

    fn line_graph() -> RouteGraph {
        // A --- B --- C
        let nodes = vec![
            node("A", 0.0, 0.0),
            node("B", 1.0, 0.0),
            node("C", 2.0, 0.0),
        ];
        let links = vec![link("L1", "A", "B"), link("L2", "B", "C")];
        RouteGraph::from_nodes_and_links(nodes, &links)
    }

    fn request(origin: &str, destination: &str) -> PlanRequest {
        PlanRequest {
            task_id: Uuid::new_v4(),
            robot_id: Uuid::new_v4(),
            origin: origin.into(),
            destination: destination.into(),
        }
    }

    #[test]
    fn plans_route_as_waypoints() {
        let req = request("A", "C");
        let mut router = AstarRouter::new(line_graph());
        let plan = router.plan(&req).unwrap();
        assert_eq!(plan.task_id, req.task_id);
        assert_eq!(plan.robot_id, req.robot_id);
        assert_eq!(plan.waypoints, vec!["A", "B", "C"]);
    }

    #[test]
    fn unknown_node_maps_to_unknown_node_error() {
        let mut router = AstarRouter::new(line_graph());
        let err = router.plan(&request("A", "Z")).unwrap_err();
        assert_eq!(err, PlanError::UnknownNode("Z".to_owned()));
    }

    #[test]
    fn disconnected_maps_to_no_route() {
        // Two nodes, no link between them.
        let nodes = vec![node("A", 0.0, 0.0), node("B", 1.0, 0.0)];
        let graph = RouteGraph::from_nodes_and_links(nodes, &[]);
        let mut router = AstarRouter::new(graph);
        let err = router.plan(&request("A", "B")).unwrap_err();
        assert_eq!(
            err,
            PlanError::NoRoute {
                origin: "A".to_owned(),
                destination: "B".to_owned(),
            }
        );
    }

    #[test]
    fn graph_accessor_exposes_node_count() {
        let router = AstarRouter::new(line_graph());
        assert_eq!(router.graph().node_count(), 3);
    }
}
