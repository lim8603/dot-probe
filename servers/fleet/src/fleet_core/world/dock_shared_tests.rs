//! Two robots that keep each other from setting off, one of them on a link: on the link into a
//! dock while another is bound there too, and the same on a way driven both ways.

use super::super::tests::{
    announcing_drive, equipment_port, loader, node, pinned, tick, two_way, with_serial,
};
use super::super::{
    DRIVE_STALLED_CODE, FleetCore, OrderState, ProtocolExecutor, RobotInput, RobotTaskEvent, Uuid,
    WorldContext,
};
use crate::node_pairs::Footprint;
use probe_fleet_interface::{CANCELLED, Interrupt, ReleaseHeld, RobotRunState, capability};
use probe_host_interface::{HostOrder, HostOrderStep, HostStepKind, HostSystem, OrderIntent};
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::{LinkDrive, RouteGraph, RouteNode, node_constraint};

/// Between `B` (20) and `D` (24), clear of a robot at `B`.
const PART_WAY: f64 = 22.0;
/// The body of either robot.
const BODY: Footprint = Footprint {
    length_m: 1.2,
    width_m: 0.8,
    field_side_margin_m: 0.2,
    field_front_margin_m: 0.3,
};
/// How far a robot drives in a tick, m.
const STEP_M: f64 = 0.2;
/// How many ticks both orders may take; far past what they need.
const PATIENCE: usize = 3_000;

/// Where the nodes lie: a line to the dock `D` by its entry node `B`, and `S` aside from it.
const NODES: [(&str, (f64, f64)); 5] = [
    ("A", (0.0, 0.0)),
    ("M", (10.0, 0.0)),
    ("S", (10.0, 6.0)),
    ("B", (20.0, 0.0)),
    ("D", (24.0, 0.0)),
];

fn place(id: &str) -> (f64, f64) {
    let at = NODES.iter().find(|(node, _)| *node == id);
    at.expect("a node").1
}

/// The floor, with `D` a dock, or a plain node the way goes on to.
fn core(dock: bool) -> FleetCore {
    let precise = |orientation| LinkDrive {
        orientation,
        precise: true,
        ..LinkDrive::default()
    };
    let mut links = [
        two_way("AM", "A", "M"),
        two_way("MS", "M", "S"),
        two_way("MB", "M", "B"),
        two_way("BD", "B", "D"),
    ]
    .concat();
    for link in &mut links {
        match (link.from.as_str(), link.to.as_str()) {
            ("B", "D") if dock => link.drive = Some(precise(0.0)),
            ("D", "B") if dock => link.drive = Some(precise(-std::f64::consts::PI)),
            _ => {}
        }
    }
    let nodes = NODES
        .iter()
        .map(|(id, (x, y))| RouteNode {
            constraints: match *id {
                "D" if dock => [node_constraint::DOCK, node_constraint::NO_ROTATION]
                    .map(str::to_owned)
                    .into(),
                _ => Vec::new(),
            },
            ..node(id, *x, *y)
        })
        .collect();
    let graph = RouteGraph::from_nodes_and_links(nodes, &links);
    let mut port = equipment_port(ProtocolExecutor::Robot);
    port.node_id = "D".to_owned();
    let mut core = FleetCore::new(
        Box::new(GreedyScheduler::new()),
        Box::new(AstarRouter::new(graph.clone())),
        Box::new(BasicTrafficManager::new()),
    );
    let world = WorldContext::with_ports(graph, Vec::new(), &[port]);
    core.install_world(world.with_protocols(vec![pinned("p-1")]));
    core
}

/// A task under way: its route, the index of the node it drives to next and of the last it is
/// let drive to, and whether it is the work in the dock and has done it.
struct Under {
    task: Uuid,
    attempt: u32,
    route: Vec<String>,
    next: usize,
    until: usize,
    in_dock: bool,
    worked: bool,
}

/// A robot that drives by its releases, stops at the entry node before work in the dock, and
/// comes back out there from it, as ours do.
struct Robot {
    input: RobotInput,
    /// `D` is a dock.
    dock: bool,
    under: Option<Under>,
    events: Vec<RobotTaskEvent>,
}

impl Robot {
    fn new(serial: &str, id: u128, x: f64, dock: bool) -> Self {
        let mut input = announcing_drive(loader(Uuid::from_u128(id), x), false);
        input.capabilities.add(capability::PIO_RF);
        let announce = input.handover.announce.as_mut().expect("announced");
        let has = [
            capability::NAVIGATION,
            capability::LOAD_HANDLING,
            capability::PIO_RF,
        ];
        announce.capabilities = has.map(str::to_owned).into();
        announce.drive.as_mut().expect("its drive").joins_links = true;
        input.reported_load = Some(false);
        input.footprint = Some(BODY);
        Self {
            input: with_serial(input, serial),
            dock,
            under: None,
            events: Vec::new(),
        }
    }

    fn report(&mut self) -> RobotInput {
        let mut said = self.input.clone();
        said.task_events = std::mem::take(&mut self.events);
        said.available = self.under.is_none();
        said.run_state = RobotRunState::Idle;
        if let Some(under) = &self.under {
            said.run_state = RobotRunState::Navigating;
            said.reported_executing = Some(under.task);
            said.reported_task = Some(under.task);
            said.route_next = Some(under.next);
            let until = u32::try_from(under.until).expect("a short route");
            said.release = Some(ReleaseHeld::dispatched(until));
        }
        said
    }

    fn end(&mut self, done: bool) {
        let under = self.under.take().expect("a task under way");
        let (robot_id, task_id) = (self.input.robot_id, under.task);
        self.events.push(if done {
            RobotTaskEvent::TaskCompleted { robot_id, task_id }
        } else {
            RobotTaskEvent::TaskFailed {
                door: None,
                robot_id,
                task_id,
                error: CANCELLED.to_owned(),
                handshake: None,
                attempt: under.attempt,
            }
        });
    }

    /// Drives a step toward `to`; whether it stands there now.
    fn drive_to(&mut self, to: &str) -> bool {
        let ((x, y), to) = (self.input.position, place(to));
        let (dx, dy) = (to.0 - x, to.1 - y);
        let far = dx.hypot(dy);
        if far <= STEP_M {
            self.input.position = to;
            return true;
        }
        self.input.position = (x + dx / far * STEP_M, y + dy / far * STEP_M);
        false
    }

    fn step(&mut self) {
        let Some(under) = &self.under else { return };
        if under.worked {
            if self.drive_to("B") {
                self.end(true);
            }
            return;
        }
        let into = self.dock && under.route.last().is_some_and(|last| last == "D");
        let ends = under.route.len() - usize::from(into && !under.in_dock);
        if under.next >= ends {
            self.end(true);
            return;
        }
        let (next, to) = (under.next, under.route[under.next].clone());
        // The handshake holds the robot at the entry node until it may drive all the way in.
        if next > under.until || !self.drive_to(&to) {
            return;
        }
        let under = self.under.as_mut().expect("a task under way");
        under.next += 1;
        if under.in_dock && under.next == under.route.len() {
            under.worked = true;
            self.input.reported_load = Some(true);
        }
    }
}

/// How two robots with work in the dock got on.
#[derive(Debug)]
enum Went {
    /// Both did it.
    Done,
    /// They wait for each other under the stall alarm, which names both.
    Told,
}

/// Runs two robots with an order each, one on the link between `B` and `D` at `within_at`
/// and the other at `other_at`, until both are done or an alarm says that they wait for each other. Fails where
/// neither comes about. With a `dock` both pick in it and take the payload to a place of their
/// own; without, the one on the link faces `B` and goes by it, and the other goes to `D`.
fn both_go_to_work(dock: bool, within_at: f64, other_at: f64, other_first: bool) -> Went {
    let mut core = core(dock);
    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host.clone()));
    let other_to = if dock { "S" } else { "D" };
    let mut orders = [("O-WITHIN", "WITHIN", "A"), ("O-OTHER", "OTHER", other_to)];
    if other_first {
        orders.reverse();
    }
    for (id, robot, to) in orders {
        let intent = OrderIntent::Move {
            destination: to.to_owned(),
            robot: Some(robot.to_owned()),
        };
        let mut order = HostOrder::from_intent(id, intent);
        if dock {
            order.steps = vec![
                HostOrderStep::new(HostStepKind::Pick, "P-RACK"),
                HostOrderStep::new(HostStepKind::Drop, to),
            ];
        }
        host.submit(order);
    }
    let mut robots = [
        Robot::new("WITHIN", 1, within_at, dock),
        Robot::new("OTHER", 2, other_at, dock),
    ];
    if !dock {
        robots[0].input.theta = std::f64::consts::PI;
    }
    // On the line to the dock they stand one behind the other.
    let touching = BODY.length_m.min((within_at - other_at).abs() - 0.01);
    let mut log = Vec::new();
    for at in 0..PATIENCE {
        let said: Vec<RobotInput> = robots.iter_mut().map(Robot::report).collect();
        let decision = tick(&mut core, &said);
        for sent in decision.dispatches {
            core.confirm_dispatch(sent.task_uuid, sent.robot_id);
            let mut to = robots.iter_mut();
            let robot = to.find(|r| r.input.robot_id == sent.robot_id);
            let robot = robot.expect("a robot");
            let spec = sent.spec;
            let serial = robot.input.serial_number.clone();
            log.push(format!(
                "{at}: {serial:?} at {:?} {} {:?} until {:?}",
                robot.input.position, spec.task_type, spec.route, spec.released_until
            ));
            robot.under = Some(Under {
                task: spec.task_id,
                attempt: spec.attempt,
                next: usize::from(spec.starts_on_link),
                until: spec.released_until.map_or(usize::MAX, |n| n as usize),
                in_dock: spec.task_type == "pick",
                route: spec.route,
                worked: false,
            });
            if spec.task_type == "drop" {
                robot.input.reported_load = Some(false);
            }
        }
        for asked in decision.interrupts {
            let mut to = robots.iter_mut();
            let robot = to.find(|r| r.input.robot_id == asked.robot_id);
            let robot = robot.expect("a robot");
            log.push(format!("{at}: {:?}", asked.interrupt));
            let Some(under) = robot.under.as_mut() else {
                continue;
            };
            match asked.interrupt {
                Interrupt::Release { released_until, .. } => {
                    under.until = under.until.max(released_until as usize);
                }
                Interrupt::CancelTask { task_id } if task_id == under.task => robot.end(false),
                _ => {}
            }
        }
        robots.iter_mut().for_each(Robot::step);
        let [a, b] = robots.each_ref().map(|r| r.input.position);
        let apart = (a.0 - b.0).hypot(a.1 - b.1);
        assert!(
            apart > touching,
            "they meet at {a:?} {b:?}\n{}",
            log.join("\n")
        );
        let done = |id: &str| {
            let mut orders = core.orders().iter();
            orders.any(|o| o.external_id() == id && o.order().state() == OrderState::Completed)
        };
        if done("O-WITHIN") && done("O-OTHER") {
            return Went::Done;
        }
        let mut alarms = core.active_alarms();
        if alarms.any(|a| {
            a.code.as_str() == DRIVE_STALLED_CODE
                && a.params.get("ring").map(String::as_str) == Some("OTHER, WITHIN")
        }) {
            return Went::Told;
        }
    }
    let at = robots.each_ref().map(|r| r.input.position);
    panic!("they stand at {at:?} unsaid\n{}", log.join("\n"));
}

/// The other one is kept off the entry node while the robot in the dock is still to come out
/// by it, and both do their work, whichever order came first.
#[test]
fn a_robot_bound_for_the_dock_waits_off_its_entry_node_for_one_in_it() {
    for other_first in [false, true] {
        let went = both_go_to_work(true, PART_WAY, 10.0, other_first);
        assert!(matches!(went, Went::Done), "{other_first}: {went:?}");
    }
}

/// With the other one at the entry node, where people or a power cut may leave it, or first to
/// drive there, it gives way to the one in the dock and both do their work: that one stands on
/// its link with no route, and is no reason to stay on the way that leads away from it.
#[test]
fn a_robot_at_the_entry_node_gives_way_to_one_in_the_dock() {
    for (other_at, other_first) in [(20.0, false), (20.0, true), (15.0, true)] {
        let went = both_go_to_work(true, PART_WAY, other_at, other_first);
        assert!(
            matches!(went, Went::Done),
            "{other_at} {other_first}: {went:?}"
        );
    }
}

/// So it does on any way driven both ways: at the node the one on the link has to come by.
#[test]
fn a_robot_at_a_node_gives_way_to_one_on_a_link_to_it() {
    for other_first in [false, true] {
        let went = both_go_to_work(false, PART_WAY, 20.0, other_first);
        assert!(matches!(went, Went::Done), "{other_first}: {went:?}");
    }
}

/// With the other one left on the only link to the entry node, neither can get out of the
/// other's way without turning on a link. They do not stand unsaid: the stall alarm names both.
#[test]
fn robots_on_both_links_of_the_entry_node_do_not_stand_unsaid() {
    both_go_to_work(true, PART_WAY, 15.0, false);
}

/// One whose body the other touches where it stands is not sent off past it, whatever leads
/// away: the bodies are judged as for any drive, and the stall alarm calls a person.
#[test]
fn a_robot_that_touches_the_one_on_the_link_does_not_leave() {
    for other_first in [false, true] {
        let went = both_go_to_work(false, 20.9, 20.0, other_first);
        assert!(matches!(went, Went::Told), "{other_first}: {went:?}");
    }
}
