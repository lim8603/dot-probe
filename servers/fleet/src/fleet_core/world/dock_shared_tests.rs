//! Two robots that keep each other from setting off, one of them on a link: on the link into a
//! dock while another is bound there too, and the same on a way driven both ways.

use super::super::tests::{
    announcing_drive, equipment_port, loader, node, pinned, tick, two_way, with_serial,
};
use super::super::uncommanded::Stray;
use super::super::{
    BTreeMap, BTreeSet, DRIVE_STALLED_CODE, FleetCore, GiveWayTo, OrderState, ParkMove,
    ProtocolExecutor, RobotInput, RobotTaskEvent, RouteSent, UnheardWay, Uuid, WorldContext,
};
use crate::node_pairs::Footprint;
use crate::place_check::PlaceMotion;
use probe_fleet_interface::{CANCELLED, Interrupt, ReleaseHeld, RobotRunState, capability};
use probe_host_interface::{
    HostOrder, HostOrderStep, HostStepKind, HostSystem, OrderIntent, OrderPriority,
};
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

/// The nodes there may be between `M` and `B`, from `B` on.
const BETWEEN: [&str; 6] = ["N1", "N2", "N3", "N4", "N5", "N6"];

/// The floor: a line `A` - `M` - `B` - `D`, and `S` aside from `M`.
#[derive(Debug, Clone, Copy)]
struct Floor {
    /// `D` is a dock, with `B` its entry node, or a plain node the way goes on to.
    dock: bool,
    /// How many of [`BETWEEN`] lie on the way between `M` and `B`, 5 m apart.
    between: usize,
    /// They are wait nodes, and robots give way at no other place.
    waits: bool,
}

impl Floor {
    /// Where each node lies.
    fn nodes(self) -> Vec<(&'static str, (f64, f64))> {
        #[allow(clippy::cast_precision_loss, reason = "a handful of nodes")]
        let before_b = |n: usize| 20.0 - 5.0 * n as f64;
        let m = before_b((self.between + 1).max(2));
        let between = BETWEEN.iter().take(self.between).enumerate();
        [
            ("A", (m - 10.0, 0.0)),
            ("M", (m, 0.0)),
            ("S", (m, 6.0)),
            ("B", (20.0, 0.0)),
            ("D", (24.0, 0.0)),
        ]
        .into_iter()
        .chain(between.map(|(at, id)| (*id, (before_b(at + 1), 0.0))))
        .collect()
    }

    fn place(self, id: &str) -> (f64, f64) {
        let nodes = self.nodes();
        let at = nodes.iter().find(|(node, _)| *node == id);
        at.expect("a node").1
    }
}

fn core(floor: Floor) -> FleetCore {
    let dock = floor.dock;
    let precise = |orientation| LinkDrive {
        orientation,
        precise: true,
        ..LinkDrive::default()
    };
    let mut line = vec!["A", "M"];
    line.extend(BETWEEN[..floor.between].iter().rev());
    line.extend(["B", "D"]);
    let mut links = two_way("MS", "M", "S").to_vec();
    for ends in line.windows(2) {
        links.extend(two_way(&ends.concat(), ends[0], ends[1]));
    }
    for link in &mut links {
        match (link.from.as_str(), link.to.as_str()) {
            ("B", "D") if dock => link.drive = Some(precise(0.0)),
            ("D", "B") if dock => link.drive = Some(precise(-std::f64::consts::PI)),
            _ => {}
        }
    }
    let nodes = floor
        .nodes()
        .into_iter()
        .map(|(id, (x, y))| RouteNode {
            constraints: match id {
                "D" if dock => [node_constraint::DOCK, node_constraint::NO_ROTATION]
                    .map(str::to_owned)
                    .into(),
                _ => Vec::new(),
            },
            service_point: floor.waits && BETWEEN.contains(&id),
            ..node(id, x, y)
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
    floor: Floor,
    under: Option<Under>,
    events: Vec<RobotTaskEvent>,
}

impl Robot {
    fn new(serial: &str, id: u128, x: f64, floor: Floor) -> Self {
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
            floor,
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
        let ((x, y), to) = (self.input.position, self.floor.place(to));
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
        let into = self.floor.dock && under.route.last().is_some_and(|last| last == "D");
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

/// Orders both to work, each to where it goes: with a `dock` to pick in it first.
fn order_both(
    core: &mut FleetCore,
    dock: bool,
    (within_to, other_to): (&str, &str),
    other_first: bool,
) {
    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host.clone()));
    let mut orders = [
        ("O-WITHIN", "WITHIN", within_to),
        ("O-OTHER", "OTHER", other_to),
    ];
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
}

/// Has the fleet decide on what `robots` say and each robot do as it is told and drive a step.
/// What they are told goes to `log`, as of tick `at`.
fn run_tick(core: &mut FleetCore, robots: &mut [Robot], at: usize, log: &mut Vec<String>) {
    let said: Vec<RobotInput> = robots.iter_mut().map(Robot::report).collect();
    let decision = tick(core, &said);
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
}

/// Runs two robots with an order each, one on the link between `B` and `D` at `within_at`
/// and the other at `other_at`, until both are done or an alarm says that they wait for each other. Fails where
/// neither comes about. With a dock both pick in it and take the payload to a place of their
/// own; without, the one on the link faces `B`, and each drives straight there.
fn both_go_to_work(
    floor: Floor,
    (within_at, other_at): (f64, f64),
    (within_to, other_to): (&str, &str),
    other_first: bool,
) -> Went {
    let mut core = core(floor);
    if floor.waits {
        core.site.give_way_to = GiveWayTo::WaitNode;
    }
    let dock = floor.dock;
    order_both(&mut core, dock, (within_to, other_to), other_first);
    let mut robots = [
        Robot::new("WITHIN", 1, within_at, floor),
        Robot::new("OTHER", 2, other_at, floor),
    ];
    if !dock {
        robots[0].input.theta = std::f64::consts::PI;
    }
    // On the line to the dock they stand one behind the other.
    let touching = BODY.length_m.min((within_at - other_at).abs() - 0.01);
    let mut log = Vec::new();
    for at in 0..PATIENCE {
        run_tick(&mut core, &mut robots, at, &mut log);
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

/// The way to the dock with no node between `M` and its entry node.
const DOCK: Floor = Floor {
    dock: true,
    between: 0,
    waits: false,
};
/// The same way with no dock at its end.
const WAY: Floor = Floor {
    dock: false,
    between: 0,
    waits: false,
};
/// Where the two go, the one on the link first: with a dock, once each has picked in it.
const APART: (&str, &str) = ("A", "S");
/// Past each other.
const PAST: (&str, &str) = ("A", "D");
/// Away from each other.
const AWAY: (&str, &str) = ("D", "A");

/// The other one is kept off the entry node while the robot in the dock is still to come out
/// by it, and both do their work, whichever order came first.
#[test]
fn a_robot_bound_for_the_dock_waits_off_its_entry_node_for_one_in_it() {
    for other_first in [false, true] {
        let went = both_go_to_work(DOCK, (PART_WAY, 10.0), APART, other_first);
        assert!(matches!(went, Went::Done), "{other_first}: {went:?}");
    }
}

/// With the other one at the entry node, where people or a power cut may leave it, or first to
/// drive there, it gives way to the one in the dock and both do their work: that one stands on
/// its link with no route, and is no reason to stay on the way that leads away from it.
#[test]
fn a_robot_at_the_entry_node_gives_way_to_one_in_the_dock() {
    for (other_at, other_first) in [(20.0, false), (20.0, true), (15.0, true)] {
        let went = both_go_to_work(DOCK, (PART_WAY, other_at), APART, other_first);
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
        let went = both_go_to_work(WAY, (PART_WAY, 20.0), PAST, other_first);
        assert!(matches!(went, Went::Done), "{other_first}: {went:?}");
    }
}

/// It gives way clear of the whole way the one on the link stands in, however many nodes that
/// has: on one of them it would keep that way shut, and the two would wait for each other
/// again, back to back. On a way longer than it is let drive at a time the other one does not
/// set out against it meanwhile.
#[test]
fn a_robot_gives_way_clear_of_the_way_the_other_stands_in() {
    let mut stood = Vec::new();
    for between in [1, 3, 4, 6] {
        for (floor, to) in [(DOCK, APART), (WAY, PAST), (WAY, AWAY)] {
            for other_first in [false, true] {
                let floor = Floor { between, ..floor };
                let went = both_go_to_work(floor, (PART_WAY, 20.0), to, other_first);
                if !matches!(went, Went::Done) {
                    stood.push(format!("{floor:?} {to:?} {other_first}: {went:?}"));
                }
            }
        }
    }
    assert!(stood.is_empty(), "{stood:#?}");
}

/// With the other one left on the only link to the entry node, neither can get out of the
/// other's way without turning on a link. They do not stand unsaid: the stall alarm names both.
#[test]
fn robots_on_both_links_of_the_entry_node_do_not_stand_unsaid() {
    let went = both_go_to_work(DOCK, (PART_WAY, 15.0), APART, false);
    assert!(matches!(went, Went::Told), "{went:?}");
}

/// One whose body the other touches where it stands is not sent off past it, whatever leads
/// away: the bodies are judged as for any drive, and the stall alarm calls a person.
#[test]
fn a_robot_that_touches_the_one_on_the_link_does_not_leave() {
    for other_first in [false, true] {
        let went = both_go_to_work(WAY, (20.9, 20.0), PAST, other_first);
        assert!(matches!(went, Went::Told), "{other_first}: {went:?}");
    }
}

/// One that gives way to robot after robot, each come upon its way since the last, drives to and
/// fro and its order gets no nearer. The stall alarm calls a person once it has done so for the
/// danger limit, and names the robot it gave way to last.
#[test]
fn a_robot_that_gives_way_over_and_over_calls_a_person() {
    let mut core = core(WAY);
    core.set_drive_stall_danger_after_ms(20_000);
    let host = crate::host_queue::QueuedHost::new("order-sim", HostSystem::Simulator);
    core.set_host(Box::new(host.clone()));
    let order = |robot: &str, to: &str, priority: OrderPriority| {
        let intent = OrderIntent::Move {
            destination: to.to_owned(),
            robot: Some(robot.to_owned()),
        };
        let mut order = HostOrder::from_intent(format!("O-{robot}"), intent);
        order.priority = priority;
        host.submit(order);
    };
    order("OTHER", "D", OrderPriority::Normal);
    let mut robots = vec![Robot::new("OTHER", 1, 10.0, WAY)];
    let (mut met, mut log) = (0, Vec::new());
    for at in 0..PATIENCE {
        // It has got aside and is back at `M` as the one it made way for has gone and the next
        // comes on its way from `D`.
        let aside = robots[0].under.is_none() && robots[0].input.position == WAY.place("S");
        if aside || at == 0 {
            robots[0].input.position = WAY.place("M");
            robots.truncate(1);
            met += 1;
            let serial = format!("R{met}");
            order(&serial, "A", OrderPriority::High);
            let mut next = Robot::new(&serial, 1 + met, PART_WAY, WAY);
            next.input.theta = std::f64::consts::PI;
            robots.push(next);
        }
        run_tick(&mut core, &mut robots, at, &mut log);
        // While it stands and waits, the alarm says for what.
        let called = core.active_alarms().find(|a| {
            let variant = a.params.get("variant").map(String::as_str);
            a.code.as_str() == DRIVE_STALLED_CODE && variant == Some("no_nearer")
        });
        if let Some(alarm) = called {
            assert_eq!(alarm.source, Uuid::from_u128(1).to_string());
            assert_eq!(alarm.params["holders"], format!("R{met}"), "{log:#?}");
            assert_eq!(met, 4, "{log:#?}");
            return;
        }
    }
    panic!("no person is called, {met} came by\n{log:#?}");
}

/// The one that stands on a link, and the one that gives way.
const STANDS: Uuid = Uuid::from_u128(1);
const LEAVES: Uuid = Uuid::from_u128(2);

/// The robots, `STANDS` at `stands_at` and `LEAVES` at `leaves_at`, with `LEAVES` on its way
/// aside.
fn one_gives_way(floor: Floor, stands_at: f64, leaves_at: f64) -> (FleetCore, [RobotInput; 2]) {
    let mut core = core(floor);
    let aside = ParkMove {
        task: Uuid::new_v4(),
        node: "M".to_owned(),
        accepted: true,
        keeps_off_ends: false,
        aside: true,
    };
    core.wait_moves.insert(LEAVES, aside);
    let robots = [
        Robot::new("STANDS", STANDS.as_u128(), stands_at, floor).report(),
        Robot::new("LEAVES", LEAVES.as_u128(), leaves_at, floor).report(),
    ];
    (core, robots)
}

/// Whether node holds let `LEAVES` drive all of `way`; kept from it, it does not set out at all.
fn may_leave(core: &mut FleetCore, robots: &[RobotInput], way: &[&str]) -> bool {
    let way: Vec<String> = way.iter().map(|node| (*node).to_owned()).collect();
    let holds = core.holds_of_others(LEAVES, robots);
    let world = core.world.as_ref().expect("a world");
    let held = holds.first_held(&way, 0, way.len() - 1, LEAVES, world);
    if let Some(held) = &held {
        assert_eq!((held.index, &held.holders), (1, &vec![STANDS]), "{way:?}");
    }
    held.is_none()
}

/// A robot leaves past one on a link only while that one is heard to stand where it says, with
/// nothing it may still drive. Of any other the fleet does not know where it is, or where it
/// goes next, and the way they share stays shut.
#[test]
fn a_robot_leaves_past_one_on_a_link_only_while_that_one_surely_stands() {
    type Change = fn(&mut FleetCore, &mut RobotInput);
    let cases: [(&str, bool, Change); 11] = [
        ("stands", true, |_, _| {}),
        ("has a route", false, |core, _| {
            let route = ["D", "B"].map(str::to_owned).to_vec();
            core.routes.insert(STANDS, route);
        }),
        ("may be on a way it was let drive", false, |core, _| {
            let way = UnheardWay {
                task: Uuid::new_v4(),
                behind: None,
                route: vec!["D".to_owned()],
                until: 0,
                attempt: 0,
                sent: RouteSent::default(),
            };
            core.unheard_ways.insert(STANDS, way);
        }),
        ("drives a release of no route", false, |_, robot| {
            robot.reported_executing = Some(Uuid::new_v4());
            robot.route_next = Some(1);
            robot.release = Some(ReleaseHeld::dispatched(1));
        }),
        ("is silent", false, |_, robot| robot.silent = true),
        ("is not heard yet", false, |_, robot| {
            robot.heard = false;
            robot.last_place = Some(robot.position);
            robot.localized = false;
        }),
        (
            "is not heard yet, its place read back",
            false,
            |_, robot| {
                robot.heard = false;
            },
        ),
        ("lost its place", false, |_, robot| {
            robot.last_place = Some(robot.position);
            robot.localized = false;
        }),
        ("is not believed", false, |_, robot| {
            robot.placing.unsure = Some((PART_WAY + 0.5, 0.0));
        }),
        ("moves", false, |_, robot| robot.drive.speed = 0.5),
        ("was found moving with no order", false, |core, robot| {
            core.restore_stray(STANDS, Stray::kept("no_task", None, BTreeMap::new()));
            robot.placing.motion = PlaceMotion::MovesUnsaid;
        }),
    ];
    for (what, leaves, change) in cases {
        let (mut core, mut robots) = one_gives_way(WAY, PART_WAY, 20.0);
        change(&mut core, &mut robots[0]);
        let left = may_leave(&mut core, &robots, &["B", "M"]);
        assert_eq!(left, leaves, "{what}");
    }
}

/// It leaves only away from the one on the link: a way toward that one, to a node short of it,
/// is one it would be shut in on, and one that comes back to it frees nothing. One that does
/// not give way does not leave at all.
#[test]
fn a_robot_that_gives_way_leaves_only_away_from_the_one_on_the_link() {
    let floor = Floor { between: 4, ..WAY };
    // Between `N3` (5) and `N2` (10).
    let stands_at = 7.5;
    for (from, way, leaves) in [
        (20.0, &["B", "N1"][..], false),
        (15.0, &["N1", "N2"], false),
        (15.0, &["N1", "B"], true),
        (10.0, &["N2", "N1", "B", "D"], true),
        (10.0, &["N2", "N1", "N2"], false),
        (0.0, &["N4", "M"], true),
        (0.0, &["N4", "N3"], false),
        (-5.0, &["M", "N4"], false),
    ] {
        let (mut core, robots) = one_gives_way(floor, stands_at, from);
        assert_eq!(may_leave(&mut core, &robots, way), leaves, "{way:?}");
        core.wait_moves.clear();
        assert!(!may_leave(&mut core, &robots, way), "{way:?} on its way");
    }
}

/// No place to give way at lies inside a way a robot stands in on a link with no route, be it
/// one of those it gives way to or not, heard or not: it would be shut in there with it.
#[test]
fn no_place_to_give_way_at_lies_in_a_way_a_robot_stands_in() {
    let floor = Floor { between: 4, ..WAY };
    for (heard, in_ring) in [(true, false), (true, true), (false, false)] {
        let (mut core, mut robots) = one_gives_way(floor, 7.5, 15.0);
        core.wait_moves.clear();
        robots[0].silent = !heard;
        let ring = if in_ring {
            vec![STANDS, LEAVES]
        } else {
            vec![LEAVES]
        };
        let off = BTreeSet::new();
        let to = core.give_way_place(&robots[1], &robots, &ring, &off);
        let to = to.map(|(node, _)| node);
        assert_eq!(to.as_deref(), Some("D"), "{heard} {in_ring}");
    }
}

/// With nowhere else to give way at than inside the way the other stands in, neither moves, and
/// they do not stand unsaid.
#[test]
fn robots_with_no_place_but_in_their_way_do_not_stand_unsaid() {
    let floor = Floor {
        between: 1,
        waits: true,
        ..DOCK
    };
    let went = both_go_to_work(floor, (PART_WAY, 20.0), APART, false);
    assert!(matches!(went, Went::Told), "{went:?}");
}
