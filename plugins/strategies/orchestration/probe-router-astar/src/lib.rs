//! A* Fleet-routing [`PlannerPort`] reference implementation.
//!
//! This is a thin adapter, not a new pathfinder: it delegates to the tested A*
//! in [`probe_world::RouteGraph::shortest_path`] (shared kernel), or to its
//! search by time for a request that carries the robot's drive times, and maps
//! the result into the orchestration port's [`ExecutionPlan`] / [`PlanError`].
//! Reusing the kernel graph keeps Fleet routing consistent with the world IR
//! and avoids a second A* to maintain.
//!
//! The route graph is injected at construction; the Fleet Server builds it from
//! the loaded `WorldModel` at startup. The `PlannerPort::plan`
//! signature carries only the request, so the graph is held as state: the
//! design graph, every node and link drawn. What is switched off right now comes
//! with each request instead.

use probe_orchestration::{ExecutionPlan, PlanError, PlanRequest, PlannerPort};
use probe_world::{Congestion, RouteGraph, TravelTime, WorldError};

/// A* router backed by a `probe-world` [`RouteGraph`].
#[derive(Debug, Clone)]
pub struct AstarRouter {
    graph: RouteGraph,
}

impl AstarRouter {
    /// Builds a router over an existing route graph.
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
        let found = match (req.travel, req.arriving_from.as_deref()) {
            (Some(times), None) => self.graph.quickest_path_avoiding(
                &req.origin,
                &req.destination,
                &req.closed_nodes,
                &req.closed_links,
                &TravelTime::from_millis(times.cruise_mm_s, times.turn_ms_per_rad, times.stop_ms),
                &congestion(&req.busy),
            ),
            (Some(times), Some(behind)) => self.graph.quickest_path_arriving(
                (behind, &req.origin),
                &req.destination,
                &req.closed_nodes,
                &req.closed_links,
                &TravelTime::from_millis(times.cruise_mm_s, times.turn_ms_per_rad, times.stop_ms),
                &congestion(&req.busy),
            ),
            (None, _) => self.graph.shortest_path_avoiding(
                &req.origin,
                &req.destination,
                &req.closed_nodes,
                &req.closed_links,
            ),
        };
        match found {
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

/// `busy` as the route graph reads it, in seconds.
fn congestion(busy: &probe_orchestration::Busy) -> Congestion {
    let seconds = |places: &[(String, u32)]| {
        places
            .iter()
            .map(|(id, ms)| (id.clone(), f64::from(*ms) / 1000.0))
            .collect()
    };
    Congestion {
        nodes: seconds(&busy.nodes),
        links: seconds(&busy.links),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use probe_world::{Pose, RouteLink, RouteNode};
    use uuid::Uuid;

    fn node(id: &str, x: f64, y: f64) -> RouteNode {
        RouteNode {
            enabled: true,
            id: id.to_owned(),
            label: None,
            position: Pose::new(x, y, 0.0),
            constraints: vec![],
            service_point: false,
            wait_models: Vec::new(),
            arrival_radius: None,
        }
    }

    fn link(id: &str, from: &str, to: &str) -> RouteLink {
        RouteLink {
            trajectory: None,
            enabled: true,
            id: id.to_owned(),
            from: from.to_owned(),
            to: to.to_owned(),
            speed_limit: None,
            cost: None,
            drive: None,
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
            closed_nodes: Vec::new(),
            closed_links: Vec::new(),
            travel: None,
            busy: probe_orchestration::Busy::default(),
            arriving_from: None,
        }
    }

    /// A --- B --- C straight but slow, and A --- D --- C round a corner at
    /// full speed: asked with the robot's times the router takes the way that
    /// is quicker, asked without them the shorter.
    #[test]
    fn a_request_with_drive_times_is_planned_by_time() {
        let nodes = vec![
            node("A", 0.0, 0.0),
            node("B", 10.0, 0.0),
            node("C", 20.0, 0.0),
            node("D", 10.0, 5.0),
        ];
        let slow = |id: &str, from: &str, to: &str| RouteLink {
            speed_limit: Some(0.2),
            ..link(id, from, to)
        };
        let links = vec![
            slow("L1", "A", "B"),
            slow("L2", "B", "C"),
            link("L3", "A", "D"),
            link("L4", "D", "C"),
        ];
        let mut router = AstarRouter::new(RouteGraph::from_nodes_and_links(nodes, &links));

        let by_metres = request("A", "C");
        assert_eq!(router.plan(&by_metres).unwrap().waypoints, ["A", "B", "C"]);

        let mut by_time = request("A", "C");
        by_time.travel = Some(probe_orchestration::DriveTimes {
            cruise_mm_s: 1000,
            turn_ms_per_rad: 1000,
            stop_ms: 2000,
        });
        assert_eq!(router.plan(&by_time).unwrap().waypoints, ["A", "D", "C"]);

        // A robot standing on the way round for longer than the slow links cost.
        by_time.busy.nodes = vec![("D".to_owned(), 120_000)];
        assert_eq!(router.plan(&by_time).unwrap().waypoints, ["A", "B", "C"]);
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
    fn a_closed_node_or_link_is_planned_around_and_a_closed_end_is_unknown() {
        // A --- B --- C, and A --- D --- C the long way.
        let nodes = vec![
            node("A", 0.0, 0.0),
            node("B", 1.0, 0.0),
            node("C", 2.0, 0.0),
            node("D", 1.0, 5.0),
        ];
        let links = vec![
            link("L1", "A", "B"),
            link("L2", "B", "C"),
            link("L3", "A", "D"),
            link("L4", "D", "C"),
        ];
        let mut router = AstarRouter::new(RouteGraph::from_nodes_and_links(nodes, &links));

        let mut req = request("A", "C");
        req.closed_nodes = vec!["B".into()];
        assert_eq!(router.plan(&req).unwrap().waypoints, ["A", "D", "C"]);

        let mut req = request("A", "C");
        req.closed_links = vec!["L2".into()];
        assert_eq!(router.plan(&req).unwrap().waypoints, ["A", "D", "C"]);

        let mut req = request("A", "C");
        req.closed_nodes = vec!["C".into()];
        assert_eq!(
            router.plan(&req).unwrap_err(),
            PlanError::UnknownNode("C".into())
        );
    }

    #[test]
    fn graph_accessor_exposes_node_count() {
        let router = AstarRouter::new(line_graph());
        assert_eq!(router.graph().node_count(), 3);
    }
}
