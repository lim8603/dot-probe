//! The route a robot holds, as the wire carries it: the release it took, the
//! route it says it holds and its answer to a question about it. See ADR-113.

use probe_fleet_interface::state::{HeldRoute, HeldRouteReport, ReleaseHeld, RobotTaskEvent};
use uuid::Uuid;

use crate::{layout_from_pb, layout_to_pb, pb};

/// The wire form of the release a robot holds.
#[must_use]
pub fn release_to_pb(held: &ReleaseHeld) -> pb::ReleaseHeld {
    pb::ReleaseHeld {
        revision: held.revision,
        until: held.until,
        beyond_mm: held.beyond_mm,
    }
}

/// The port's form of the release a robot holds.
#[must_use]
pub fn release_from_pb(held: &pb::ReleaseHeld) -> ReleaseHeld {
    ReleaseHeld {
        revision: held.revision,
        until: held.until,
        beyond_mm: held.beyond_mm,
    }
}

/// The wire form of a held route.
#[must_use]
pub fn held_route_to_pb(route: &HeldRoute) -> pb::HeldRoute {
    pb::HeldRoute {
        attempt: route.attempt,
        hash: route.hash.clone(),
        layout: route.layout.as_ref().map(layout_to_pb),
        starts_on_link: route.starts_on_link,
        rejoin: route.rejoin,
    }
}

/// The port's form of a held route. A layout that names nothing reads as none.
#[must_use]
pub fn held_route_from_pb(route: &pb::HeldRoute) -> HeldRoute {
    HeldRoute {
        attempt: route.attempt,
        hash: route.hash.clone(),
        layout: route.layout.as_ref().and_then(layout_from_pb),
        starts_on_link: route.starts_on_link,
        rejoin: route.rejoin,
    }
}

/// The wire form of what a robot says it holds.
#[must_use]
pub fn held_route_report_to_pb(report: &HeldRouteReport) -> pb::HeldRouteReport {
    pb::HeldRouteReport {
        route: report.route.as_ref().map(held_route_to_pb),
    }
}

/// The port's form of what a robot says it holds.
#[must_use]
pub fn held_route_report_from_pb(report: &pb::HeldRouteReport) -> HeldRouteReport {
    HeldRouteReport {
        route: report.route.as_ref().map(held_route_from_pb),
    }
}

/// The port's event for a robot's answer to a question about its route. A task id
/// that is set and does not parse names nothing the fleet holds, so it maps to
/// nothing; an empty one is the robot saying it holds no route.
#[must_use]
pub fn route_report_from_pb(robot_id: Uuid, report: &pb::RouteReport) -> Option<RobotTaskEvent> {
    let task_id = if report.task_id.is_empty() {
        None
    } else {
        Some(Uuid::parse_str(&report.task_id).ok()?)
    };
    Some(RobotTaskEvent::RouteReport {
        robot_id,
        task_id,
        route: report
            .route
            .as_ref()
            .map(|route| Box::new(held_route_from_pb(route))),
        nodes: report.nodes.clone(),
    })
}

/// The wire form of an answer about the route a robot holds for `task`.
#[must_use]
pub fn route_report_to_pb(
    task: Option<Uuid>,
    route: Option<&HeldRoute>,
    nodes: &[String],
) -> pb::RouteReport {
    pb::RouteReport {
        task_id: task.map(|id| id.to_string()).unwrap_or_default(),
        route: route.map(held_route_to_pb),
        nodes: nodes.to_vec(),
    }
}

/// What a robot publishes on the event topic for a task it ended.
#[must_use]
pub fn failed_event(failed: pb::TaskFailed) -> pb::RobotEvent {
    pb::RobotEvent {
        event: Some(pb::robot_event::Event::TaskFailed(failed)),
    }
}

/// What a robot publishes on the event topic as the answer to a question about
/// its route.
#[must_use]
pub fn route_report_event(report: pb::RouteReport) -> pb::RobotEvent {
    pb::RobotEvent {
        event: Some(pb::robot_event::Event::RouteReport(report)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a robot says of a route survives the wire, a layout and flags with
    /// it, and an answer that names no route says so.
    #[test]
    fn a_held_route_round_trips() {
        let route = HeldRoute {
            attempt: 2,
            hash: "4277c6d141ae8379".to_owned(),
            layout: Some(probe_fleet_interface::LayoutRef {
                map: "hall".to_owned(),
                hash: "00ff".to_owned(),
            }),
            starts_on_link: true,
            rejoin: false,
        };
        assert_eq!(held_route_from_pb(&held_route_to_pb(&route)), route);
        let said = HeldRouteReport { route: Some(route) };
        assert_eq!(
            held_route_report_from_pb(&held_route_report_to_pb(&said)),
            said
        );
        let none = HeldRouteReport::default();
        assert_eq!(
            held_route_report_from_pb(&held_route_report_to_pb(&none)),
            none
        );
    }

    #[test]
    fn an_answer_about_the_route_reaches_the_fleet_as_an_event() {
        let robot = Uuid::new_v4();
        let task = Uuid::new_v4();
        let route = HeldRoute {
            attempt: 1,
            hash: "h".to_owned(),
            layout: None,
            starts_on_link: false,
            rejoin: false,
        };
        let nodes = vec!["A".to_owned(), "B".to_owned()];
        let wire = route_report_to_pb(Some(task), Some(&route), &nodes);
        assert_eq!(
            route_report_from_pb(robot, &wire),
            Some(RobotTaskEvent::RouteReport {
                robot_id: robot,
                task_id: Some(task),
                route: Some(Box::new(route)),
                nodes,
            })
        );
        // No route held: no task, no route, no nodes.
        assert_eq!(
            route_report_from_pb(robot, &route_report_to_pb(None, None, &[])),
            Some(RobotTaskEvent::RouteReport {
                robot_id: robot,
                task_id: None,
                route: None,
                nodes: Vec::new(),
            })
        );
        // A task id that names nothing is no event.
        let garbled = pb::RouteReport {
            task_id: "not-a-uuid".to_owned(),
            ..Default::default()
        };
        assert_eq!(route_report_from_pb(robot, &garbled), None);
    }
}
