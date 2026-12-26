//! VDA 5050 robots on the fleet's own broker: the virtual robots of
//! `servers/vda-robot`, written from the standard alone, against the fleet's
//! adapter. One reading of the standard cannot pass on both sides by itself.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use std::sync::Arc;
use std::time::Duration;

use probe_fleet_interface::types::{Capabilities, capability};
use probe_fleet_interface_vda5050::hub::Vda5050Hub;
use probe_fleet_server::estop_latch::{LatchCause, Person, StopScope};
use probe_fleet_server::estop_live::EstopPhase;
use probe_fleet_server::fleet_core::{PoseRequestState, PoseSender, WorldParts};
use probe_fleet_server::runtime::WorldInstall;
use probe_fleet_server::{FleetRuntime, Mission, MissionSpec, RobotSession, Task, TaskDag};
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_vda_robot::link::Link;
use probe_vda_robot::robot::Robot;
use probe_vda_robot::roster::Roster;
use probe_world::nurbs::Nurbs;
use probe_world::{RouteGraph, RouteLink, RouteNode};
use tokio::sync::watch;
use uuid::Uuid;

use common::conduit::{drive_until, snapshot, start_broker_with};
use common::world::{link, node, node_at, zone};

const MAP: &str = "floor-1";
const SERIAL: &str = "VDA-01";
/// Far past what any drive here takes.
const PATIENCE: Duration = Duration::from_secs(30);

/// A line A(0) - M(10) - B(20), one zone to a node so the way is released piece by
/// piece, and C reached from B by a curve alone.
fn world() -> (RouteGraph, WorldInstall) {
    let nodes: Vec<RouteNode> = vec![
        node("A", 0.0),
        node("M", 10.0),
        node("B", 20.0),
        node_at("C", 26.0, 6.0),
    ];
    let bend = Nurbs::arc([20.0, 0.0], 0.0, [26.0, 6.0]).unwrap();
    let curve = |id: &str, from: &str, to: &str, shape: Nurbs| RouteLink {
        trajectory: Some(shape),
        ..link(id, from, to)[0].clone()
    };
    let back = bend.reversed();
    let links: Vec<RouteLink> = [
        link("AM", "A", "M").to_vec(),
        link("MB", "M", "B").to_vec(),
        vec![curve("BC", "B", "C", bend), curve("CB", "C", "B", back)],
    ]
    .concat();
    let graph = RouteGraph::from_nodes_and_links(nodes, &links);
    let parts = WorldParts {
        graph: graph.clone(),
        zones: vec![
            zone("ZA", -5.0, 5.0),
            zone("ZM", 5.0, 15.0),
            zone("ZB", 15.0, 23.0),
        ],
        ports: Vec::new(),
        equipments: Vec::new(),
        protocols: Vec::new(),
        map: MAP.to_owned(),
        planner: Box::new(AstarRouter::new(graph.clone())),
        chargers: Vec::new(),
    };
    let install = WorldInstall {
        hash: Some("w1".to_owned()),
        parts,
    };
    (graph, install)
}

/// A fleet with one virtual robot on its broker, which starts at A.
struct Site {
    fleet: FleetRuntime,
    robot: Uuid,
    /// Dropped, the robot ends.
    _running: watch::Sender<bool>,
}

/// `extra` = the robot's own lines of the roster.
fn site(extra: &str) -> Site {
    let (port, hub) = start_broker_with(|broker| Vda5050Hub::attach(broker).unwrap());
    let (graph, install) = world();
    let mut fleet = FleetRuntime::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(graph)),
        Box::new(BasicTrafficManager::new()),
    );
    fleet.install_world(install);

    let robot = Uuid::new_v4();
    let mut caps = Capabilities::new();
    caps.add(capability::NAVIGATION);
    let shelf = fleet.bundle_shelf();
    let layouts = Arc::new(move |hash: &str| shelf.get(probe_world::BUNDLE_KIND_LAYOUT, hash));
    let adapter = hub.adapter(robot, SERIAL, caps, layouts).unwrap();
    fleet.register_robot(RobotSession::new(Box::new(adapter)).with_serial_number(SERIAL));

    let maps = if extra.contains("maps") {
        String::new()
    } else {
        format!("maps = [{{ id = \"{MAP}\", version = \"1\" }}]")
    };
    let roster = format!(
        "[fleet]\nbroker = \"127.0.0.1:{port}\"\n[[robots]]\nid = \"{robot}\"\n\
         serial_number = \"{SERIAL}\"\nstart = {{ x = 0.0, y = 0.0, map = \"{MAP}\" }}\n\
         maximum_speed = 4.0\nacceleration = 4.0\nmaximum_angular_speed = 6.0\n{maps}\n{extra}"
    );
    let mut roster = Roster::parse(&roster, std::path::Path::new(".")).unwrap();
    let config = roster.robots.remove(0);
    let (running, stop) = watch::channel(false);
    tokio::spawn(Link::new(Robot::new(config), ("127.0.0.1".to_owned(), port), None).run(stop));
    Site {
        fleet,
        robot,
        _running: running,
    }
}

impl Site {
    /// Sends work driving to `target`, and returns its task.
    fn drive_to(&mut self, target: &str) -> Uuid {
        let task = Task::new("navigate")
            .with_capability(capability::NAVIGATION)
            .with_target(target);
        let id = task.id().as_uuid();
        let dag = TaskDag::new(vec![task]).unwrap();
        self.fleet
            .submit_mission(Mission::new(MissionSpec::new(target), dag))
            .unwrap();
        id
    }

    async fn until(
        &mut self,
        budget: Duration,
        done: impl Fn(&FleetRuntime, Uuid) -> bool,
    ) -> bool {
        let robot = self.robot;
        drive_until(&mut self.fleet, budget, |fleet| done(fleet, robot)).await
    }

    /// Runs until the robot finished `task` and stands at `(x, y)`.
    async fn arrives(&mut self, task: Uuid, (x, y): (f64, f64)) {
        let there = self
            .until(PATIENCE, |fleet, robot| {
                let robot = snapshot(fleet, robot);
                robot.reported_completed.contains(&task)
                    && robot.current_task.is_none()
                    && (robot.x - x).hypot(robot.y - y) < 0.1
            })
            .await;
        assert!(
            there,
            "{:#?}\n{:?}",
            snapshot(&self.fleet, self.robot),
            self.alarms()
        );
    }

    fn alarms(&self) -> Vec<String> {
        let robot = self.robot.to_string();
        self.fleet
            .active_alarms()
            .filter(|a| a.source == robot)
            .map(|a| a.code.as_str().to_owned())
            .collect()
    }
}

/// Handed over, released zone by zone and along the curve, the robot drives there
/// and back, and nothing is left standing against it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_robot_drives_to_the_end_of_a_curve_and_back() {
    let mut site = site("");
    let there = site.drive_to("C");
    site.arrives(there, (26.0, 6.0)).await;
    let back = site.drive_to("A");
    site.arrives(back, (0.0, 0.0)).await;
    assert!(site.alarms().is_empty(), "{:?}", site.alarms());
}

/// Every second order message is lost on the way, the robot's link drops now and
/// then, and it says where it is only every 30 s: the work is done all the same.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_robot_on_a_bad_link_still_does_its_work() {
    let mut site = site(
        "lose_order_every = 2\nstate_interval_s = 30.0\ndrop_link = { after_s = 4.0, for_s = 1.0 }",
    );
    let task = site.drive_to("B");
    site.arrives(task, (20.0, 0.0)).await;
}

/// A robot that does not know where it is refuses a place that is not its own, in its own
/// words, and finds itself by one that is: it is given work from then on.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_lost_robot_is_sent_its_place_and_works() {
    let mut site = site("start_lost = true");
    let robot = site.robot;
    let ready = site
        .until(PATIENCE, |fleet, robot| {
            let robot = snapshot(fleet, robot);
            robot.reported && robot.pose_blocked().is_none()
        })
        .await;
    assert!(ready, "{:?}", snapshot(&site.fleet, robot).pose_blocked());
    let mut sent = async |x: f64| {
        let by = PoseSender {
            sub: "u-1".to_owned(),
            role: "Operator".to_owned(),
        };
        let sent = site.fleet.send_pose(robot, (x, 0.0, 0.0), by);
        let sent = sent.unwrap();
        let over = |fleet: &FleetRuntime, robot| {
            let request = fleet.pose_request_of(robot).unwrap();
            request.id == sent && request.answered_ms.is_some()
        };
        assert!(site.until(Duration::from_secs(8), over).await);
        let request = site.fleet.pose_request_of(robot).unwrap().clone();
        (request, snapshot(&site.fleet, robot).localized)
    };
    let (wrong, localized) = sent(20.0).await;
    assert_eq!(wrong.state, PoseRequestState::Refused);
    let words = wrong.refused.text.as_deref();
    assert_eq!(words, Some("the robot does not recognize the place"));
    assert!(!localized);
    let (right, _) = sent(0.0).await;
    assert_eq!(right.state, PoseRequestState::Taken);

    let task = site.drive_to("B");
    site.arrives(task, (20.0, 0.0)).await;
    assert!(site.alarms().is_empty(), "{:?}", site.alarms());
}

/// A robot that leaves longer between two reports than the fleet waits before it takes one
/// for lost has an alarm that says so, and no work. A change of that threshold reaches it
/// while it stays connected, either way.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_change_of_the_offline_threshold_judges_how_rarely_a_connected_robot_reports() {
    let mut site = site("minimum_state_interval_s = 3.5\nstate_interval_s = 3.5");
    let rarely = |fleet: &FleetRuntime, robot: Uuid| {
        let robot = robot.to_string();
        let mut alarms = fleet.active_alarms();
        alarms.any(|a| a.source == robot && a.code.as_str() == "VDA5050_REPORTS_RARELY")
    };
    let up = |fleet: &FleetRuntime, robot| snapshot(fleet, robot).is_available();
    assert!(site.until(PATIENCE, up).await);
    assert!(
        !rarely(&site.fleet, site.robot),
        "often enough for ten seconds"
    );

    site.fleet.comms().apply_secs(3).unwrap();
    assert!(site.until(Duration::from_secs(8), rarely).await);
    let task = site.drive_to("B");
    let taken = |fleet: &FleetRuntime, _| fleet.robot_of_task(task).is_some();
    assert!(!site.until(Duration::from_secs(5), taken).await);

    site.fleet.comms().apply_secs(10).unwrap();
    let cleared = |fleet: &FleetRuntime, robot| !rarely(fleet, robot);
    assert!(site.until(Duration::from_secs(8), cleared).await);
    site.arrives(task, (20.0, 0.0)).await;
}

/// The standard lets a robot stay quiet for 30 s; the fleet's threshold here is 3.
/// Asked for its state in time, an idle robot never reads as lost.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_idle_robot_that_speaks_every_30_s_is_not_taken_for_lost() {
    let mut site = site("state_interval_s = 30.0");
    site.fleet.comms().apply_secs(3).unwrap();
    let up = site
        .until(PATIENCE, |fleet, robot| {
            snapshot(fleet, robot).is_available()
        })
        .await;
    assert!(up);
    let lost = site
        .until(Duration::from_secs(9), |fleet, robot| {
            snapshot(fleet, robot).silent
        })
        .await;
    assert!(!lost, "read as lost while it stood idle");
}

/// A robot that follows no curves is sent on none: with no other way, the work
/// waits and the robot stays where it is.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_robot_that_follows_no_curves_is_not_sent_on_one() {
    let mut site = site("trajectories = false");
    let straight = site.drive_to("B");
    site.arrives(straight, (20.0, 0.0)).await;
    site.drive_to("C");
    let went = site
        .until(Duration::from_secs(4), |fleet, robot| {
            snapshot(fleet, robot).current_task.is_some()
        })
        .await;
    assert!(!went, "sent toward C, which only a curve reaches");
}

/// A robot without the fleet's map is given no work, and an alarm names why.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_robot_without_the_fleets_map_is_given_no_work() {
    let mut site = site(&format!(
        "maps = [{{ id = \"{MAP}\", version = \"1\", enabled = false }}]"
    ));
    let task = site.drive_to("B");
    let robot = site.robot.to_string();
    let named = site
        .until(PATIENCE, |fleet, _| {
            fleet
                .active_alarms()
                .any(|a| a.source == robot && a.code.as_str() == "VDA5050_MAP_NOT_ENABLED")
        })
        .await;
    assert!(named, "{:?}", site.alarms());
    let went = site
        .until(Duration::from_secs(3), |fleet, robot| {
            snapshot(fleet, robot).current_task.is_some()
        })
        .await;
    assert!(!went, "given {task} all the same");
}

/// Stopped from the fleet on its way, the robot stands through the release and drives again
/// only after the resume. The fleet does all of it: nobody goes to the robot.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_robot_stopped_from_the_fleet_is_let_go_from_it() {
    let mut site = site("");
    site.drive_to("B");
    let drives = |fleet: &FleetRuntime, robot| snapshot(fleet, robot).x > 2.0;
    assert!(site.until(PATIENCE, drives).await);
    let person = || Person {
        sub: "u-1".to_owned(),
        role: "Administrator".to_owned(),
    };
    let latch = site.fleet.estop_latch();
    let scope = StopScope::Robot(site.robot);
    latch.stop(scope, LatchCause::RobotStoppedByPerson, person().into());
    let stands = |fleet: &FleetRuntime, robot| {
        let robot = snapshot(fleet, robot);
        robot.paused && robot.velocity.abs() < 1e-6 && robot.current_task.is_none()
    };
    assert!(site.until(PATIENCE, stands).await, "{:?}", site.alarms());
    let stood = snapshot(&site.fleet, site.robot).x;

    latch.release(None, person()).unwrap();
    let task = site.drive_to("B");
    let moved = move |fleet: &FleetRuntime, robot| (snapshot(fleet, robot).x - stood).abs() > 0.01;
    assert!(!site.until(Duration::from_secs(5), moved).await);
    let live = site.fleet.estop_live().expect("read").clone();
    assert_eq!(live.phase, EstopPhase::Released);
    assert_eq!(live.standing, []);

    latch.resume(person()).unwrap();
    site.arrives(task, (20.0, 0.0)).await;
    let over = |fleet: &FleetRuntime, _| {
        let live = fleet.estop_live().expect("read");
        live.phase == EstopPhase::None && live.standing.is_empty()
    };
    assert!(site.until(PATIENCE, over).await);
    assert!(site.alarms().is_empty(), "{:?}", site.alarms());
}
