//! A fast traffic bench: robots that drive by releases, stepped tick by tick
//! through the fleet's own traffic step on a small graph.
//!
//! Each scene is one case of the traffic case catalogue, named by its code. A
//! robot is let go by the releases the traffic step sends; it drives half a
//! link a tick up to the end of its release, reports its task done at the end
//! of its route, and stands there until its next leg. Paused, it holds still
//! until resumed. A bodied scene's robots report their bodies and speeds, for
//! the drive shadow to judge them. A rolling scene's robots drive at speeds
//! instead of half a link a tick (see [`speed`]). A scene runs twice, the
//! robots handed to the traffic step in one order and then in the other, as the
//! step judges them in the order it gets them. A run ends when every robot has
//! driven every leg, when two robots meet (on one node, head-on on one link, or
//! inside one traffic zone), or when nobody has moved for [`PATIENCE`] ticks
//! with no leg still to start.
//!
//! A traffic step run leaves out what happens outside the traffic step: no
//! order, dispatch or push. A robot's legs are given, and a robot with no leg
//! under way stands still.
//!
//! A whole-tick run ([`Scene::run_whole`]) runs the fleet's whole tick
//! instead: orders come in at their ticks, the fleet dispatches them, moves
//! idle robots out of the way and sends robots to wait nodes as it will, and
//! each robot drives what it is dispatched, reporting its work done, or let
//! go once cancelled, on its next tick as a robot does.

use std::collections::{BTreeMap, HashMap, VecDeque};

use probe_fleet_interface::{CANCELLED, TaskSpec};
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::{Polygon, RouteLink};

use super::tests::{handed_over, input, link, nav_mission_to, node, square_zone, two_way};
use super::tests::{named_off, off_at};
use super::*;
use crate::site_policy::SpeedCapMode;
use speed::Rolling;

mod let_on_beside;
mod seed;
mod shut_links;
mod speed;
mod two_ways;

/// Ticks with nobody moving after which a run counts as stuck.
const PATIENCE: u32 = 40;
/// Ticks after which a run is cut off, stuck or not.
const LIMIT: u32 = 2_000;
/// The distance between neighbouring scene nodes (m), far past a node's
/// arrival radius, so a robot halfway along a link stands at no node.
const STEP: f64 = 4.0;

/// A place on a scene's grid, `STEP` apart.
fn at(id: &str, x: f64, y: f64) -> RouteNode {
    node(id, x * STEP, y * STEP)
}

/// A leg of a robot's work: the tick it may start from and the route it drives.
type Leg = (u32, Vec<String>);

/// A leg under way: its task and try, its route, the index of the route node
/// last reached, whether the robot is on the link past it, the index it is let
/// drive up to, and whether the fleet cancelled it.
#[derive(Debug)]
struct Drive {
    task: Uuid,
    attempt: u32,
    route: Vec<String>,
    at: usize,
    moving: bool,
    released: usize,
    cancelled: bool,
}

/// A robot of a scene and the legs it has still to drive.
#[derive(Debug)]
struct Bot {
    name: &'static str,
    id: Uuid,
    /// The node it stands at, or last left.
    at: String,
    legs: VecDeque<Leg>,
    drive: Option<Drive>,
    /// How its work ended since it last reported.
    events: Vec<RobotTaskEvent>,
    /// The tick it comes in at, as a robot that connects late: a whole-tick
    /// run neither hears from it nor counts it before.
    from: u32,
    /// Whether the fleet paused it: it holds still where it is until resumed.
    paused: bool,
    /// The ticks it stands faulted, from the first to short of the second: it
    /// holds still where it is and ends nothing.
    faulted: Option<(Down, (u32, u32))>,
    /// What it stands on now, if it stands faulted.
    down: Option<Down>,
    /// Whether it reports a body and the speed it drives at, for the drive
    /// shadow to judge.
    bodied: bool,
    /// How it drives at speeds, for a rolling scene's robot.
    rolling: Option<Rolling>,
    /// The model it is of, where the scene says.
    model: Option<&'static str>,
}

/// The body each robot of a bodied scene reports, as the shadow's own tests
/// give one.
const BODY: crate::node_pairs::Footprint = crate::node_pairs::Footprint {
    length_m: 1.2,
    width_m: 0.8,
    field_side_margin_m: 0.2,
    field_front_margin_m: 0.3,
};
/// The speed (m/s) a robot of a bodied scene reports while it drives on.
const DRIVE_SPEED: f64 = 1.0;

/// Where a robot is: at a node, or on the link from one node to another.
#[derive(Debug, PartialEq, Eq)]
enum Place<'a> {
    Node(&'a str),
    Link(&'a str, &'a str),
}

impl Bot {
    fn place(&self) -> Place<'_> {
        match &self.drive {
            Some(drive) if drive.moving => {
                Place::Link(&drive.route[drive.at], &drive.route[drive.at + 1])
            }
            _ => Place::Node(&self.at),
        }
    }

    /// Its point on the grid: the node it stands at, or on its link, halfway
    /// along it for a robot that does not roll.
    fn position(&self, places: &HashMap<String, (f64, f64)>) -> (f64, f64) {
        match self.place() {
            Place::Link(from, to) => {
                let (a, b) = (places[from], places[to]);
                let share = self.rolling.as_ref().map_or(0.5, |rolling| {
                    rolling.share_of(speed::distance(places, from, to))
                });
                (
                    (b.0 - a.0).mul_add(share, a.0),
                    (b.1 - a.1).mul_add(share, a.1),
                )
            }
            Place::Node(at) => places[at],
        }
    }

    fn finished(&self) -> bool {
        self.drive.is_none() && self.legs.is_empty()
    }

    /// Takes up its next leg once its tick has come, as a dispatch would: the
    /// fleet holds the route and has let none of it go yet.
    fn start(
        &mut self,
        core: &mut FleetCore,
        places: &HashMap<String, (f64, f64)>,
        tick: u32,
    ) -> bool {
        if self.drive.is_some() || self.legs.front().is_none_or(|(from, _)| *from > tick) {
            return false;
        }
        let (_, route) = self.legs.pop_front().expect("a leg");
        assert_eq!(
            route[0], self.at,
            "{} starts a leg where it stands",
            self.name
        );
        let task = Uuid::new_v4();
        core.take_route(self.id, task, route.clone(), places[&self.at]);
        core.releases.insert(
            self.id,
            RouteRelease {
                task,
                attempt: 1,
                until: 0,
                revision: 0,
                floor: 0,
                doors: Vec::new(),
                short_since: None,
                route_hash: String::new(),
            },
        );
        self.drive = Some(Drive {
            task,
            attempt: 1,
            route,
            at: 0,
            moving: false,
            released: 0,
            cancelled: false,
        });
        true
    }

    /// Takes up work the fleet dispatched to it, standing at a node with none
    /// under way: let go at first as far as the dispatch says, all of it for a
    /// dispatch that does not say. Work at the node it stands on is done at
    /// once.
    fn take(&mut self, spec: &TaskSpec) {
        assert!(
            self.drive.is_none(),
            "{} is dispatched {} while it drives",
            self.name,
            spec.task_id
        );
        let route = if spec.route.is_empty() {
            vec![self.at.clone()]
        } else {
            spec.route.clone()
        };
        assert_eq!(
            route[0], self.at,
            "{} is dispatched a route from where it stands",
            self.name
        );
        let last = route.len() - 1;
        self.drive = Some(Drive {
            task: spec.task_id,
            attempt: spec.attempt,
            route,
            at: 0,
            moving: false,
            released: spec.released_until.map_or(last, |until| until as usize),
            cancelled: false,
        });
        if last == 0 {
            self.end(true);
        }
    }

    /// The fleet cancels `task`: the robot stops at the next node it comes to
    /// and lets the work go there.
    fn cancel(&mut self, task: Uuid) {
        if let Some(drive) = self.drive.as_mut().filter(|drive| drive.task == task) {
            drive.cancelled = true;
        }
    }

    /// Ends the work under way, done or let go, to be reported next tick.
    fn end(&mut self, done: bool) {
        let Some(drive) = self.drive.take() else {
            return;
        };
        if let Some(rolling) = self.rolling.as_mut() {
            rolling.end_leg();
        }
        self.events.push(if done {
            RobotTaskEvent::TaskCompleted {
                robot_id: self.id,
                task_id: drive.task,
            }
        } else {
            RobotTaskEvent::TaskFailed {
                door: None,
                robot_id: self.id,
                task_id: drive.task,
                error: CANCELLED.to_owned(),
                handshake: None,
                attempt: drive.attempt,
            }
        });
    }

    /// What the robot reports this tick: a robot under way drives by
    /// releases and says how far it is; one with no leg under way is idle.
    fn report(&self, places: &HashMap<String, (f64, f64)>) -> RobotInput {
        let (x, y) = self.position(places);
        let mut robot = match &self.drive {
            None => input(self.id, x, y, true),
            Some(drive) => {
                let mut robot = handed_over(input(self.id, x, y, false), CONTRACT_VERSION, &[]);
                robot.route_next = Some(drive.at + 1);
                robot.reported_executing = Some(drive.task);
                robot.release = Some(ReleaseHeld::dispatched(
                    u32::try_from(drive.released).unwrap_or(u32::MAX),
                ));
                robot
            }
        };
        robot.paused = self.paused;
        robot.model_id = self.model.map(str::to_owned);
        match self.down {
            Some(Down::Field) => robot.field_violation = true,
            Some(Down::Fault) => {
                robot.reported_fault = RobotFaultState::Fault;
                robot.available = false;
            }
            None => {}
        }
        if let Some(rolling) = &self.rolling {
            rolling.report(&mut robot);
        } else if self.bodied {
            robot.footprint = Some(BODY);
            if self.drives_on() {
                robot.drive.speed = DRIVE_SPEED;
            }
        }
        robot
    }

    /// Whether it drives on this tick, unpaused: on a link, or at a node with
    /// its release reaching past it.
    fn drives_on(&self) -> bool {
        !self.paused
            && self.drive.as_ref().is_some_and(|drive| {
                drive.moving || (drive.released > drive.at && drive.at + 1 < drive.route.len())
            })
    }

    /// Hears a pause, a resume or a speed cap the fleet sent it.
    fn hear(&mut self, interrupt: &Interrupt) {
        match interrupt {
            Interrupt::Pause => self.paused = true,
            Interrupt::Resume => self.paused = false,
            Interrupt::SpeedCap {
                task_id,
                attempt,
                revision,
                speed_cap_mmps,
            } => {
                let mine = self
                    .drive
                    .as_ref()
                    .is_some_and(|drive| drive.task == *task_id && drive.attempt == *attempt);
                if let Some(rolling) = self.rolling.as_mut().filter(|_| mine) {
                    rolling.take_cap(*revision, *speed_cap_mmps);
                }
            }
            _ => {}
        }
    }

    /// What the robot reports in a whole-tick run: as [`Self::report`], an
    /// idle robot too speaking the contract of a robot that drives by
    /// releases, with the task it holds and how its work ended since.
    fn report_whole(&mut self, places: &HashMap<String, (f64, f64)>) -> RobotInput {
        let mut robot = self.report(places);
        if self.drive.is_none() {
            robot = handed_over(robot, CONTRACT_VERSION, &[]);
        }
        robot.reported_task = self.drive.as_ref().map(|drive| drive.task);
        robot.run_state = if self.drive.is_some() {
            RobotRunState::Navigating
        } else {
            RobotRunState::Idle
        };
        robot.task_events = std::mem::take(&mut self.events);
        robot
    }

    fn let_go(&mut self, until: usize) {
        if let Some(drive) = self.drive.as_mut() {
            drive.released = drive.released.max(until);
        }
    }

    /// Drives half a link: onto the link past the node it stands at where its
    /// release reaches further, or on to the node at the link's end. Arrived at
    /// the end of its route, its work is done; cancelled, it lets the work go
    /// at the node it stands at or comes to. Paused, it holds still where it
    /// is; faulted, it does nothing. A rolling robot drives by its speed instead.
    fn drive_on(&mut self, places: &HashMap<String, (f64, f64)>) -> bool {
        if self.down.is_some() {
            return false;
        }
        if self.rolling.is_some() {
            return self.roll_on(places);
        }
        let paused = self.paused;
        let Some(drive) = self.drive.as_mut() else {
            return false;
        };
        if !drive.moving {
            if drive.cancelled {
                self.end(false);
                return false;
            }
            drive.moving = !paused && drive.released > drive.at && drive.at + 1 < drive.route.len();
            return drive.moving;
        }
        if paused {
            return false;
        }
        drive.at += 1;
        drive.moving = false;
        self.at.clone_from(&drive.route[drive.at]);
        if drive.cancelled {
            self.end(false);
        } else if drive.at + 1 == drive.route.len() {
            self.end(true);
        }
        true
    }
}

/// A robot's legs as a scene gives them: each start tick with its route.
type Plan = Vec<(u32, Vec<&'static str>)>;

/// What a robot that stands where it is stands on.
#[derive(Debug, Clone, Copy)]
enum Down {
    Fault,
    /// Something in its protective field.
    Field,
}

/// A scene: a route graph, its zones, its robots, and the orders a whole-tick
/// run takes in.
struct Scene {
    graph: RouteGraph,
    zones: Vec<Zone>,
    robots: Vec<(&'static str, Plan)>,
    /// Each order's name, the tick it comes in at, and the node it drives to.
    orders: Vec<(&'static str, u32, &'static str)>,
    /// The robots that come in late, each with its tick.
    late: Vec<(&'static str, u32)>,
    /// Where the site sends a robot done with its work.
    work_done: WorkDone,
    /// How long (ms) a robot waits for one standing in its way with no way on
    /// before it is sent round.
    reroute_after_ms: u64,
    /// The robots already sent along a route when a whole-tick run starts,
    /// each with its route.
    sent: Vec<(&'static str, Vec<&'static str>)>,
    /// Those of [`Self::sent`] on a move to a wait node, not work.
    to_wait: Vec<&'static str>,
    /// Those of [`Self::sent`] on their way to a charger, not work.
    to_charge: Vec<&'static str>,
    /// The cancels that do not reach their robot, each by the robot and which of those the
    /// fleet sends it, from 1.
    unheard: Vec<(&'static str, u32)>,
    /// The robots that stand faulted, each from one tick to short of another.
    faulted: Vec<(&'static str, (u32, u32))>,
    /// What those stand on.
    down_on: Down,
    /// The robots the fleet remembers carrying a payload.
    laden: Vec<&'static str>,
    /// Whether a laden robot gives way.
    laden_yield: LadenYield,
    /// Where a robot giving way or moved aside may go.
    give_way_to: GiveWayTo,
    /// Whether the robots report bodies and speeds (see [`Self::bodied`]).
    bodied: bool,
    /// Whether the robots drive at speeds (see [`Self::rolling`]).
    rolling: bool,
    /// The top speeds (m/s) of the rolling robots whose top is not
    /// [`DRIVE_SPEED`].
    tops: Vec<(&'static str, f64)>,
    /// Whether the site caps the speeds of robots held short.
    speed_cap: SpeedCapMode,
    /// The robots whose model the fleet knows, each with it.
    models: Vec<(&'static str, &'static str)>,
    /// The robots that stand at no node, each with where (m).
    off_nodes: Vec<(&'static str, (f64, f64))>,
    /// The nodes with a port, which work there names in place of the node.
    ports: Vec<&'static str>,
}

/// The port at `node`.
fn port_at(node: &str) -> probe_world::Port {
    probe_world::Port {
        enabled: true,
        id: format!("port {node}"),
        label: None,
        node_id: node.to_owned(),
        level: None,
        direction: probe_world::PortDirection::default(),
        equip_id: None,
        direct_comm: None,
        comm_id: None,
        workspace: None,
        contact_offset: None,
        senses_payload: false,
    }
}

impl Scene {
    fn new(nodes: Vec<RouteNode>, links: &[RouteLink], zones: Vec<Zone>) -> Self {
        Self {
            graph: RouteGraph::from_nodes_and_links(nodes, links),
            zones,
            robots: Vec::new(),
            orders: Vec::new(),
            late: Vec::new(),
            work_done: WorkDone::WaitNode,
            reroute_after_ms: 0,
            sent: Vec::new(),
            to_wait: Vec::new(),
            to_charge: Vec::new(),
            unheard: Vec::new(),
            ports: Vec::new(),
            faulted: Vec::new(),
            down_on: Down::Fault,
            laden: Vec::new(),
            laden_yield: LadenYield::GivesWay,
            give_way_to: GiveWayTo::FreeNode,
            bodied: false,
            rolling: false,
            tops: Vec::new(),
            speed_cap: SpeedCapMode::Off,
            models: Vec::new(),
            off_nodes: Vec::new(),
        }
    }

    /// A robot of the model `model`, which the wait nodes it may use go by.
    fn of_model(mut self, name: &'static str, model: &'static str) -> Self {
        self.models.push((name, model));
        self
    }

    /// A scene whose robots report their bodies and drive at speeds they build
    /// up and shed, taking the fleet's speed caps.
    fn rolling(mut self) -> Self {
        self.rolling = true;
        self
    }

    /// A rolling robot whose top speed is `mps`.
    fn top(mut self, name: &'static str, mps: f64) -> Self {
        self.tops.push((name, mps));
        self
    }

    /// A scene whose robots report their bodies and the speed they drive at,
    /// so the drive shadow sees them: without, it judges no robot.
    fn bodied(mut self) -> Self {
        self.bodied = true;
        self
    }

    /// A robot already sent along `route` when a whole-tick run starts, as two
    /// robots given work in one tick may be: it stands at the route's first
    /// node with the work under way and none of the route let go yet. Whole-tick
    /// runs only.
    fn sent(mut self, name: &'static str, route: &[&'static str]) -> Self {
        self.robots.push((name, vec![(LIMIT, vec![route[0]])]));
        self.sent.push((name, route.to_vec()));
        self
    }

    /// The scene with a port at `node`: work sent there is sent to the port.
    fn with_port_at(mut self, node: &'static str) -> Self {
        self.ports.push(node);
        self
    }

    /// [`Self::sent`] with the robot on a move to the wait node `route` ends at.
    fn sent_to_wait(self, name: &'static str, route: &[&'static str]) -> Self {
        let mut scene = self.sent(name, route);
        scene.to_wait.push(name);
        scene
    }

    /// [`Self::sent`] with the robot on its way to a charger by the node `route` ends at.
    fn sent_to_charge(self, name: &'static str, route: &[&'static str]) -> Self {
        let mut scene = self.sent(name, route);
        scene.to_charge.push(name);
        scene
    }

    /// The cancel numbered `which` of those the fleet sends the robot, from 1, does not reach
    /// it; whole-tick runs only.
    fn not_hearing(mut self, name: &'static str, which: u32) -> Self {
        self.unheard.push((name, which));
        self
    }

    /// A robot that stands faulted where it is from tick `from` to short of
    /// `until`; whole-tick runs only.
    fn faulted(mut self, name: &'static str, from: u32, until: u32) -> Self {
        self.faulted.push((name, (from, until)));
        self
    }

    /// The robots that stand faulted stand on their protective field instead.
    fn by_field(mut self) -> Self {
        self.down_on = Down::Field;
        self
    }

    /// A robot the fleet remembers carrying a payload; whole-tick runs only.
    fn laden(mut self, name: &'static str) -> Self {
        self.laden.push(name);
        self
    }

    /// A site where a laden robot never gives way.
    fn laden_holding(mut self) -> Self {
        self.laden_yield = LadenYield::Holds;
        self
    }

    /// A site where robots step aside to wait nodes only.
    fn aside_to_wait_nodes_only(mut self) -> Self {
        self.give_way_to = GiveWayTo::WaitNode;
        self
    }

    /// A site where a robot waits `ticks` ticks for one standing in its way
    /// with no way on before it is sent round.
    fn rerouting_after(mut self, ticks: u64) -> Self {
        self.reroute_after_ms = ticks * DEFAULT_TICK_DT_MS;
        self
    }

    /// A site where a robot waits where its work ended, so an idle robot is
    /// moved only out of a waiting robot's way.
    fn staying(mut self) -> Self {
        self.work_done = WorkDone::Stay;
        self
    }

    /// A robot that comes in at `tick` and stands idle at `node`; whole-tick
    /// runs only.
    fn idle_from(self, name: &'static str, node: &'static str, tick: u32) -> Self {
        let mut scene = self.idle(name, node);
        scene.late.push((name, tick));
        scene
    }

    /// An order named `name` that comes in at `tick`, for a robot to drive to
    /// `target`; whole-tick runs only.
    fn order(mut self, name: &'static str, tick: u32, target: &'static str) -> Self {
        self.orders.push((name, tick, target));
        self
    }

    fn core(&self) -> FleetCore {
        let mut core = FleetCore::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(self.graph.clone())),
            Box::new(BasicTrafficManager::new()),
        )
        .with_world(self.graph.clone(), self.zones.clone());
        core.site.work_done = self.work_done;
        core.site.reroute_after_ms = self.reroute_after_ms;
        core.site.laden_yield = self.laden_yield;
        core.site.give_way_to = self.give_way_to;
        core.site.speed_cap = self.speed_cap;
        let places = self.places();
        let to_charge = |name: &&str| self.to_charge.contains(name);
        for (_, route) in self.sent.iter().filter(|(name, _)| to_charge(name)) {
            let by = route.last().expect("a route");
            let stub = probe_charger::StubCharger::new(format!("C{by}"), places[*by], 7_000.0);
            core = core.with_charger(Box::new(stub));
        }
        if !self.ports.is_empty() {
            let ports: Vec<_> = self.ports.iter().map(|node| port_at(node)).collect();
            core.set_world_with_ports(self.graph.clone(), self.zones.clone(), &ports);
        }
        core
    }

    fn places(&self) -> HashMap<String, (f64, f64)> {
        self.graph
            .nodes()
            .map(|n| (n.id.clone(), (n.position.x, n.position.y)))
            .chain(
                self.off_nodes
                    .iter()
                    .map(|(name, at)| ((*name).to_owned(), *at)),
            )
            .collect()
    }

    /// The scene's robots at their first places, in the order given or the
    /// other way round.
    fn bots(&self, reversed: bool) -> Vec<Bot> {
        let mut bots: Vec<Bot> = self
            .robots
            .iter()
            .map(|(name, legs)| Bot {
                name,
                id: Uuid::new_v4(),
                at: legs[0].1[0].to_owned(),
                legs: legs
                    .iter()
                    .filter(|(from, _)| *from < LIMIT)
                    .map(|(from, route)| (*from, route.iter().map(|n| (*n).to_owned()).collect()))
                    .collect(),
                drive: None,
                events: Vec::new(),
                from: self
                    .late
                    .iter()
                    .find(|(late, _)| late == name)
                    .map_or(0, |(_, tick)| *tick),
                paused: false,
                faulted: self
                    .faulted
                    .iter()
                    .find(|(of, _)| of == name)
                    .map(|(_, ticks)| (self.down_on, *ticks)),
                down: None,
                bodied: self.bodied,
                rolling: self.rolling.then(|| {
                    let top = self.tops.iter().find(|(of, _)| of == name);
                    Rolling::new(top.map_or(DRIVE_SPEED, |(_, mps)| *mps))
                }),
                model: self
                    .models
                    .iter()
                    .find(|(of, _)| of == name)
                    .map(|(_, model)| *model),
            })
            .collect();
        if reversed {
            bots.reverse();
        }
        bots
    }

    /// A robot that drives `route` from tick 0.
    fn robot(self, name: &'static str, route: &[&'static str]) -> Self {
        self.legs(name, &[(0, route)])
    }

    /// A robot that drives each leg in turn, none before its tick; it stands
    /// at the first leg's start until then.
    fn legs(mut self, name: &'static str, legs: &[(u32, &[&'static str])]) -> Self {
        self.robots.push((
            name,
            legs.iter()
                .map(|(from, route)| (*from, route.to_vec()))
                .collect(),
        ));
        self
    }

    /// A robot that stands at `node` throughout.
    fn idle(mut self, name: &'static str, node: &'static str) -> Self {
        self.robots.push((name, vec![(LIMIT, vec![node])]));
        self
    }

    /// A robot that stands faulted for good at the point `at` (m), off every node, under its
    /// own name as its place.
    fn broken_down_at(self, name: &'static str, at: (f64, f64)) -> Self {
        let mut scene = self.idle(name, name).faulted(name, 0, LIMIT);
        scene.off_nodes.push((name, at));
        scene
    }

    fn run(&self, reversed: bool) -> Outcome {
        let mut core = self.core();
        let places = self.places();
        let mut bots = self.bots(reversed);
        let mut outcome = Outcome::default();
        let mut quiet = 0;
        for tick in 0..LIMIT {
            outcome.ticks = tick;
            if self.rolling {
                // Caps are paced by the fleet's clock, which a whole tick moves
                // and the traffic step alone does not.
                core.clock.advance(DEFAULT_TICK_DT_MS).expect("a clock");
            }
            let mut moved = false;
            for bot in &mut bots {
                moved |= bot.start(&mut core, &places, tick);
            }
            let inputs: Vec<RobotInput> = bots.iter().map(|bot| bot.report(&places)).collect();
            for verdict in core.gate_traffic(&inputs) {
                outcome.deliver(&mut bots, &verdict);
            }
            outcome.note_shadow_held(&core, &bots);
            for bot in &mut bots {
                let done = bot.drive.is_some();
                moved |= bot.drive_on(&places);
                for event in bot.events.drain(..) {
                    core.apply_robot_event(&event);
                }
                if done && bot.finished() {
                    outcome.finished.insert(bot.name, tick);
                }
            }
            let all: Vec<&Bot> = bots.iter().collect();
            if let Some(clash) = meeting(&core, &all, &places) {
                outcome.clash = Some(format!("tick {tick}: {clash}"));
                break;
            }
            quiet = if moved { 0 } else { quiet + 1 };
            let to_start = bots
                .iter()
                .any(|bot| bot.legs.front().is_some_and(|(from, _)| *from > tick));
            if bots.iter().all(Bot::finished) || (quiet >= PATIENCE && !to_start) {
                break;
            }
        }
        let names: HashMap<Uuid, &str> = bots.iter().map(|bot| (bot.id, bot.name)).collect();
        for bot in bots.iter().filter(|bot| !bot.finished()) {
            outcome.stuck.insert(bot.name, stuck_at(&core, bot, &names));
        }
        outcome.note_restarts(&bots);
        outcome
    }

    /// Runs the scene through the fleet's whole tick (see the module notes),
    /// the robots standing idle at their first nodes but those already sent.
    /// A run ends when every order is done and every robot stands, when two
    /// robots meet, or when nobody has moved for [`PATIENCE`] ticks with every
    /// order in. Finished = each order, a sent robot's work named after the
    /// robot, and the tick its robot reached the order's node; stuck = each
    /// robot still under way and each order not done; aside = each robot that
    /// stood at a wait node.
    fn run_whole(&self, reversed: bool) -> Outcome {
        let mut core = self.core();
        let places = self.places();
        let mut bots = self.bots(reversed);
        let mut orders = self.orders.clone();
        let mut waiting: HashMap<Uuid, &'static str> = HashMap::new();
        let mut outcome = Outcome::default();
        let mut cancels = HashMap::new();
        let mut quiet = 0;
        // A faulted robot is one to go round only once it has stood a while.
        let patience = if self.faulted.is_empty() {
            PATIENCE
        } else {
            PATIENCE + u32::try_from(STOPPED_AFTER_MS / DEFAULT_TICK_DT_MS).expect("ticks")
        };
        self.set_up_whole(&mut core, &mut bots, &places, &mut waiting);
        let wait_nodes: Vec<String> = self
            .graph
            .nodes()
            .filter(|n| n.service_point)
            .map(|n| n.id.clone())
            .collect();
        for tick in 0..LIMIT {
            outcome.ticks = tick;
            for (name, _, target) in orders.extract_if(.., |(_, from, _)| *from <= tick) {
                let (mission, task) = nav_mission_to(target);
                core.submit_mission(mission).expect("an order");
                waiting.insert(task, name);
            }
            for bot in &mut bots {
                bot.down = bot
                    .faulted
                    .and_then(|(on, (from, until))| (from..until).contains(&tick).then_some(on));
            }
            let inputs: Vec<RobotInput> = bots
                .iter_mut()
                .filter(|bot| bot.from <= tick)
                .map(|bot| bot.report_whole(&places))
                .collect();
            let decision = core.begin_tick(&inputs);
            let mut moved = false;
            for dispatch in &decision.dispatches {
                core.confirm_dispatch(dispatch.task_uuid, dispatch.robot_id);
                if let Some(bot) = bots.iter_mut().find(|bot| bot.id == dispatch.robot_id) {
                    bot.take(&dispatch.spec);
                    moved = true;
                }
            }
            for verdict in &decision.interrupts {
                if self.goes_unheard(&bots, verdict, &mut cancels) {
                    core.interrupt_undelivered(verdict.robot_id, &verdict.interrupt);
                } else {
                    outcome.deliver(&mut bots, verdict);
                }
            }
            outcome.note_shadow_held(&core, &bots);
            core.finish_tick();
            for bot in &mut bots {
                moved |= bot.drive_on(&places);
                outcome.note_stood(bot, &wait_nodes);
                for event in &bot.events {
                    if let RobotTaskEvent::TaskCompleted { task_id, .. } = event
                        && let Some(name) = waiting.remove(task_id)
                    {
                        outcome.finished.insert(name, tick);
                    }
                }
            }
            let present: Vec<&Bot> = bots.iter().filter(|bot| bot.from <= tick).collect();
            if let Some(clash) = meeting(&core, &present, &places) {
                outcome.clash = Some(format!("tick {tick}: {clash}"));
                break;
            }
            quiet = if moved { 0 } else { quiet + 1 };
            let all_in = orders.is_empty() && bots.iter().all(|bot| bot.from <= tick);
            // Between a move let go and the same move sent again its robot has none to drive.
            let to_go = |bot: &Bot| {
                self.to_wait.contains(&bot.name) && core.wait_moves.contains_key(&bot.id)
                    || self.to_charge.contains(&bot.name)
                        && core.charge_assignments.contains_key(&bot.id)
            };
            let standing = bots.iter().all(|bot| bot.drive.is_none() && !to_go(bot));
            if all_in && ((waiting.is_empty() && standing) || quiet >= patience) {
                break;
            }
        }
        let names: HashMap<Uuid, &str> = bots.iter().map(|bot| (bot.id, bot.name)).collect();
        for bot in bots.iter().filter(|bot| bot.drive.is_some()) {
            outcome.stuck.insert(bot.name, stuck_at(&core, bot, &names));
        }
        // A sent robot's work is named after the robot: where it stands and
        // what holds it says more than that its work is not done.
        for name in waiting.values() {
            outcome
                .stuck
                .entry(name)
                .or_insert_with(|| "not done".to_owned());
        }
        outcome.note_restarts(&bots);
        outcome.note_changes(&core, &bots);
        outcome.note_cases(&core, &bots);
        outcome
    }

    /// Whether `sent` is a cancel that does not reach its robot of `bots`, `cancels` being how
    /// many the fleet has sent each.
    fn goes_unheard(
        &self,
        bots: &[Bot],
        sent: &InterruptIntent,
        cancels: &mut HashMap<Uuid, u32>,
    ) -> bool {
        let bot = bots.iter().find(|bot| bot.id == sent.robot_id);
        let (Some(bot), Interrupt::CancelTask { .. }) = (bot, &sent.interrupt) else {
            return false;
        };
        let which = cancels.entry(bot.id).or_default();
        *which += 1;
        self.unheard.contains(&(bot.name, *which))
    }

    /// Before a whole-tick run: tells the fleet of the laden robots, and sends
    /// each robot already sent along its route, its work named after it in
    /// `waiting`.
    fn set_up_whole(
        &self,
        core: &mut FleetCore,
        bots: &mut [Bot],
        places: &HashMap<String, (f64, f64)>,
        waiting: &mut HashMap<Uuid, &'static str>,
    ) {
        for name in &self.laden {
            let bot = bots.iter().find(|bot| bot.name == *name).expect("a robot");
            core.laden.insert(bot.id);
        }
        for (name, route) in &self.sent {
            let bot = bots
                .iter_mut()
                .find(|bot| bot.name == *name)
                .expect("a robot");
            let target = route.last().expect("a route");
            let to_wait = self.to_wait.contains(name);
            let to_charge = self.to_charge.contains(name);
            let task = if to_charge {
                let task = Uuid::new_v4();
                core.charge_assignments
                    .insert(bot.id, charge_trip(task, target));
                task
            } else if to_wait {
                let task = Uuid::new_v4();
                let node = (*target).to_owned();
                let wait = ParkMove {
                    task,
                    node,
                    accepted: false,
                    keeps_off_ends: false,
                    aside: false,
                };
                core.wait_moves.insert(bot.id, wait);
                task
            } else {
                let port = self.ports.contains(target).then(|| port_at(target).id);
                let (mission, task) = nav_mission_to(port.as_deref().unwrap_or(target));
                core.submit_mission(mission).expect("an order");
                task
            };
            let route: Vec<String> = route.iter().map(|n| (*n).to_owned()).collect();
            core.take_route(bot.id, task, route.clone(), places[&bot.at]);
            core.confirm_dispatch(task, bot.id);
            let attempt = core.find_task_mut(task).map_or(1, |t| t.attempt());
            core.releases.insert(
                bot.id,
                RouteRelease {
                    task,
                    attempt,
                    until: 0,
                    revision: 0,
                    floor: 0,
                    doors: Vec::new(),
                    short_since: None,
                    route_hash: String::new(),
                },
            );
            bot.drive = Some(Drive {
                task,
                attempt,
                route,
                at: 0,
                moving: false,
                released: 0,
                cancelled: false,
            });
            if !to_wait && !to_charge {
                waiting.insert(task, name);
            }
        }
    }
}

/// Robots that meet: two on one node or head-on on one link, two rolling ones
/// whose bodies touch, or two inside one traffic zone.
fn meeting(
    core: &FleetCore,
    bots: &[&Bot],
    places: &HashMap<String, (f64, f64)>,
) -> Option<String> {
    let world = core.world.as_ref().expect("a world");
    clash(bots)
        .or_else(|| speed::touching(bots, places))
        .or_else(|| sharing_a_zone(world, bots, places))
}

/// Two robots that meet: on one node, or head-on on one link.
fn clash(bots: &[&Bot]) -> Option<String> {
    for (i, a) in bots.iter().enumerate() {
        for b in &bots[i + 1..] {
            match (a.place(), b.place()) {
                (Place::Node(x), Place::Node(y)) if x == y => {
                    return Some(format!("{} and {} at {x}", a.name, b.name));
                }
                (Place::Link(from, to), Place::Link(back, ahead))
                    if from == ahead && to == back =>
                {
                    return Some(format!("{} and {} head-on on {from}-{to}", a.name, b.name));
                }
                _ => {}
            }
        }
    }
    None
}

/// Two robots inside one traffic zone at once, which takes one robot at a time.
fn sharing_a_zone(
    world: &WorldContext,
    bots: &[&Bot],
    places: &HashMap<String, (f64, f64)>,
) -> Option<String> {
    let mut inside: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for bot in bots {
        let (x, y) = bot.position(places);
        for zone in world.zones_of(x, y) {
            inside.entry(zone).or_default().push(bot.name);
        }
    }
    inside
        .into_iter()
        .find(|(_, names)| names.len() > 1)
        .map(|(zone, names)| format!("{} in zone {zone} together", names.join(" and ")))
}

/// Where a stuck robot stands and what the fleet says holds it.
fn stuck_at(core: &FleetCore, bot: &Bot, names: &HashMap<Uuid, &str>) -> String {
    use std::fmt::Write as _;
    let holder_names = |ids: &[Uuid]| ids.iter().map(|id| names[id]).collect::<Vec<_>>().join(",");
    let mut out = format!("at {}", bot.at);
    if let Some(drive) = &bot.drive {
        let _ = write!(out, " let go to {}", drive.route[drive.released]);
    }
    if let Some(wait) = core.node_waits.get(&bot.id) {
        let what = if wait.kind.lane() { "lane at" } else { "node" };
        let _ = write!(
            out,
            ", short of {what} {} held by {}",
            wait.node,
            holder_names(&wait.holders)
        );
    }
    for wait in core.traffic_waits.get(&bot.id).into_iter().flatten() {
        let holders: Vec<Uuid> = wait.standing.iter().chain(&wait.granted).copied().collect();
        let _ = write!(
            out,
            ", waits for zone {} held by {}",
            wait.zone,
            holder_names(&holders)
        );
    }
    if let Some(ring) = core.traffic_rings.get(&bot.id) {
        let mut members: Vec<&str> = ring.iter().map(|id| names[id]).collect();
        members.sort_unstable();
        let _ = write!(out, ", in a ring of {}", members.join(","));
    }
    out
}

/// How a run ended.
#[derive(Debug, Default)]
struct Outcome {
    /// The tick each robot finished its last leg at.
    finished: BTreeMap<&'static str, u32>,
    /// The robots left with a leg to drive, each with where it stands and what
    /// holds it.
    stuck: BTreeMap<&'static str, String>,
    /// Two robots that met, and when.
    clash: Option<String>,
    /// The robots that stood at a wait node; whole-tick runs only.
    aside: BTreeSet<&'static str>,
    /// The nodes each robot stood at; whole-tick runs only.
    stood: BTreeMap<&'static str, BTreeSet<String>>,
    /// The robots the drive shadow held paused at some tick, each with the
    /// robots it held them for.
    shadow_held: BTreeMap<&'static str, BTreeSet<&'static str>>,
    /// The cancels the fleet sent each robot.
    cancels: BTreeMap<&'static str, u32>,
    /// Why the fleet changed routes on the way, and who was in the way each
    /// time, as it noted them; whole-tick runs only.
    changes: Vec<(String, String)>,
    /// The case named on each of [`Self::changes`] that names one; whole-tick
    /// runs only.
    changed_cases: Vec<String>,
    /// The case of each robot left under way that the fleet names one for;
    /// whole-tick runs only.
    cases: BTreeMap<&'static str, &'static str>,
    /// The caps and lifts the fleet sent each robot it capped to a speed at
    /// some tick.
    cap_words: BTreeMap<&'static str, u32>,
    /// The times each rolling robot stood on a way under way and set off
    /// again.
    restarts: BTreeMap<&'static str, u32>,
    ticks: u32,
}

impl Outcome {
    /// Hands what the fleet sent to the robot of `bots` it is for, counting the
    /// cancels and the caps among it.
    fn deliver(&mut self, bots: &mut [Bot], sent: &InterruptIntent) {
        let Some(bot) = bots.iter_mut().find(|bot| bot.id == sent.robot_id) else {
            return;
        };
        match sent.interrupt {
            Interrupt::Release {
                task_id,
                released_until,
                ..
            } if bot
                .drive
                .as_ref()
                .is_some_and(|drive| drive.task == task_id) =>
            {
                bot.let_go(released_until as usize);
            }
            Interrupt::CancelTask { task_id } => {
                *self.cancels.entry(bot.name).or_default() += 1;
                bot.cancel(task_id);
            }
            ref other => {
                if matches!(other, Interrupt::SpeedCap { .. }) {
                    *self.cap_words.entry(bot.name).or_default() += 1;
                }
                bot.hear(other);
            }
        }
    }

    /// Takes the route changes `core` noted into [`Self::changes`].
    fn note_changes(&mut self, core: &FleetCore, bots: &[Bot]) {
        self.changes = core
            .event_log()
            .events()
            .iter()
            .filter_map(|event| match event {
                ProbeEvent::AlarmRaised {
                    alarm_code, params, ..
                } if alarm_code == ROUTE_CHANGED_CODE => Some((
                    params["variant"].clone(),
                    bots.iter()
                        .filter(|bot| params["holders"].contains(&bot.id.to_string()))
                        .map(|bot| bot.name)
                        .collect::<BTreeSet<_>>()
                        .into_iter()
                        .collect::<Vec<_>>()
                        .join(","),
                )),
                _ => None,
            })
            .collect();
    }

    /// Takes the cases `core` named into [`Self::changed_cases`] and, for the
    /// robots of `bots` still under way, [`Self::cases`].
    fn note_cases(&mut self, core: &FleetCore, bots: &[Bot]) {
        self.changed_cases = core
            .event_log()
            .events()
            .iter()
            .filter_map(|event| match event {
                ProbeEvent::AlarmRaised {
                    alarm_code, params, ..
                } if alarm_code == ROUTE_CHANGED_CODE => params.get("case").cloned(),
                _ => None,
            })
            .collect();
        self.cases = bots
            .iter()
            .filter(|bot| bot.drive.is_some())
            .filter_map(|bot| Some((bot.name, core.traffic_case(bot.id)?)))
            .collect();
    }

    /// Takes each rolling robot's count into [`Self::restarts`].
    fn note_restarts(&mut self, bots: &[Bot]) {
        self.restarts = bots
            .iter()
            .filter_map(|bot| Some((bot.name, bot.rolling.as_ref()?.restarts)))
            .collect();
    }

    /// Notes the node `bot` stands at now in [`Self::stood`], and in
    /// [`Self::aside`] when it is one of `wait_nodes`.
    fn note_stood(&mut self, bot: &Bot, wait_nodes: &[String]) {
        if wait_nodes.contains(&bot.at) {
            self.aside.insert(bot.name);
        }
        self.stood
            .entry(bot.name)
            .or_default()
            .insert(bot.at.clone());
    }

    /// Adds the robots the drive shadow holds paused now to
    /// [`Self::shadow_held`].
    fn note_shadow_held(&mut self, core: &FleetCore, bots: &[Bot]) {
        let name = |id: &Uuid| bots.iter().find(|bot| bot.id == *id).map(|bot| bot.name);
        for (robot, near) in &core.shadow_paused {
            if let Some(held) = name(robot) {
                self.shadow_held
                    .entry(held)
                    .or_default()
                    .extend(near.iter().filter_map(name));
            }
        }
    }
}

/// Runs `scene` both ways round and asserts every robot drives every leg.
fn assert_clear(scene: &Scene) {
    for reversed in [false, true] {
        let outcome = scene.run(reversed);
        assert!(
            outcome.clash.is_none() && outcome.stuck.is_empty(),
            "judged {}: {outcome:#?}",
            if reversed {
                "last to first"
            } else {
                "first to last"
            }
        );
    }
}

/// A one-way line of `count` nodes `{prefix}0`, `{prefix}1`, … in grid row
/// `row`, driven toward higher numbers, or toward lower with `back`.
fn one_way_line(
    prefix: &str,
    count: u32,
    row: f64,
    back: bool,
) -> (Vec<RouteNode>, Vec<RouteLink>) {
    let nodes = (0..count)
        .map(|i| at(&format!("{prefix}{i}"), f64::from(i), row))
        .collect();
    let links = (1..count)
        .map(|i| {
            let (lower, upper) = (format!("{prefix}{}", i - 1), format!("{prefix}{i}"));
            let id = format!("{prefix}L{i}");
            if back {
                link(&id, &upper, &lower)
            } else {
                link(&id, &lower, &upper)
            }
        })
        .collect();
    (nodes, links)
}

/// A zone over the grid columns `x0` to `x1`.
fn columns(id: &str, x0: f64, x1: f64) -> Zone {
    square_zone(id, x0 * STEP, x1 * STEP)
}

/// TC-01: two robots crossing abutting zones from either side. Asked for one
/// at a time, each would get its first zone and wait inside it for the other.
#[test]
fn abutting_zones() {
    let (mut nodes, mut links) = one_way_line("T", 10, 0.0, false);
    let (back_nodes, back_links) = one_way_line("B", 10, 0.5, true);
    nodes.extend(back_nodes);
    links.extend(back_links);
    let zones = vec![columns("Z1", 3.5, 5.5), columns("Z2", 5.5, 7.5)];
    let scene = Scene::new(nodes, &links, zones)
        .robot("A", &["T3", "T4", "T5", "T6", "T7", "T8", "T9"])
        .robot("B", &["B8", "B7", "B6", "B5", "B4", "B3", "B2"]);
    assert_clear(&scene);
}

/// TC-02: two routes merging at a node, the robots due there together.
#[test]
fn shared_node() {
    let (mut nodes, mut links) = one_way_line("N", 10, 0.0, false);
    nodes.extend([at("S", 4.0, -1.0), at("X", 6.0, 1.0)]);
    links.extend([link("SN4", "S", "N4"), link("N6X", "N6", "X")]);
    let scene = Scene::new(nodes, &links, Vec::new())
        .robot(
            "A",
            &["N0", "N1", "N2", "N3", "N4", "N5", "N6", "N7", "N8", "N9"],
        )
        .legs("B", &[(6, &["S", "N4", "N5", "N6", "X"])]);
    assert_clear(&scene);
}

/// A two-way lane `L0` – `L6` with a one-way way in and out at either end:
/// `P` onto `L0` and `L0` off to `PX`, `Q` onto `L6` and `L6` off to `QX`.
fn lane_with_ends() -> (Vec<RouteNode>, Vec<RouteLink>) {
    let mut nodes: Vec<RouteNode> = (0..7)
        .map(|i| at(&format!("L{i}"), f64::from(i), 0.0))
        .collect();
    nodes.extend([
        at("P", -1.0, 0.0),
        at("PX", -1.0, -1.0),
        at("Q", 7.0, 0.0),
        at("QX", 7.0, -1.0),
    ]);
    let mut links: Vec<RouteLink> = (1..7)
        .flat_map(|i| two_way(&format!("LL{i}"), &format!("L{}", i - 1), &format!("L{i}")))
        .collect();
    links.extend([
        link("PL0", "P", "L0"),
        link("L0PX", "L0", "PX"),
        link("QL6", "Q", "L6"),
        link("L6QX", "L6", "QX"),
    ]);
    (nodes, links)
}

/// TC-03: two robots into a two-way lane from either end at once.
#[test]
fn lane_head_on() {
    let (nodes, links) = lane_with_ends();
    let scene = Scene::new(nodes, &links, Vec::new())
        .robot("A", &["P", "L0", "L1", "L2", "L3", "L4", "L5", "L6", "QX"])
        .robot("B", &["Q", "L6", "L5", "L4", "L3", "L2", "L1", "L0", "PX"]);
    assert_clear(&scene);
}

/// A one-way line `N0` – `N9` through a zone over `N4` and `N5`, with a way
/// across the zone at `N4`: `U` below onto it, on to `V` above.
fn zone_on_a_line() -> (Vec<RouteNode>, Vec<RouteLink>, Vec<Zone>) {
    let (mut nodes, mut links) = one_way_line("N", 10, 0.0, false);
    nodes.extend([at("U", 4.0, -3.0), at("V", 4.0, 3.0)]);
    links.extend([link("UN4", "U", "N4"), link("N4V", "N4", "V")]);
    (nodes, links, vec![columns("Z", 3.5, 5.5)])
}

/// TC-04: a robot comes to the zone while the node it would leave it by is
/// where a robot stands that goes into the zone next. Let in, it would wait
/// inside for that robot, which waits for the zone. The robot at the way out
/// stands there from the start, or comes to it from `R` at any tick about the
/// one the first robot asks for the zone, the same tick included.
#[test]
fn zone_exit_held() {
    let (mut nodes, mut links, zones) = zone_on_a_line();
    nodes.extend([at("S", 5.0, 0.75), at("T", 5.0, 3.0), at("R", 6.0, -1.0)]);
    links.extend([
        link("N6S", "N6", "S"),
        link("ST", "S", "T"),
        link("RN6", "R", "N6"),
    ]);
    let line = ["N0", "N1", "N2", "N3", "N4", "N5", "N6", "N7", "N8", "N9"];
    let standing = Scene::new(nodes.clone(), &links, zones.clone())
        .robot("A", &line)
        .legs("B", &[(10, &["N6", "S", "T"])]);
    assert_clear(&standing);
    for comes in 0..12 {
        let coming = Scene::new(nodes.clone(), &links, zones.clone())
            .robot("A", &line)
            .legs("B", &[(comes, &["R", "N6"]), (30, &["N6", "S", "T"])]);
        assert_clear(&coming);
    }
}

/// TC-20: a robot comes to a zone whose way out is the node of a robot that
/// waits for the first robot's own node, and drives on from there clear of the
/// zone. Kept out of the zone, the first would stand on the node the other
/// waits for while waiting for that one's node. Let in, it waits inside, short
/// of the way out, and the other goes. `Q` to `Z1` and `Z2` in the zone, out
/// at `X`, on to `W`; `X` and `Q` joined both ways, `D` off `Q`.
#[test]
fn zone_exit_held_by_one_driving_on() {
    let nodes = vec![
        at("Q", 0.0, 0.0),
        at("Z1", 1.0, 0.0),
        at("Z2", 1.0, 1.0),
        at("X", 0.0, 1.0),
        at("W", -1.0, 1.0),
        at("D", -1.0, 0.0),
    ];
    let mut links = vec![
        link("QZ1", "Q", "Z1"),
        link("Z1Z2", "Z1", "Z2"),
        link("Z2X", "Z2", "X"),
        link("XW", "X", "W"),
        link("QD", "Q", "D"),
    ];
    links.extend(two_way("XQ", "X", "Q"));
    let scene = Scene::new(nodes, &links, vec![columns("Z", 0.5, 1.5)])
        .robot("A", &["Q", "Z1", "Z2", "X", "W"])
        .robot("B", &["X", "Q", "D"]);
    assert_clear(&scene);
}

/// TC-22: a robot behind another on the way to a zone, where the one ahead
/// turns off short of the zone, past the node of a third at the zone's edge
/// that goes into it. Granted the zone, the robot behind would hold it while it
/// waits for the one ahead, which waits for the third, which waits for the
/// zone. The third stands there from the start, or comes to it from `S` at any
/// tick about the one the robot behind asks for the zone. The robot behind
/// leaves the line at `N6` for `E`, so whichever of it and the third goes into
/// the zone first, neither ends on the other's way.
#[test]
fn zone_granted_behind_one_turning_off() {
    let (mut nodes, mut links, zones) = zone_on_a_line();
    nodes.extend([at("T", 3.0, -3.0), at("S", 2.0, 3.0), at("E", 6.0, -3.0)]);
    links.extend([
        link("N3T", "N3", "T"),
        link("SN3", "S", "N3"),
        link("N6E", "N6", "E"),
    ]);
    let behind = ["N1", "N2", "N3", "N4", "N5", "N6", "E"];
    let into = ["N3", "N4", "N5", "N6", "N7", "N8", "N9"];
    let standing = Scene::new(nodes.clone(), &links, zones.clone())
        .robot("behind", &behind)
        .robot("turning", &["N2", "N3", "T"])
        .robot("edge", &into);
    assert_clear(&standing);
    for comes in 0..12 {
        let coming = Scene::new(nodes.clone(), &links, zones.clone())
            .robot("behind", &behind)
            .robot("turning", &["N2", "N3", "T"])
            .legs("edge", &[(comes, &["S", "N3"]), (30, &into)]);
        assert_clear(&coming);
    }
}

/// TC-23: a robot that crosses a zone from below, from `U` to `V`, while a
/// stream of robots drives through it along a line. Each time the zone frees,
/// the crossing robot and the next of the stream ask for it in the same tick;
/// taken as they came, the crossing robot, judged last, would lose each time
/// and go only once the stream had passed. The stream's robots set off one
/// after another, after it began to wait; having waited longer, it goes
/// before the third of them.
#[test]
fn zone_kept_from_a_robot_by_a_stream() {
    let (mut nodes, mut links) = one_way_line("N", 16, 0.0, false);
    nodes.extend([at("U", 10.0, -3.0), at("V", 10.0, 3.0)]);
    links.extend([link("UN10", "U", "N10"), link("N10V", "N10", "V")]);
    let zones = vec![columns("Z", 9.5, 11.5)];
    let line = |from: usize, to: usize| -> Vec<&'static str> {
        const NAMES: [&str; 16] = [
            "N0", "N1", "N2", "N3", "N4", "N5", "N6", "N7", "N8", "N9", "N10", "N11", "N12", "N13",
            "N14", "N15",
        ];
        NAMES[from..=to].to_vec()
    };
    let (f1, f2, f3, f4) = (line(9, 15), line(8, 14), line(7, 13), line(6, 12));
    let scene = Scene::new(nodes, &links, zones)
        .robot("f1", &f1)
        .legs("f2", &[(3, &f2)])
        .legs("f3", &[(6, &f3)])
        .legs("f4", &[(9, &f4)])
        .robot("cross", &["U", "N10", "V"]);
    for reversed in [false, true] {
        let outcome = scene.run(reversed);
        assert!(
            outcome.clash.is_none() && outcome.stuck.is_empty(),
            "judged reversed = {reversed}: {outcome:#?}"
        );
        assert!(
            outcome.finished["cross"] < outcome.finished["f3"],
            "judged reversed = {reversed}: the crossing robot waits out the stream: {outcome:#?}"
        );
    }
}

/// A junction of two one-way aisles side by side, `s0` – `s19` driven down
/// column 2 and `n0` – `n19` driven up column 3, under one zone over rows 0
/// and 1, with a lane `w0` – `w1` into it from the west at row 0: across the
/// first aisle at `s8`, onto the second at `n8`, up it to `n10` past the
/// zone, and off it east to `e1` and `e2`.
fn junction_of_two_aisles() -> (Vec<RouteNode>, Vec<RouteLink>, Vec<Zone>) {
    let mut nodes = vec![
        at("w0", 0.0, 0.0),
        at("w1", 1.0, 0.0),
        at("e1", 4.0, 2.0),
        at("e2", 5.0, 2.0),
    ];
    let mut links = vec![
        link("w0w1", "w0", "w1"),
        link("w1s8", "w1", "s8"),
        link("n10e1", "n10", "e1"),
        link("e1e2", "e1", "e2"),
    ];
    for i in 0..20_u32 {
        nodes.push(at(&format!("s{i}"), 2.0, 8.0 - f64::from(i)));
        nodes.push(at(&format!("n{i}"), 3.0, f64::from(i) - 8.0));
        if i > 0 {
            links.push(link(
                &format!("sL{i}"),
                &format!("s{}", i - 1),
                &format!("s{i}"),
            ));
            links.push(link(
                &format!("nL{i}"),
                &format!("n{}", i - 1),
                &format!("n{i}"),
            ));
        }
    }
    links.push(link("s8n8", "s8", "n8"));
    let mut zone = columns("J", 1.5, 3.5);
    zone.polygon = probe_world::Polygon::new(vec![
        [1.5 * STEP, -0.5 * STEP],
        [3.5 * STEP, -0.5 * STEP],
        [3.5 * STEP, 1.5 * STEP],
        [1.5 * STEP, 1.5 * STEP],
    ]);
    (nodes, links, vec![zone])
}

/// A robot that crosses a junction of two aisles, over one and up the other,
/// while a stream of robots drives each aisle through it. Its way through the
/// junction runs over a node of each aisle, so it can go only when both
/// streams leave them free at once, while each robot of a stream needs its
/// own aisle alone. The streams are under way when it comes to the junction,
/// each robot ending a node short of the one ahead; having waited longer than
/// the robots behind, it goes before the fourth of either stream.
#[test]
fn junction_kept_from_a_robot_by_two_streams() {
    const S: [&str; 20] = [
        "s0", "s1", "s2", "s3", "s4", "s5", "s6", "s7", "s8", "s9", "s10", "s11", "s12", "s13",
        "s14", "s15", "s16", "s17", "s18", "s19",
    ];
    const N: [&str; 20] = [
        "n0", "n1", "n2", "n3", "n4", "n5", "n6", "n7", "n8", "n9", "n10", "n11", "n12", "n13",
        "n14", "n15", "n16", "n17", "n18", "n19",
    ];
    const DOWN: [&str; 6] = ["d1", "d2", "d3", "d4", "d5", "d6"];
    const UP: [&str; 6] = ["u1", "u2", "u3", "u4", "u5", "u6"];
    let (nodes, links, zones) = junction_of_two_aisles();
    let mut scene = Scene::new(nodes, &links, zones).legs(
        "cross",
        &[(4, &["w0", "w1", "s8", "n8", "n9", "n10", "e1", "e2"])],
    );
    for k in 0..6 {
        let tick = 3 * u32::try_from(k).unwrap();
        scene = scene
            .legs(DOWN[k], &[(tick, &S[6 - k..=19 - k])])
            .legs(UP[k], &[(tick, &N[7 - k..=19 - k])]);
    }
    for reversed in [false, true] {
        let outcome = scene.run(reversed);
        assert!(
            outcome.clash.is_none() && outcome.stuck.is_empty(),
            "judged reversed = {reversed}: {outcome:#?}"
        );
        assert!(
            outcome.finished["cross"] < outcome.finished["d4"]
                && outcome.finished["cross"] < outcome.finished["u4"],
            "judged reversed = {reversed}: the crossing robot waits out the streams: {outcome:#?}"
        );
    }
}

/// A robot comes down the first aisle to the junction while the node it
/// leaves it by, `s9`, is held by a robot that drives on from there but
/// stands in a queue: the one ahead of it at `s10` sets off only at tick 60.
/// Let in, the robot would stand on `s8` inside the junction until the queue
/// moved, across the way of a robot crossing from the west that needs nothing
/// of the queue's. Kept out until the queue moves, the crossing robot goes at
/// once.
#[test]
fn junction_not_entered_behind_a_queue_past_it() {
    let (nodes, links, zones) = junction_of_two_aisles();
    let scene = Scene::new(nodes, &links, zones)
        .legs("ahead", &[(60, &["s10", "s11", "s12", "s13", "s14"])])
        .robot("queued", &["s9", "s10", "s11", "s12", "s13"])
        .robot("down", &["s5", "s6", "s7", "s8", "s9", "s10", "s11", "s12"])
        .legs(
            "cross",
            &[(4, &["w0", "w1", "s8", "n8", "n9", "n10", "e1", "e2"])],
        );
    for reversed in [false, true] {
        let outcome = scene.run(reversed);
        assert!(
            outcome.clash.is_none() && outcome.stuck.is_empty(),
            "judged reversed = {reversed}: {outcome:#?}"
        );
        assert!(
            outcome.finished["cross"] < 60,
            "judged reversed = {reversed}: the crossing robot waits for the queue: {outcome:#?}"
        );
    }
}

/// TC-24: a robot with no route that stands on a link, off both its nodes:
/// stopped there, or with its task taken back mid-link and still stopping.
/// Holding nothing, another robot would be let drive to either end and through
/// it. It holds both ends of the link it is on, and only those.
#[test]
fn a_robot_on_a_link_with_no_route_holds_its_ends() {
    let (nodes, links) = one_way_line("N", 4, 0.0, false);
    let core = Scene::new(nodes, &links, Vec::new()).core();
    let robot = Uuid::new_v4();
    for (why, x, held) in [
        ("halfway along a link", 1.5 * STEP, &["N1", "N2"][..]),
        (
            "just off a node's arrival radius",
            STEP + 0.44,
            &["N1", "N2"],
        ),
        ("at a node", STEP + 0.1, &["N1"]),
    ] {
        let holds = core.node_holds(&[input(robot, x, 0.0, false)], &HashMap::new());
        let mut nodes: Vec<&str> = holds
            .nodes
            .iter()
            .filter(|(_, holders)| holders.contains(&robot))
            .map(|(node, _)| node.as_str())
            .collect();
        nodes.sort_unstable();
        assert_eq!(nodes, held, "{why}");
    }
}

/// Which robot on a zone's way out `X` drives on from it clear of the zone:
/// one whose route goes past `X` and keeps out of the zone, not one that ends
/// there, comes back out to it from a dock it is let into, turns into the
/// zone, or does not say how far along it is.
#[test]
fn a_robot_drives_on_from_a_way_out_only_past_it_and_clear_of_the_zone() {
    let nodes = vec![
        at("Q", 0.0, 0.0),
        at("Z1", 1.0, 0.0),
        at("X", 0.0, 1.0),
        at("W", -1.0, 1.0),
        RouteNode {
            constraints: vec![node_constraint::DOCK.to_owned()],
            ..at("K", 0.0, 2.0)
        },
    ];
    let mut links = vec![
        link("QZ1", "Q", "Z1"),
        link("XW", "X", "W"),
        link("XK", "X", "K"),
        link("KX", "K", "X"),
    ];
    links.extend(two_way("XQ", "X", "Q"));
    links.extend(two_way("XZ1", "X", "Z1"));
    let mut core = Scene::new(nodes, &links, vec![columns("Z", 0.5, 1.5)]).core();
    let zones = ["Z".to_owned()];
    for (why, route, says, on) in [
        ("past it, clear of the zone", &["X", "Q"][..], true, true),
        ("ends there", &["W", "X"], true, false),
        ("into a dock off it", &["X", "K"], true, false),
        ("into the zone", &["X", "Z1"], true, false),
        ("not saying how far along", &["X", "Q"], false, false),
    ] {
        let robot = Uuid::new_v4();
        let route: Vec<String> = route.iter().map(|n| (*n).to_owned()).collect();
        core.take_route(robot, Uuid::new_v4(), route.clone(), (0.0, 0.0));
        let next = route.iter().position(|n| n == "X").expect("X") + 1;
        let progress: HashMap<Uuid, RouteProgress> = [(
            robot,
            if says {
                RouteProgress::Next(next)
            } else {
                RouteProgress::Unsaid { approaching: false }
            },
        )]
        .into();
        let world = core.world.as_ref().expect("a world");
        assert_eq!(
            core.drives_on_clear(robot, "X", &zones, &progress, world),
            on,
            "{why}"
        );
    }
}

/// TC-05: two robots in a row at a zone's edge. Granted the zone, the one
/// behind would hold it while the one ahead, at the edge, waits for it.
#[test]
fn zone_granted_behind() {
    let (nodes, links, zones) = zone_on_a_line();
    let scene = Scene::new(nodes, &links, zones)
        .robot("behind", &["N2", "N3", "N4", "N5", "N6", "N7", "N8"])
        .robot("ahead", &["N3", "N4", "N5", "N6", "N7", "N8", "N9"]);
    assert_clear(&scene);
}

/// TC-06: a route driven down the line toward `N0` first touches the zone at
/// `N6`, on its far edge, and leaves it at `N2`, where a robot stands for a
/// while. Taking `N6` for the way out, the robot would be let in and wait
/// inside for `N2`, holding the zone from a robot that crosses it at `N4`.
#[test]
fn zone_boundary_exit() {
    let (mut nodes, mut links) = one_way_line("N", 10, 0.0, true);
    nodes.extend([at("U", 4.0, -3.0), at("V", 4.0, 3.0), at("Q", 2.0, 3.0)]);
    links.extend([
        link("UN4", "U", "N4"),
        link("N4V", "N4", "V"),
        link("N2Q", "N2", "Q"),
    ]);
    let scene = Scene::new(nodes, &links, vec![columns("Z", 3.0, 6.0)])
        .robot(
            "A",
            &["N9", "N8", "N7", "N6", "N5", "N4", "N3", "N2", "N1", "N0"],
        )
        .legs("I", &[(60, &["N2", "Q"])])
        .legs("C", &[(14, &["U", "N4", "V"])]);
    for reversed in [false, true] {
        let outcome = scene.run(reversed);
        assert!(
            outcome.stuck.is_empty() && outcome.clash.is_none(),
            "{outcome:#?}"
        );
        assert!(
            outcome.finished["C"] < 60,
            "C crosses before I leaves: {outcome:#?}"
        );
    }
}

/// A one-link lane between two docks' entry nodes `E1` and `E2`: `P` onto
/// `E1` and `E1` off to `O`, `Q` onto `E2` and `E2` off to `G`.
fn entry_pair() -> (Vec<RouteNode>, Vec<RouteLink>) {
    let nodes = vec![
        at("E1", 0.0, 0.0),
        at("E2", 1.0, 0.0),
        at("P", -1.0, 0.0),
        at("O", 0.0, -1.0),
        at("Q", 1.0, 1.0),
        at("G", 2.0, 0.0),
    ];
    let mut links: Vec<RouteLink> = two_way("E", "E1", "E2").into();
    links.extend([
        link("PE1", "P", "E1"),
        link("E1O", "E1", "O"),
        link("QE2", "Q", "E2"),
        link("E2G", "E2", "G"),
    ]);
    (nodes, links)
}

/// TC-07: a robot finishes its work at one end of a short lane while another
/// comes to the other end with the lane next; the first is then sent through
/// the lane. Let stand at its end, the second would wait for the first's node
/// and the first for the second's. The second sets off once the first stands
/// there, or at any tick from the one the first sets off at, the same tick
/// included, when both are let go in one traffic step.
#[test]
fn lane_end_swap() {
    let (nodes, links) = entry_pair();
    for comes in 0..6 {
        let scene = Scene::new(nodes.clone(), &links, Vec::new())
            .legs("B", &[(0, &["Q", "E2"]), (20, &["E2", "E1", "O"])])
            .legs("A", &[(comes, &["P", "E1", "E2", "G"])]);
        assert_clear(&scene);
    }
}

/// TC-08: a robot whose way out of the zone stands taken comes to the zone
/// first, and a robot that can cross it comes after. Asking for the zone
/// though it cannot go in, the first would be granted it every tick and keep
/// the second out.
#[test]
fn zone_granted_no_exit() {
    let (nodes, links, zones) = zone_on_a_line();
    let scene = Scene::new(nodes, &links, zones)
        .robot("X", &["N0", "N1", "N2", "N3", "N4", "N5", "N6", "N7"])
        .idle("I", "N6")
        .legs("Y", &[(10, &["U", "N4", "V"])]);
    for reversed in [false, true] {
        let outcome = scene.run(reversed);
        assert!(outcome.clash.is_none(), "{outcome:#?}");
        assert!(
            outcome.finished.contains_key("Y"),
            "Y crosses: {outcome:#?}"
        );
        assert_eq!(
            outcome.stuck.keys().copied().collect::<Vec<_>>(),
            ["X"],
            "X waits for its way out: {outcome:#?}"
        );
    }
}

/// [`entry_pair`] with a wait node off `E1`, `W1`, and one off `E2`, `W2`,
/// each a spur with no way on: a robot there can only come back.
fn entry_pair_with_spurs(by_e1: bool, by_e2: bool) -> (Vec<RouteNode>, Vec<RouteLink>) {
    let (mut nodes, mut links) = entry_pair();
    if by_e1 {
        nodes.push(wait_at("W1", 0.0, 1.0));
        links.extend(two_way("E1W1", "E1", "W1"));
    }
    if by_e2 {
        nodes.push(wait_at("W2", 1.0, -1.0));
        links.extend(two_way("E2W2", "E2", "W2"));
    }
    (nodes, links)
}

/// TC-12: two robots sent at once from either end of a short lane, each with
/// the other's node next and no way round. One gives way to a wait node off
/// the lane, the other drives through, and the first takes its work up again
/// from the wait node. Where only one of them has a wait node, that one gives
/// way.
#[test]
fn facing_no_way_round() {
    for (by_e1, by_e2, aside) in [(false, true, "B"), (true, false, "A")] {
        let (nodes, links) = entry_pair_with_spurs(by_e1, by_e2);
        let scene = Scene::new(nodes, &links, Vec::new())
            .sent("A", &["E1", "E2", "G"])
            .sent("B", &["E2", "E1", "O"]);
        for reversed in [false, true] {
            let outcome = scene.run_whole(reversed);
            assert!(
                outcome.clash.is_none() && outcome.stuck.is_empty(),
                "{outcome:#?}"
            );
            assert_eq!(outcome.aside, BTreeSet::from([aside]), "{outcome:#?}");
            let other = if aside == "A" { "B" } else { "A" };
            assert_eq!(
                outcome.changes,
                [("gives_way".to_owned(), other.to_owned())],
                "{outcome:#?}"
            );
            assert_eq!(outcome.changed_cases, ["TC-12"], "{outcome:#?}");
        }
    }
}

/// TC-12 with both robots on their way to wait nodes, `G` and `O`: no order
/// would end the ring, so one gives way, once, to the wait node off its end of
/// the lane and stays there, and the other drives to its own.
#[test]
fn moves_to_wait_nodes_facing_no_way_round() {
    for (by_e1, by_e2, aside, at) in [(false, true, "B", "W2"), (true, false, "A", "W1")] {
        let (mut nodes, links) = entry_pair_with_spurs(by_e1, by_e2);
        for node in nodes.iter_mut().filter(|n| n.id == "G" || n.id == "O") {
            node.service_point = true;
        }
        let scene = Scene::new(nodes, &links, Vec::new())
            .sent_to_wait("A", &["E1", "E2", "G"])
            .sent_to_wait("B", &["E2", "E1", "O"]);
        for reversed in [false, true] {
            let outcome = scene.run_whole(reversed);
            assert!(
                outcome.clash.is_none() && outcome.stuck.is_empty(),
                "{outcome:#?}"
            );
            assert_eq!(
                outcome.cancels,
                BTreeMap::from([(aside, 1)]),
                "{outcome:#?}"
            );
            assert!(outcome.stood[aside].contains(at), "{outcome:#?}");
            let (other, own) = if aside == "A" { ("B", "O") } else { ("A", "G") };
            assert!(outcome.stood[other].contains(own), "{outcome:#?}");
        }
    }
}

/// TC-12 with no wait node: neither robot can give way, and the two wait for
/// each other in a ring, which the stall alarm names, for a person.
#[test]
fn facing_no_way_round_nor_aside() {
    let (nodes, links) = entry_pair();
    let scene = Scene::new(nodes, &links, Vec::new())
        .sent("A", &["E1", "E2", "G"])
        .sent("B", &["E2", "E1", "O"]);
    for reversed in [false, true] {
        let outcome = scene.run_whole(reversed);
        assert!(outcome.clash.is_none(), "{outcome:#?}");
        for name in ["A", "B"] {
            assert!(
                outcome.stuck[name].contains("in a ring of A,B"),
                "{outcome:#?}"
            );
        }
        assert_eq!(
            outcome.cases,
            BTreeMap::from([("A", "TC-12"), ("B", "TC-12")]),
            "{outcome:#?}"
        );
    }
}

/// TC-12 with a wait node for each: the robot that carries nothing gives way
/// to the laden one. On a site where a laden robot never gives way, the other
/// does; with the wait node by the laden one alone, neither moves.
#[test]
fn facing_the_laden_one_holds() {
    let (nodes, links) = entry_pair_with_spurs(true, true);
    for (laden, aside) in [("A", "B"), ("B", "A")] {
        for scene in [
            Scene::new(nodes.clone(), &links, Vec::new()),
            Scene::new(nodes.clone(), &links, Vec::new()).laden_holding(),
        ] {
            let scene = scene
                .sent("A", &["E1", "E2", "G"])
                .sent("B", &["E2", "E1", "O"])
                .laden(laden);
            for reversed in [false, true] {
                let outcome = scene.run_whole(reversed);
                assert!(
                    outcome.clash.is_none() && outcome.stuck.is_empty(),
                    "{outcome:#?}"
                );
                assert_eq!(outcome.aside, BTreeSet::from([aside]), "{outcome:#?}");
            }
        }
    }
    let (nodes, links) = entry_pair_with_spurs(false, true);
    for (laden_yield, cleared) in [(LadenYield::GivesWay, true), (LadenYield::Holds, false)] {
        let mut scene = Scene::new(nodes.clone(), &links, Vec::new())
            .sent("A", &["E1", "E2", "G"])
            .sent("B", &["E2", "E1", "O"])
            .laden("B");
        scene.laden_yield = laden_yield;
        for reversed in [false, true] {
            let outcome = scene.run_whole(reversed);
            assert!(outcome.clash.is_none(), "{outcome:#?}");
            assert_eq!(outcome.stuck.is_empty(), cleared, "{outcome:#?}");
        }
    }
}

/// A dead-end wait node `W` off `M`, `M` linked to `N`, and a plain hub `X`
/// linked to both, with a plain spur off each of `N` and `X` so that every
/// link between `M`, `N` and `X` is a lane of its own, as at a hub with
/// corners off it: the only wait node is a pocket whose mouth is a place
/// robots end their moves at.
fn pocket_with_a_hub() -> (Vec<RouteNode>, Vec<RouteLink>) {
    let nodes = vec![
        wait_at("W", -2.0, 0.0),
        at("M", 0.0, 0.0),
        at("N", 0.0, 2.0),
        at("X", 2.0, 1.0),
        at("P", -1.0, 3.0),
        at("Q", 3.0, 1.0),
    ];
    let mut links: Vec<RouteLink> = two_way("WM", "W", "M").into();
    links.extend(two_way("MN", "M", "N"));
    links.extend(two_way("NX", "N", "X"));
    links.extend(two_way("XM", "X", "M"));
    links.extend(two_way("NP", "N", "P"));
    links.extend(two_way("XQ", "X", "Q"));
    (nodes, links)
}

/// A robot in the pocket `W` sent out through its mouth `M` to `N` while
/// another at `N` is sent to `M`: each waits for the other's way. Kept off
/// the node the robot in the pocket stands on, the one at `N` would be
/// planned the same way again, so the two are a ring for giving way, and the
/// only wait node is the one the pocket's robot stands on. On a site that
/// lets robots step aside to plain nodes, one steps aside off both ways and both
/// get through; on one that keeps them to wait nodes, they wait for a person.
/// The same holds once the second stands idle at the mouth: it is moved
/// aside to a plain node, or the robot in the pocket waits.
#[test]
fn a_pocket_whose_mouth_is_another_s_end() {
    let (nodes, links) = pocket_with_a_hub();
    let scenes = |plain: bool| {
        let site = |scene: Scene| {
            if plain {
                scene
            } else {
                scene.aside_to_wait_nodes_only()
            }
        };
        [
            site(Scene::new(nodes.clone(), &links, Vec::new()))
                .sent("A", &["W", "M", "N"])
                .sent("B", &["N", "M"]),
            site(Scene::new(nodes.clone(), &links, Vec::new()))
                .sent("A", &["W", "M", "N"])
                .idle("B", "M"),
        ]
    };
    for reversed in [false, true] {
        for (i, scene) in scenes(true).into_iter().enumerate() {
            let outcome = scene.run_whole(reversed);
            assert!(
                outcome.clash.is_none() && outcome.stuck.is_empty(),
                "scene {i}: {outcome:#?}"
            );
            assert!(
                outcome
                    .stood
                    .values()
                    .flatten()
                    .any(|node| ["P", "Q", "X"].contains(&node.as_str())),
                "scene {i}: one stepped aside to a plain node: {outcome:#?}"
            );
        }
        for scene in scenes(false) {
            let outcome = scene.run_whole(reversed);
            assert!(outcome.clash.is_none(), "{outcome:#?}");
            assert!(outcome.stuck.contains_key("A"), "{outcome:#?}");
        }
    }
}

/// A robot sent from `Q` through the hub `X` to the pocket's mouth `M`, with
/// another idle at `X`, in its way. The only wait node, `W`, is reached
/// through `M` alone: moved there, the idle robot would hold the node the
/// other drives to, then be shut in once the other stands on it. On a site
/// that lets robots step aside to plain nodes it steps aside off the way
/// instead, and both are free; on one that keeps them to wait nodes, `W` is
/// still taken over the robot sent waiting for good.
#[test]
fn an_idle_robot_is_not_moved_aside_past_where_the_waiting_one_stops() {
    let (nodes, links) = pocket_with_a_hub();
    let scene = || {
        Scene::new(nodes.clone(), &links, Vec::new())
            .sent("B", &["Q", "X", "M"])
            .idle("A", "X")
    };
    for reversed in [false, true] {
        let outcome = scene().run_whole(reversed);
        assert!(
            outcome.clash.is_none() && outcome.stuck.is_empty(),
            "{outcome:#?}"
        );
        assert!(
            !outcome
                .stood
                .get("A")
                .is_some_and(|nodes| nodes.contains("W")),
            "stepped aside off the way, not past M: {outcome:#?}"
        );

        let outcome = scene().aside_to_wait_nodes_only().run_whole(reversed);
        assert!(outcome.clash.is_none(), "{outcome:#?}");
        assert!(!outcome.stuck.contains_key("B"), "{outcome:#?}");
    }
}

/// A ring of three robots at `A0`, `B0` and `C0` on a one-way ring, each
/// with the next one's node next and no way round, and a dead-end wait node
/// `W` off `A0`. The robot at `B0` set off from `W` and has driven past `A0`:
/// `W` is behind it. The robot at `A0` gives way to `W`, the only robot that
/// can reach it keeping off the others' nodes. With no word from the robot at
/// `B0` on how far it has got, `W` may still lie ahead of it, and no robot is
/// asked.
#[test]
fn a_wait_node_driven_past_is_no_robot_s_way_ahead() {
    let nodes = vec![
        at("A0", 0.0, 0.0),
        at("B0", 2.0, 0.0),
        at("C0", 1.0, 2.0),
        wait_at("W", -1.0, 0.0),
    ];
    let mut links = vec![
        link("A0B0", "A0", "B0"),
        link("B0C0", "B0", "C0"),
        link("C0A0", "C0", "A0"),
    ];
    links.extend(two_way("WA0", "W", "A0"));
    for says in [true, false] {
        let mut core = Scene::new(nodes.clone(), &links, Vec::new()).core();
        let mut ids = [Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4()];
        ids.sort_unstable();
        let [a, b, c] = ids;
        let robots = [
            (a, vec!["A0", "B0"], 0, (0.0, 0.0)),
            (b, vec!["W", "A0", "B0", "C0"], 2, (2.0 * STEP, 0.0)),
            (c, vec!["C0", "A0"], 0, (STEP, 2.0 * STEP)),
        ];
        let mut inputs = Vec::new();
        for (robot, route, until, place) in &robots {
            let (mission, task) = nav_mission_to(route.last().expect("a route"));
            core.submit_mission(mission).expect("an order");
            core.take_route(
                *robot,
                task,
                route.iter().map(|n| (*n).to_owned()).collect(),
                *place,
            );
            core.confirm_dispatch(task, *robot);
            core.releases.insert(
                *robot,
                RouteRelease {
                    task,
                    attempt: 1,
                    until: *until,
                    revision: 1,
                    floor: 0,
                    doors: Vec::new(),
                    short_since: None,
                    route_hash: String::new(),
                },
            );
            let mut report = handed_over(
                input(*robot, place.0, place.1, false),
                CONTRACT_VERSION,
                &[],
            );
            if says || *robot != b {
                report.route_next = Some(*until + 1);
                report.reported_executing = Some(task);
            }
            report.release = Some(ReleaseHeld::dispatched(
                u32::try_from(*until).unwrap_or(u32::MAX),
            ));
            inputs.push(report);
        }
        for (waiting, node, holder) in [(a, "B0", b), (b, "C0", c), (c, "A0", a)] {
            core.node_waits.insert(
                waiting,
                NodeWait {
                    node: node.to_owned(),
                    holders: vec![holder],
                    kind: WaitKind::Node,
                },
            );
        }
        core.find_wait_rings(&[]);
        let cancels = core.clear_the_way(&inputs);
        assert_eq!(core.no_way_round.len(), 3, "says {says}");
        if says {
            let [cancel] = cancels.as_slice() else {
                panic!("one robot gives way: {cancels:?}");
            };
            assert_eq!(cancel.robot_id, a);
        } else {
            assert!(cancels.is_empty(), "{cancels:?}");
        }
    }
}

/// Of a ring, the first asked to give way: the least urgent order, then one
/// that carries nothing, then the one that has waited less, then the lowest id.
#[test]
fn the_first_to_give_way() {
    use crate::order::OrderPriority::{High, Normal};
    let (low, high) = (Uuid::from_u128(1), Uuid::from_u128(2));
    let rank = |priority, laden, waited_ms, robot| YieldRank {
        priority,
        laden,
        waited_ms,
        robot,
    };
    assert!(rank(Normal, true, 9, high) < rank(High, false, 0, low));
    assert!(rank(Normal, false, 9, high) < rank(Normal, true, 0, low));
    assert!(rank(Normal, false, 0, high) < rank(Normal, false, 9, low));
    assert!(rank(Normal, false, 0, low) < rank(Normal, false, 0, high));
}

/// A task is as urgent as the order it works for; one of no order, such as a
/// drive to a charger, is as urgent as an order that names no priority.
#[test]
fn a_task_is_as_urgent_as_its_order() {
    let (nodes, links) = entry_pair();
    let mut core = Scene::new(nodes, &links, Vec::new()).core();
    let order = Order::new(
        OrderSource::OrderSimulator,
        OrderSpec::moving("G").with_priority(crate::order::OrderPriority::Urgent),
    );
    let missions = core.submit_order(order, "MES-7").expect("an order");
    let task = core
        .missions()
        .iter()
        .find(|m| m.id() == missions[0])
        .expect("its mission")
        .dag()
        .tasks()[0]
        .id()
        .as_uuid();
    assert_eq!(
        core.task_priority(task),
        crate::order::OrderPriority::Urgent
    );
    let (mission, own) = nav_mission_to("G");
    core.submit_mission(mission).expect("a mission");
    assert_eq!(core.task_priority(own), OrderSpec::moving("G").priority);
}

/// TC-13: a ring of four nodes, two one-link lanes joined by two one-way
/// links, with three robots on it each driving two nodes on round the ring.
/// The robot at `d` has `a` free next and the lane on from `a` to `b`, where a
/// robot stands that drives on by the other way: that one does not hold the
/// lane, so the first goes to `a` and the ring turns. Held short of `a` for
/// the robot at the lane's far end, each would wait for the next.
#[test]
fn ring_held_by_lane_end() {
    let nodes = vec![
        at("a", 0.0, 0.0),
        at("b", 2.0, 0.0),
        at("c", 2.0, 2.0),
        at("d", 0.0, 2.0),
    ];
    let mut links: Vec<RouteLink> = two_way("ab", "a", "b").into();
    links.extend(two_way("cd", "c", "d"));
    links.extend([link("bc", "b", "c"), link("da", "d", "a")]);
    let scene = Scene::new(nodes, &links, Vec::new())
        .robot("Rb", &["b", "c", "d"])
        .robot("Rc", &["c", "d", "a"])
        .robot("Rd", &["d", "a", "b"]);
    assert_clear(&scene);
}

/// Runs `scene` through whole ticks both ways round and asserts every order
/// is done and every robot stands.
fn assert_whole_clear(scene: &Scene) {
    for reversed in [false, true] {
        let outcome = scene.run_whole(reversed);
        assert!(
            outcome.clash.is_none() && outcome.stuck.is_empty(),
            "judged {}: {outcome:#?}",
            if reversed {
                "last to first"
            } else {
                "first to last"
            }
        );
    }
}

/// [`entry_pair`] with a way round the lane: `E1` off to `O`, on to `K`, and
/// on to `G`.
fn entry_pair_with_a_way_round() -> (Vec<RouteNode>, Vec<RouteLink>) {
    let (mut nodes, mut links) = entry_pair();
    nodes.push(at("K", 2.0, -1.0));
    links.extend([link("OK", "O", "K"), link("KG", "K", "G")]);
    (nodes, links)
}

/// TC-09: a robot finishes its work at one end of a short lane, `E2`, and
/// stands there with no wait node to go to; the other robot is sent to `G`,
/// past `E2`, once the first stands there. Its route goes round the lane.
#[test]
fn standing_at_lane_end() {
    let (nodes, links) = entry_pair_with_a_way_round();
    let scene = Scene::new(nodes, &links, Vec::new())
        .idle("B", "Q")
        .idle("A", "P")
        .order("B to E2", 0, "E2")
        .order("A to G", 10, "G");
    assert_whole_clear(&scene);
}

/// TC-09, the robot sent past `E2` while the other is still on its way there:
/// the lane is clear when its route is planned. Once the first stands at `E2`
/// with no way on and nowhere to be moved aside to, the second is sent round
/// it by `O`, at once or after the wait the site sets. The second comes in a
/// tick late, so the first order is the first robot's whichever is judged
/// first. The site keeps robots that step aside to wait nodes, of which
/// there are none: on one that lets them step aside to plain nodes, the
/// first is moved off `E2` instead and nothing waits for the reroute.
#[test]
fn standing_at_lane_end_planned_before() {
    let (nodes, links) = entry_pair_with_a_way_round();
    let scene = Scene::new(nodes, &links, Vec::new())
        .aside_to_wait_nodes_only()
        .idle("B", "Q")
        .idle_from("A", "P", 1)
        .order("B to E2", 0, "E2")
        .order("A to G", 1, "G");
    assert_whole_clear(&scene);
    assert_eq!(
        scene.run_whole(false).changes,
        [("robots".to_owned(), "B".to_owned())]
    );
    let scene = scene.rerouting_after(10);
    assert_whole_clear(&scene);
    let outcome = scene
        .rerouting_after(u64::from(PATIENCE) * 2)
        .run_whole(false);
    assert!(
        outcome.stuck.contains_key("A to G"),
        "still waiting past the bench's patience: {outcome:#?}"
    );
}

/// TC-07 through whole ticks, sent while the other robot is still on its way
/// to its end of the lane: one robot is sent from `Q` to `E2`, and another
/// from `S`, by `P`, to `E2` through the lane; the first, at `E2`, is sent to
/// `O` at any tick from its arrival on, while the second drives toward `E1`.
/// Let up to `E1`, the second would hold the lane one way and the first, sent
/// back through it before the second stood at `E1`, the other way, each
/// waiting for the other's node for good. Neither has a way round, or the
/// first has one off `E2`, by `G` on to `O`, to be sent round by.
#[test]
fn lane_end_swap_on_the_way() {
    let (mut nodes, mut links) = entry_pair();
    nodes.push(at("S", -2.0, 0.0));
    links.push(link("SP", "S", "P"));
    let mut round = links.clone();
    round.push(link("GO", "G", "O"));
    for links in [links, round] {
        for then in 2..10 {
            let scene = Scene::new(nodes.clone(), &links, Vec::new())
                .idle("B", "Q")
                .idle("A", "S")
                .order("B to E2", 0, "E2")
                .order("A to E2", 0, "E2")
                .order("B to O", then, "O");
            assert_whole_clear(&scene);
        }
    }
}

/// A robot at `E1` held by one standing at `E2` with no way on is sent round
/// by `O` once; the cancel is not sent twice while it is out, and is sent
/// again once it comes back undelivered, the robot still waiting there.
#[test]
fn an_undelivered_reroute_cancel_is_sent_again() {
    let (nodes, links) = entry_pair_with_a_way_round();
    let mut core = Scene::new(nodes, &links, Vec::new()).core();
    let (robot, blocker) = (Uuid::new_v4(), Uuid::new_v4());
    let (mission, task) = nav_mission_to("G");
    core.submit_mission(mission).expect("an order");
    core.take_route(
        robot,
        task,
        ["E1", "E2", "G"].map(str::to_owned).to_vec(),
        (0.0, 0.0),
    );
    core.confirm_dispatch(task, robot);
    core.node_waits.insert(
        robot,
        NodeWait {
            node: "E2".to_owned(),
            holders: vec![blocker],
            kind: WaitKind::Lane,
        },
    );
    let inputs = [
        input(robot, 0.0, 0.0, false),
        input(blocker, STEP, 0.0, true),
    ];
    let cancel = Interrupt::CancelTask { task_id: task };
    let cancels = |sent: &[InterruptIntent]| {
        sent.iter()
            .filter(|i| i.robot_id == robot && i.interrupt == cancel)
            .count()
    };
    let first = core.reroute_blocked(&inputs);
    assert_eq!(cancels(&first), 1, "{first:?}");
    let out = core.reroute_blocked(&inputs);
    assert_eq!(cancels(&out), 0, "not again while out: {out:?}");
    core.interrupt_undelivered(robot, &cancel);
    let again = core.reroute_blocked(&inputs);
    assert_eq!(cancels(&again), 1, "again once undelivered: {again:?}");
}

/// A wait node any robot may wait at.
fn wait_at(id: &str, x: f64, y: f64) -> RouteNode {
    RouteNode {
        service_point: true,
        wait_models: Vec::new(),
        ..at(id, x, y)
    }
}

/// TC-10 on a site that steps aside to wait nodes only, with none: the idle
/// robot on the one-way line stays, and the one sent past it waits.
#[test]
fn an_idle_blocker_with_nowhere_to_go_is_named() {
    let (nodes, links) = one_way_line("M", 4, 0.0, false);
    let outcome = Scene::new(nodes, &links, Vec::new())
        .aside_to_wait_nodes_only()
        .idle("B", "M2")
        .sent("A", &["M0", "M1", "M2", "M3"])
        .run_whole(false);
    assert_eq!(
        outcome.cases,
        BTreeMap::from([("A", "TC-10")]),
        "{outcome:#?}"
    );
}

/// TC-10: a robot finishes its work at `M2` on a one-way line while another
/// is already sent past it; the first goes to the wait node `W` beside the
/// line, off the other's way, and the other drives on. On a site where a robot
/// waits where its work ended, it is moved there once the other waits for it.
#[test]
fn idle_blocker() {
    let (mut nodes, mut links) = one_way_line("M", 4, 0.0, false);
    nodes.extend([at("S", 2.0, -1.0), wait_at("W", 2.0, 1.0)]);
    links.push(link("SM2", "S", "M2"));
    links.extend(two_way("M2W", "M2", "W"));
    let scene = Scene::new(nodes, &links, Vec::new())
        .idle("B", "S")
        .idle("A", "M0")
        .order("B to M2", 0, "M2")
        .order("A to M3", 1, "M3");
    assert_whole_clear(&scene);
    assert_whole_clear(&scene.staying());
}

/// A robot done with its work at `M3` on a one-way line finds the one wait
/// node its model may use, `W`, taken by an idle robot of another model that
/// may wait at `V` too. That one drives on to `V`, the first takes `W` once it
/// looks again, and the robot sent down the line behind it drives past. On this
/// site no robot steps aside to a plain node, so with `W` kept the line would
/// stay shut. See ADR-104.
#[test]
fn a_wait_node_is_freed_by_a_robot_that_can_wait_elsewhere() {
    let (mut nodes, mut links) = one_way_line("M", 6, 0.0, false);
    let wait_for = |id: &str, y: f64, models: &[&str]| RouteNode {
        wait_models: models.iter().map(|m| (*m).to_owned()).collect(),
        ..wait_at(id, 3.0, y)
    };
    nodes.extend([
        wait_for("W", 1.0, &["press", "lift"]),
        wait_for("V", 2.0, &["lift"]),
    ]);
    links.extend([
        link("M3W", "M3", "W"),
        link("WV", "W", "V"),
        link("VM5", "V", "M5"),
    ]);
    let scene = Scene::new(nodes, &links, Vec::new())
        .aside_to_wait_nodes_only()
        .idle("P", "M3")
        .of_model("P", "press")
        .idle("L", "W")
        .of_model("L", "lift")
        .sent("T", &["M0", "M1", "M2", "M3", "M4", "M5"]);
    for reversed in [false, true] {
        let outcome = scene.run_whole(reversed);
        assert!(
            outcome.clash.is_none() && outcome.stuck.is_empty(),
            "{outcome:#?}"
        );
        assert!(outcome.stood["L"].contains("V"), "{outcome:#?}");
        assert!(outcome.stood["P"].contains("W"), "{outcome:#?}");
    }
}

/// TC-11: on a site where a robot waits where its work ended, a robot comes
/// in idle at `M5`, on the way of one already sent down the line, and is
/// moved aside to the wait node `W` once that one waits for it; work for it
/// comes in at any tick about then, the tick it would be moved aside
/// included. Given the work, it takes it rather than being moved aside again,
/// tick after tick.
#[test]
fn push_livelock() {
    let (mut nodes, mut links) = one_way_line("M", 9, 0.0, false);
    nodes.extend([wait_at("W", 5.0, -1.0), at("X", 6.0, 1.0)]);
    links.extend(two_way("M5W", "M5", "W"));
    links.push(link("M6X", "M6", "X"));
    for work in 2..16 {
        let scene = Scene::new(nodes.clone(), &links, Vec::new())
            .staying()
            .idle("A", "M0")
            .idle_from("I", "M5", 1)
            .order("A to M8", 0, "M8")
            .order("I to X", work, "X");
        assert_whole_clear(&scene);
    }
}

/// A robot `X` comes to stand at `N3`, on the way already let on to `R`
/// driving down the line, as one put there or come back on the network does:
/// node holds keep a way from being let on past a robot, not one let on
/// already. The drive shadow pauses `R` short of it, and `R` stays paused for
/// as long as `X` stands there: four times as long as a hold that disagrees
/// with a report waits before it is sent again, and `R`, holding still as
/// told, is held by no traffic hold. Once `X` drives off to `D`, `R` drives
/// on. `X` comes in at any tick before `R` reaches `N3`, at tick 6, or after.
/// See ADR-103.
#[test]
fn a_body_put_on_a_way_let_on() {
    let (mut nodes, mut links) = one_way_line("N", 6, 0.0, false);
    nodes.push(at("D", 3.0, 1.0));
    links.push(link("N3D", "N3", "D"));
    let stands = u32::try_from(4 * HOLD_RESEND_EVERY_MS / DEFAULT_TICK_DT_MS).expect("ticks");
    for comes in 1..8 {
        let scene = Scene::new(nodes.clone(), &links, Vec::new())
            .bodied()
            .sent("R", &["N0", "N1", "N2", "N3", "N4", "N5"])
            .idle_from("X", "N3", comes)
            .order("X off", comes + stands, "D");
        for reversed in [false, true] {
            let outcome = scene.run_whole(reversed);
            assert!(
                outcome.clash.is_none() && outcome.stuck.is_empty(),
                "X in at {comes}: {outcome:#?}"
            );
            if comes < 6 {
                assert_eq!(
                    outcome.shadow_held,
                    BTreeMap::from([("R", BTreeSet::from(["X"]))]),
                    "X in at {comes}: {outcome:#?}"
                );
                assert!(
                    outcome.finished["R"] > comes + stands,
                    "R waits for X: {outcome:#?}"
                );
            }
        }
    }
}

/// [`entry_pair`] with a wait node `W` by `O`, three links from `E2` back
/// through the lane, and with `long_way`, a longer way to it on from `G`, by
/// `X` and `Y`.
fn entry_pair_with_a_wait_node(long_way: bool) -> (Vec<RouteNode>, Vec<RouteLink>) {
    let (mut nodes, mut links) = entry_pair();
    nodes.push(wait_at("W", 0.0, -2.0));
    links.push(link("OW", "O", "W"));
    if long_way {
        nodes.extend([at("X", 3.0, 0.0), at("Y", 3.0, -2.0)]);
        links.extend([
            link("GX", "G", "X"),
            link("XY", "X", "Y"),
            link("YW", "Y", "W"),
        ]);
    }
    (nodes, links)
}

/// TC-15: a robot on its way from `P` to `E1`, one end of a short lane, let
/// drive there with the lane next, is held short of `E2` by a robot just back
/// there idle from work in a dock off `E2`, as a robot ends dock work at the
/// entry node; its route ended in the dock, so it held no lane while it worked.
/// The idle one is moved aside to the wait node `W`. Its shortest way there
/// lies back through the lane past `E1`: on it, it would hold the lane against
/// the held robot, each waiting for the other. It is sent the longer way, on by
/// `G`, keeping off `E1`; with no such way it is not moved, and the held robot
/// is left to be sent round or to wait. A scene cannot stage it: bench robots
/// do not come back out of a dock.
#[test]
fn aside_through_the_waiter() {
    for long_way in [true, false] {
        let (nodes, links) = entry_pair_with_a_wait_node(long_way);
        let mut core = Scene::new(nodes, &links, Vec::new()).core();
        core.site.work_done = WorkDone::Stay;
        let (held, idle) = (Uuid::new_v4(), Uuid::new_v4());
        let (mission, task) = nav_mission_to("G");
        core.submit_mission(mission).expect("an order");
        let on_the_way = (-STEP / 2.0, 0.0);
        core.take_route(
            held,
            task,
            ["P", "E1", "E2", "G"].map(str::to_owned).to_vec(),
            on_the_way,
        );
        core.confirm_dispatch(task, held);
        core.releases.insert(
            held,
            RouteRelease {
                task,
                attempt: 1,
                until: 1,
                revision: 1,
                floor: 0,
                doors: Vec::new(),
                short_since: None,
                route_hash: String::new(),
            },
        );
        core.node_waits.insert(
            held,
            NodeWait {
                node: "E2".to_owned(),
                holders: vec![idle],
                kind: WaitKind::Node,
            },
        );
        let mut waiting = handed_over(
            input(held, on_the_way.0, on_the_way.1, false),
            CONTRACT_VERSION,
            &[],
        );
        waiting.route_next = Some(1);
        let inputs = [
            waiting,
            handed_over(input(idle, STEP, 0.0, true), CONTRACT_VERSION, &[]),
        ];
        core.push_idle_blockers(&inputs, &HashSet::new());
        let Some(aside) = core.wait_moves.get(&idle).cloned() else {
            assert!(!long_way, "moved aside the longer way");
            continue;
        };
        assert!(long_way, "not moved back through the lane: {aside:?}");
        assert_eq!(aside.node, "W");
        let sent = core.send_charged_to_wait(&inputs, &HashSet::new());
        let route = &sent
            .iter()
            .find(|d| d.robot_id == idle)
            .expect("sent")
            .spec
            .route;
        assert_eq!(route, &["E2", "G", "X", "Y", "W"].map(str::to_owned));
    }
}

/// Two robots at either end of the lane, each with the other's node next: the
/// one at `E1` has a way round by `O` and `K`, the one at `E2` none. The one
/// with a way is sent round, whichever comes first in the fleet's order, and
/// whether the two stand on their nodes or on the edge of the arrival radius,
/// where a robot halts on arriving.
#[test]
fn of_two_facing_the_one_with_a_way_round_is_sent_round() {
    let (nodes, links) = entry_pair_with_a_way_round();
    let mut ids = [Uuid::new_v4(), Uuid::new_v4()];
    ids.sort_unstable();
    let orders = [(ids[0], ids[1]), (ids[1], ids[0])];
    for ((round, stuck), off) in orders.into_iter().flat_map(|o| [(o, false), (o, true)]) {
        let mut core = Scene::new(nodes.clone(), &links, Vec::new()).core();
        // Stopped as each came within the arrival radius, each stands a hair
        // past it from its node.
        let edge = if off {
            core.world
                .as_ref()
                .expect("a world")
                .graph
                .node_arrival_radius()
                + 1e-9
        } else {
            0.0
        };
        let mut tasks = Vec::new();
        for (robot, route, target, place) in [
            (round, ["E1", "E2", "G"], "G", (0.0, 0.0)),
            (stuck, ["E2", "E1", "O"], "O", (STEP, 0.0)),
        ] {
            let (mission, task) = nav_mission_to(target);
            core.submit_mission(mission).expect("an order");
            core.take_route(robot, task, route.map(str::to_owned).to_vec(), place);
            core.confirm_dispatch(task, robot);
            tasks.push(task);
        }
        for (waiting, node, holder) in [(round, "E2", stuck), (stuck, "E1", round)] {
            core.node_waits.insert(
                waiting,
                NodeWait {
                    node: node.to_owned(),
                    holders: vec![holder],
                    kind: WaitKind::Lane,
                },
            );
        }
        core.find_wait_rings(&[]);
        let inputs = [
            input(round, -edge, 0.0, false),
            input(stuck, STEP + edge, 0.0, false),
        ];
        let sent = core.reroute_blocked(&inputs);
        let cancel = Interrupt::CancelTask { task_id: tasks[0] };
        assert!(
            sent.iter()
                .any(|i| i.robot_id == round && i.interrupt == cancel),
            "{sent:?}"
        );
    }
}

/// A robot that drives by releases, held short of `E2` by one standing there
/// with no way on, is sent round once it stands at `E1`, the node its release
/// ends at, never while it still drives the link from `P`: cancelled there, it
/// would stand on the link. See ADR-106.
#[test]
fn a_robot_driving_to_the_end_of_its_release_is_sent_round_once_it_stands_there() {
    let (nodes, links) = entry_pair_with_a_way_round();
    let mut core = Scene::new(nodes, &links, Vec::new()).core();
    let (round, stuck) = (Uuid::new_v4(), Uuid::new_v4());
    let (mission, task) = nav_mission_to("G");
    core.submit_mission(mission).expect("an order");
    core.take_route(
        round,
        task,
        ["P", "E1", "E2", "G"].map(str::to_owned).to_vec(),
        (-STEP / 2.0, 0.0),
    );
    core.confirm_dispatch(task, round);
    core.releases.insert(
        round,
        RouteRelease {
            task,
            attempt: 1,
            until: 1,
            revision: 1,
            floor: 0,
            doors: Vec::new(),
            short_since: None,
            route_hash: String::new(),
        },
    );
    let (mission, standing) = nav_mission_to("E2");
    core.submit_mission(mission).expect("an order");
    core.take_route(stuck, standing, vec!["E2".to_owned()], (STEP, 0.0));
    core.confirm_dispatch(standing, stuck);
    core.node_waits.insert(
        round,
        NodeWait {
            node: "E2".to_owned(),
            holders: vec![stuck],
            kind: WaitKind::Node,
        },
    );
    let at = |x: f64| {
        let mut robot = handed_over(input(round, x, 0.0, false), CONTRACT_VERSION, &[]);
        robot.route_next = Some(1);
        robot.release = Some(ReleaseHeld::dispatched(1));
        robot
    };
    let cancel = Interrupt::CancelTask { task_id: task };
    let sent_round = |sent: &[InterruptIntent]| {
        sent.iter()
            .any(|i| i.robot_id == round && i.interrupt == cancel)
    };

    let sent = core.reroute_blocked(&[at(-STEP / 2.0), input(stuck, STEP, 0.0, false)]);
    assert!(!sent_round(&sent), "not on the link: {sent:?}");
    let sent = core.reroute_blocked(&[at(0.0), input(stuck, STEP, 0.0, false)]);
    assert!(sent_round(&sent), "at the end of its release: {sent:?}");
}

/// TC-17: a robot at `E1` held by one standing at `E2` with no way on was sent
/// round a robot at `O` before, on the same task; that one has gone since. The
/// only way round `E2` lies by `O`: kept off still, the robot would have no way
/// round and wait for good, so it is sent round by `O`, keeping off `E2` alone.
#[test]
fn stale_way_round() {
    let (nodes, links) = entry_pair_with_a_way_round();
    let mut core = Scene::new(nodes, &links, Vec::new()).core();
    let (robot, blocker) = (Uuid::new_v4(), Uuid::new_v4());
    let (mission, task) = nav_mission_to("G");
    core.submit_mission(mission).expect("an order");
    core.take_route(
        robot,
        task,
        ["E1", "E2", "G"].map(str::to_owned).to_vec(),
        (0.0, 0.0),
    );
    core.confirm_dispatch(task, robot);
    core.reroutes.insert(task, off_at(&["O"]));
    core.node_waits.insert(
        robot,
        NodeWait {
            node: "E2".to_owned(),
            holders: vec![blocker],
            kind: WaitKind::Lane,
        },
    );
    let inputs = [
        input(robot, 0.0, 0.0, false),
        input(blocker, STEP, 0.0, true),
    ];
    let sent = core.reroute_blocked(&inputs);
    assert!(
        sent.iter()
            .any(|i| i.robot_id == robot && i.interrupt == Interrupt::CancelTask { task_id: task }),
        "{sent:?}"
    );
    assert_eq!(core.reroute_cancels.get(&task), Some(&off_at(&["E2"])));
}

/// A line `P` to `E` to `G`, and a dock off `E`: its contact node `D`, with a
/// link in from `E` and one back out to it.
fn dock_off_a_line() -> (Vec<RouteNode>, Vec<RouteLink>) {
    let nodes = vec![
        at("P", -1.0, 0.0),
        at("E", 0.0, 0.0),
        at("G", 1.0, 0.0),
        RouteNode {
            constraints: vec![node_constraint::DOCK.to_owned()],
            ..at("D", 0.0, 1.0)
        },
    ];
    let links = vec![
        link("PE", "P", "E"),
        link("EG", "E", "G"),
        link("ED", "E", "D"),
        link("DE", "D", "E"),
    ];
    (nodes, links)
}

/// TC-16: a robot let into the dock at `D` holds the dock's entry node `E`,
/// where its work ends: let drive in, at the contact node, and on its way back
/// out, when it says it has reached the route's last node and stands at no
/// node. A robot driving by on the line is held short of `E`, not let onto it
/// as the first comes back there.
#[test]
fn back_out_of_a_dock() {
    let (nodes, links) = dock_off_a_line();
    let mut core = Scene::new(nodes, &links, Vec::new()).core();
    let (docked, passing, task) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    core.take_route(
        docked,
        task,
        ["E", "D"].map(str::to_owned).to_vec(),
        (0.0, 0.0),
    );
    core.releases.insert(
        docked,
        RouteRelease {
            task,
            attempt: 1,
            until: 1,
            revision: 1,
            floor: 0,
            doors: Vec::new(),
            short_since: None,
            route_hash: String::new(),
        },
    );
    let by = ["P", "E", "G"].map(str::to_owned);
    for (why, (x, y), next) in [
        ("let drive in", (0.0, STEP / 2.0), 1),
        ("at the contact node", (0.0, STEP), 2),
        ("on its way back out", (0.0, STEP / 2.0), 2),
    ] {
        let mut robot = handed_over(input(docked, x, y, false), CONTRACT_VERSION, &[]);
        robot.route_next = Some(next);
        robot.reported_executing = Some(task);
        let progress: HashMap<Uuid, RouteProgress> = core
            .route_progress(&robot)
            .map(|p| (docked, p))
            .into_iter()
            .collect();
        let holds = core.node_holds(&[robot], &progress);
        let world = core.world.as_ref().expect("a world");
        let held = holds.first_held(&by, 0, 2, passing, world);
        assert!(
            held.as_ref()
                .is_some_and(|h| h.index == 1 && h.holders == [docked]),
            "{why}: {held:?}"
        );
    }
}

/// The line and dock of [`dock_off_a_line`] with a charger at `D`, and `robot`
/// charging there.
fn charging_off_a_line(robot: Uuid) -> (FleetCore, RobotInput) {
    let (nodes, links) = dock_off_a_line();
    let mut core = Scene::new(nodes, &links, Vec::new())
        .core()
        .with_charger(Box::new(probe_charger::StubCharger::new(
            "CHG",
            (0.0, STEP),
            7_000.0,
        )))
        .with_energy_policy(0.3, 0.9);
    let mut at_charger = input(robot, 0.0, STEP, true);
    at_charger.battery = 0.2;
    core.begin_tick(std::slice::from_ref(&at_charger));
    core.finish_tick();
    let cycle = core
        .charge_assignments
        .get_mut(&robot)
        .expect("a charge cycle");
    assert_eq!(cycle.dock_node.as_deref(), Some("D"));
    cycle.stage = ChargeStage::Charging;
    (core, at_charger)
}

/// A robot charging in the dock at `D` keeps the dock's entry node `E` clear
/// rather than holding it: a robot driving by on the line is let through `E`
/// but not stopped on it. While the charge ends and the robot still runs its
/// charge task, it holds `E` as any robot at work in a dock does. Once the
/// task is over and the robot stays on the contact with no route, as a robot
/// kept on its charger or stopped there does, it keeps `E` clear again: it
/// leaves only on the fleet's next move, which takes `E` by its release.
#[test]
fn a_robot_charging_in_a_dock_keeps_its_entry_node_clear() {
    let (charging, passing) = (Uuid::new_v4(), Uuid::new_v4());
    let (mut core, at_charger) = charging_off_a_line(charging);
    let by = ["P", "E", "G"].map(str::to_owned);
    {
        let holds = core.node_holds(std::slice::from_ref(&at_charger), &HashMap::new());
        let world = core.world.as_ref().expect("a world");
        let held = holds.first_held(&by, 0, 2, passing, world);
        assert!(held.is_none(), "{held:?}");
        let (end, kept) = holds.short_of_kept_clear(&by, 1, passing, 0);
        assert!(
            end == 0
                && kept
                    .as_ref()
                    .is_some_and(|h| h.index == 1 && h.holders == [charging]),
            "waits for the charging robot: {end} {kept:?}"
        );
        assert_eq!(
            holds.short_of_others(&by, 0, 2, passing, world),
            2,
            "through E"
        );
        assert_eq!(
            holds.short_of_others(&by, 0, 1, passing, world),
            0,
            "not on E"
        );
    }
    let cycle = core
        .charge_assignments
        .get_mut(&charging)
        .expect("a charge cycle");
    cycle.stage = ChargeStage::Releasing;
    let mut ending = at_charger.clone();
    ending.reported_executing = Some(cycle.charge_task);
    {
        let holds = core.node_holds(std::slice::from_ref(&ending), &HashMap::new());
        let world = core.world.as_ref().expect("a world");
        let held = holds.first_held(&by, 0, 2, passing, world);
        assert!(
            held.as_ref()
                .is_some_and(|h| h.index == 1 && h.holders == [charging]),
            "{held:?}"
        );
    }
    core.charge_assignments.remove(&charging);
    let holds = core.node_holds(std::slice::from_ref(&at_charger), &HashMap::new());
    let world = core.world.as_ref().expect("a world");
    let held = holds.first_held(&by, 0, 2, passing, world);
    assert!(held.is_none(), "stayed on the contact: {held:?}");
}

/// A one-way aisle `P`, `E1` to `E5`, `G`, with a charger's dock `D1` to `D5` off
/// each of the nodes between.
fn aisle_of_docks() -> (Vec<RouteNode>, Vec<RouteLink>) {
    let aisle = ["P", "E1", "E2", "E3", "E4", "E5", "G"];
    let mut nodes: Vec<RouteNode> = (0..7u8)
        .zip(aisle)
        .map(|(i, id)| at(id, f64::from(i), 0.0))
        .collect();
    let mut links: Vec<RouteLink> = aisle
        .windows(2)
        .map(|pair| link(&pair.concat(), pair[0], pair[1]))
        .collect();
    for (i, (entry, dock)) in (1..6u8).zip([
        ("E1", "D1"),
        ("E2", "D2"),
        ("E3", "D3"),
        ("E4", "D4"),
        ("E5", "D5"),
    ]) {
        nodes.push(RouteNode {
            constraints: vec![node_constraint::DOCK.to_owned()],
            ..at(dock, f64::from(i), 1.0)
        });
        links.push(link(&format!("{entry}{dock}"), entry, dock));
        links.push(link(&format!("{dock}{entry}"), dock, entry));
    }
    (nodes, links)
}

const AISLE: [&str; 7] = ["P", "E1", "E2", "E3", "E4", "E5", "G"];
const DOCKS: [&str; 5] = ["D1", "D2", "D3", "D4", "D5"];

/// TC-32: robots kept on their chargers keep the entry nodes in the aisle clear,
/// to be driven through but not stood on. A robot drives by however many of them
/// lie in a row, more than a release window is long, and one behind it too.
#[test]
fn a_robot_drives_by_a_row_of_occupied_chargers() {
    let (nodes, links) = aisle_of_docks();
    for occupied in 1..=DOCKS.len() {
        let mut scene = Scene::new(nodes.clone(), &links, Vec::new()).robot("A", &AISLE);
        for (name, dock) in ["C1", "C2", "C3", "C4", "C5"]
            .into_iter()
            .zip(DOCKS)
            .take(occupied)
        {
            scene = scene.idle(name, dock);
        }
        for reversed in [false, true] {
            let outcome = scene.run(reversed);
            assert!(
                outcome.clash.is_none() && outcome.stuck.is_empty(),
                "{occupied} in a row: {outcome:#?}"
            );
        }
    }
}

/// Nodes robots only pass, more in a row than a release window is long, are
/// driven through as the entry nodes of occupied chargers are.
#[test]
fn a_robot_drives_through_a_row_of_nodes_it_may_not_stop_on() {
    let (mut nodes, links) = aisle_of_docks();
    for node in nodes.iter_mut().filter(|n| n.id.starts_with('E')) {
        node.constraints = vec![node_constraint::NO_STOP.to_owned()];
    }
    assert_clear(&Scene::new(nodes, &links, Vec::new()).robot("A", &AISLE));
}

/// Two zones apart lie over a row of occupied chargers, with no node to stand on
/// between them: they are asked for as one, so a robot in the second holds
/// another short of the first, and one after the other drives by.
#[test]
fn zones_over_a_row_of_occupied_chargers_are_taken_as_one() {
    let (mut nodes, mut links) = aisle_of_docks();
    nodes.push(at("S", 4.0, -1.0));
    nodes.push(at("T", 4.0, -2.0));
    links.extend(two_way("E4S", "E4", "S"));
    links.extend(two_way("ST", "S", "T"));
    let zones = vec![columns("Z1", 1.5, 2.5), columns("Z2", 3.5, 4.5)];
    let mut scene = Scene::new(nodes, &links, zones)
        .robot("A", &AISLE)
        .legs("B", &[(6, &["S", "T"])]);
    for (name, dock) in [("C1", "D1"), ("C2", "D2"), ("C3", "D3"), ("C5", "D5")] {
        scene = scene.idle(name, dock);
    }
    let mut core = scene.core();
    let places = scene.places();
    let mut bots = scene.bots(false);
    for bot in &mut bots {
        bot.start(&mut core, &places, 0);
    }
    let inputs: Vec<RobotInput> = bots.iter().map(|bot| bot.report(&places)).collect();
    core.gate_traffic(&inputs);
    let a = bots.iter().find(|bot| bot.name == "A").expect("A").id;
    assert_eq!(core.releases[&a].until, 0, "Z2 is taken");
    assert_eq!(
        core.traffic_waits[&a]
            .iter()
            .map(|wait| wait.zone.as_str())
            .collect::<Vec<_>>(),
        ["Z1", "Z2"],
        "and A waits for both as one"
    );
}

/// Where `A`, on the aisle of [`aisle_of_docks`] with robots at the docks
/// `occupied` and one idle at each node of `idle`, is let drive to on the first
/// tick, and the zones it waits for.
fn first_let_on(
    (nodes, links, zones): (Vec<RouteNode>, Vec<RouteLink>, Vec<Zone>),
    route: &[&'static str],
    occupied: &[(&'static str, &'static str)],
) -> (usize, Vec<String>) {
    let mut scene = Scene::new(nodes, &links, zones).robot("A", route);
    for (name, node) in occupied {
        scene = scene.idle(name, node);
    }
    let mut core = scene.core();
    let places = scene.places();
    let mut bots = scene.bots(false);
    for bot in &mut bots {
        bot.start(&mut core, &places, 0);
    }
    let inputs: Vec<RobotInput> = bots.iter().map(|bot| bot.report(&places)).collect();
    core.gate_traffic(&inputs);
    let a = bots.iter().find(|bot| bot.name == "A").expect("A").id;
    let waits = core.traffic_waits.get(&a).into_iter().flatten();
    (
        core.releases[&a].until,
        waits.map(|wait| wait.zone.clone()).collect(),
    )
}

/// The first node past a row to stand on, `E5`, is no way out of a zone the row
/// leads through: the link on from it enters that zone again, and past there
/// another zone, taken by a robot off the way. Let on past `E5` for the first,
/// the robot asks for the second too.
#[test]
fn a_way_out_past_a_row_asks_for_every_zone_it_enters() {
    let (mut nodes, mut links) = aisle_of_docks();
    nodes.push(at("H", 7.0, 0.0));
    links.push(link("GH", "G", "H"));
    nodes.push(at("S", 5.7, -5.0));
    nodes.push(at("T", 5.7, -7.0));
    links.extend(two_way("ST", "S", "T"));
    // Over `E4`, and again over the link from `E5` to `G`, joined off the aisle.
    let mut twice = columns("Z1", 3.5, 5.4);
    twice.polygon.vertices = [
        (3.5, 0.5),
        (4.5, 0.5),
        (4.5, -2.0),
        (5.2, -2.0),
        (5.2, 0.5),
        (5.4, 0.5),
        (5.4, -3.0),
        (3.5, -3.0),
    ]
    .map(|(x, y)| [x * STEP, y * STEP])
    .to_vec();
    let mut apart = columns("Z2", 5.6, 5.8);
    apart.polygon.vertices = [(5.6, 0.5), (5.8, 0.5), (5.8, -6.0), (5.6, -6.0)]
        .map(|(x, y)| [x * STEP, y * STEP])
        .to_vec();
    let docked = [("C1", "D1"), ("C2", "D2"), ("C3", "D3"), ("C4", "D4")];
    let route = ["P", "E1", "E2", "E3", "E4", "E5", "G", "H"];
    let world = || {
        (
            nodes.clone(),
            links.clone(),
            vec![twice.clone(), apart.clone()],
        )
    };
    let mut taken = docked.to_vec();
    taken.push(("B", "S"));
    assert_eq!(
        first_let_on(world(), &route, &taken),
        (0, vec!["Z1".to_owned(), "Z2".to_owned()])
    );
    assert_eq!(first_let_on(world(), &route, &docked), (6, Vec::new()));
}

/// The same crossing off a row: `W` past the zone is no way out of it, and the
/// way on from there enters another zone beyond the window's end.
#[test]
fn a_way_out_past_the_window_asks_for_every_zone_it_enters() {
    let aisle = ["A0", "A1", "A2", "A3", "A4"];
    let mut nodes: Vec<RouteNode> = (0..5u8)
        .zip(aisle)
        .map(|(i, id)| at(id, f64::from(i), 0.0))
        .collect();
    nodes.push(at("S", 3.7, -5.0));
    nodes.push(at("T", 3.7, -7.0));
    let mut links: Vec<RouteLink> = aisle
        .windows(2)
        .map(|pair| link(&pair.concat(), pair[0], pair[1]))
        .collect();
    links.extend(two_way("ST", "S", "T"));
    let mut twice = columns("Z1", 1.5, 3.4);
    twice.polygon.vertices = [
        (1.5, 0.5),
        (2.5, 0.5),
        (2.5, -2.0),
        (3.2, -2.0),
        (3.2, 0.5),
        (3.4, 0.5),
        (3.4, -3.0),
        (1.5, -3.0),
    ]
    .map(|(x, y)| [x * STEP, y * STEP])
    .to_vec();
    let mut apart = columns("Z2", 3.6, 3.8);
    apart.polygon.vertices = [(3.6, 0.5), (3.8, 0.5), (3.8, -6.0), (3.6, -6.0)]
        .map(|(x, y)| [x * STEP, y * STEP])
        .to_vec();
    let world = || {
        (
            nodes.clone(),
            links.clone(),
            vec![twice.clone(), apart.clone()],
        )
    };
    assert_eq!(
        first_let_on(world(), &aisle, &[("B", "S")]),
        (1, vec!["Z1".to_owned(), "Z2".to_owned()])
    );
    assert_eq!(first_let_on(world(), &aisle, &[]), (4, Vec::new()));
}

/// A row kept clear by robots on their chargers runs on into nodes robots only
/// pass, and its end is held: pulled back off the latter, the robot is not let
/// onto the former either.
#[test]
fn a_robot_held_past_a_mixed_row_stands_on_none_of_it() {
    let (mut nodes, links) = aisle_of_docks();
    for node in &mut nodes {
        if ["E4", "E5"].contains(&node.id.as_str()) {
            node.constraints = vec![node_constraint::NO_STOP.to_owned()];
        }
    }
    let taken = [("C1", "D1"), ("C2", "D2"), ("C3", "D3"), ("B", "G")];
    assert_eq!(
        first_let_on((nodes, links, Vec::new()), &AISLE, &taken),
        (0, Vec::new())
    );
}

/// The first node past a row to stand on lies inside the second of two zones
/// apart, and that zone's way out is held: the robot goes into neither.
#[test]
fn a_row_ending_inside_a_zone_is_not_entered_while_the_way_out_is_held() {
    let (nodes, links) = aisle_of_docks();
    // Over the aisle alone: a robot in a dock stands in neither.
    let zones = [("Z1", 1.5, 2.5), ("Z2", 4.6, 5.5)].map(|(id, from, to)| {
        let mut zone = columns(id, from, to);
        zone.polygon.vertices = [(from, -0.5), (to, -0.5), (to, 0.5), (from, 0.5)]
            .map(|(x, y)| [x * STEP, y * STEP])
            .to_vec();
        zone
    });
    let docked = [("C1", "D1"), ("C2", "D2"), ("C3", "D3"), ("C4", "D4")];
    let mut taken = docked.to_vec();
    taken.push(("B", "G"));
    let world = || (nodes.clone(), links.clone(), zones.to_vec());
    assert_eq!(first_let_on(world(), &AISLE, &taken).0, 0);
    assert_eq!(first_let_on(world(), &AISLE, &docked).0, 6);
}

/// A robot let on past the row's end, `G`, and leaving clear of the zone bars the
/// way through the row all the same: the robot behind it could wait nowhere on
/// the row, so it asks for no zone, and `B` crosses that zone off the row.
#[test]
fn a_robot_waits_short_of_a_row_for_one_leaving_its_end() {
    let (mut nodes, mut links) = aisle_of_docks();
    nodes.extend([
        at("G0", 6.0, 1.0),
        at("H", 7.0, 0.0),
        at("I", 8.0, 0.0),
        at("B0", 3.0, -2.0),
        at("B1", 3.0, -1.0),
        at("B2", 4.0, -1.0),
        at("B3", 4.0, -2.0),
    ]);
    links.extend([
        link("G0G", "G0", "G"),
        link("GH", "G", "H"),
        link("HI", "H", "I"),
        link("B01", "B0", "B1"),
        link("B12", "B1", "B2"),
        link("B23", "B2", "B3"),
    ]);
    let docked = [
        ("C1", "D1"),
        ("C2", "D2"),
        ("C3", "D3"),
        ("C4", "D4"),
        ("C5", "D5"),
    ];
    let mut zone = columns("Z", 0.5, 5.5);
    zone.polygon.vertices = [(0.5, -1.5), (5.5, -1.5), (5.5, 0.5), (0.5, 0.5)]
        .map(|(x, y)| [x * STEP, y * STEP])
        .to_vec();
    let mut scene = Scene::new(nodes, &links, vec![zone]).robot("H", &["G0", "G", "H", "I"]);
    for (name, node) in docked {
        scene = scene.idle(name, node);
    }
    let scene = scene
        .robot("A", &["P", "E1", "E2", "E3", "E4", "E5", "G", "H"])
        .robot("B", &["B0", "B1", "B2", "B3"]);
    let mut core = scene.core();
    let places = scene.places();
    let mut bots = scene.bots(false);
    for bot in &mut bots {
        bot.start(&mut core, &places, 0);
    }
    let inputs: Vec<RobotInput> = bots.iter().map(|bot| bot.report(&places)).collect();
    let id = |name: &str| bots.iter().find(|bot| bot.name == name).expect(name).id;
    let (a, h) = (id("A"), id("H"));
    core.gate_traffic(&inputs[..1]);
    core.gate_traffic(&inputs);
    assert!(core.releases[&h].until > 1, "let on past `G`");
    assert_eq!(core.releases[&a].until, 0);
    assert_eq!(core.node_waits[&a].holders, [h]);
    assert_eq!(core.releases[&id("B")].until, 3, "through the zone");
}

/// A robot that would not set off asks for no zone: called back it is let no
/// further, and `C`, let on across its way short of the zone, holds it where it
/// is. The zone it would have been granted goes to the robot behind it the same
/// tick.
#[test]
fn a_robot_that_would_not_set_off_keeps_no_zone_from_another() {
    let nodes = vec![
        at("A1", 0.0, 0.0),
        at("A2", 1.0, 0.0),
        at("A3", 2.0, 0.0),
        at("B1", 0.0, 1.2),
        at("B2", 1.0, 1.2),
        at("B3", 2.0, 1.2),
        at("C1", 0.25, 0.55),
        at("C2", 0.25, -0.8),
    ];
    let links = [
        two_way("A12", "A1", "A2"),
        two_way("A23", "A2", "A3"),
        two_way("B12", "B1", "B2"),
        two_way("B23", "B2", "B3"),
        two_way("C12", "C1", "C2"),
    ]
    .concat();
    for (called_back, across) in [(false, false), (true, false), (false, true)] {
        let mut scene = Scene::new(nodes.clone(), &links, vec![columns("Z", 0.5, 1.5)]).bodied();
        if across {
            scene = scene.robot("C", &["C1", "C2"]);
        }
        let scene = scene
            .robot("A", &["A1", "A2", "A3"])
            .robot("B", &["B1", "B2", "B3"]);
        let mut core = scene.core();
        let places = scene.places();
        let mut bots = scene.bots(false);
        for bot in &mut bots {
            bot.start(&mut core, &places, 0);
        }
        let id = |name: &str| bots.iter().find(|bot| bot.name == name).expect(name).id;
        let (a, b) = (id("A"), id("B"));
        if called_back {
            core.calling_back.insert(a, Uuid::new_v4());
        }
        let inputs: Vec<RobotInput> = bots.iter().map(|bot| bot.report(&places)).collect();
        if across {
            core.gate_traffic(&inputs[..1]);
        }
        core.gate_traffic(&inputs);
        let let_on = (core.releases[&a].until, core.releases[&b].until);
        if across {
            assert!(
                matches!(core.node_waits[&a].kind, WaitKind::Shadow(_)),
                "{:?}",
                core.node_waits
            );
        }
        let held = called_back || across;
        assert_eq!(
            let_on,
            if held { (0, 2) } else { (2, 0) },
            "called back {called_back}, a robot across {across}"
        );
    }
}

/// A robot leaves its charger into an aisle whose next chargers are all
/// occupied: it drives by them rather than stand on its own entry node.
#[test]
fn a_robot_leaves_its_charger_past_a_row_of_occupied_ones() {
    let (nodes, links) = aisle_of_docks();
    let scene = Scene::new(nodes, &links, Vec::new())
        .robot("A", &["D1", "E1", "E2", "E3", "E4", "E5", "G"])
        .idle("C2", "D2")
        .idle("C3", "D3")
        .idle("C4", "D4")
        .idle("C5", "D5");
    assert_clear(&scene);
}

/// With a robot standing past the row, no node of it is let to one that would
/// have to stop there: it waits short of the first.
#[test]
fn a_row_of_occupied_chargers_is_not_entered_while_its_end_is_held() {
    let (nodes, links) = aisle_of_docks();
    let outcome = Scene::new(nodes, &links, Vec::new())
        .robot("A", &AISLE)
        .idle("B", "G")
        .idle("C1", "D1")
        .idle("C2", "D2")
        .idle("C3", "D3")
        .idle("C4", "D4")
        .run(false);
    assert!(outcome.clash.is_none(), "{outcome:#?}");
    // E5 has no robot at its dock: the row ends there and A may stand on it.
    assert!(
        outcome
            .stuck
            .get("A")
            .is_some_and(|at| at.starts_with("at E5")),
        "{outcome:#?}"
    );
    let outcome = {
        let (nodes, links) = aisle_of_docks();
        let mut scene = Scene::new(nodes, &links, Vec::new())
            .robot("A", &AISLE)
            .idle("B", "G");
        for (name, dock) in ["C1", "C2", "C3", "C4", "C5"].into_iter().zip(DOCKS) {
            scene = scene.idle(name, dock);
        }
        scene.run(false)
    };
    assert!(outcome.clash.is_none(), "{outcome:#?}");
    assert!(
        outcome
            .stuck
            .get("A")
            .is_some_and(|at| at.starts_with("at P")),
        "{outcome:#?}"
    );
}

/// Since when a charge's end is held goes with the charge, however it ends: the
/// next one held is logged by its own time.
#[test]
fn how_long_a_charge_is_held_goes_with_the_charge() {
    let charging = Uuid::new_v4();
    let (mut core, _) = charging_off_a_line(charging);
    core.back_out_held_since.insert(charging, 0);
    core.end_charge_cycle(charging);
    assert!(core.back_out_held_since.is_empty());
}

/// A charge at its target is ended only once no other robot holds the dock's
/// entry node `E`: ended, the robot backs out onto it on its own. While a
/// robot let drive through `E` holds it, the charge goes on.
#[test]
fn a_charge_at_its_target_ends_once_the_entry_node_is_free() {
    let (charging, passing, task) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    let (mut core, mut at_charger) = charging_off_a_line(charging);
    at_charger.battery = 0.95;
    let charge_task = core.charge_assignments[&charging].charge_task;
    let ends = |d: &TickDecision| {
        d.interrupts.iter().any(|i| {
            i.robot_id == charging
                && i.interrupt
                    == Interrupt::CancelTask {
                        task_id: charge_task,
                    }
        })
    };
    core.take_route(
        passing,
        task,
        ["P", "E", "G"].map(str::to_owned).to_vec(),
        (-STEP, 0.0),
    );
    core.releases.insert(
        passing,
        RouteRelease {
            task,
            attempt: 1,
            until: 2,
            revision: 1,
            floor: 0,
            doors: Vec::new(),
            short_since: None,
            route_hash: String::new(),
        },
    );
    let mut by = handed_over(
        input(passing, -STEP / 2.0, 0.0, false),
        CONTRACT_VERSION,
        &[],
    );
    by.route_next = Some(1);
    by.reported_executing = Some(task);
    let d = core.begin_tick(&[at_charger.clone(), by]);
    core.finish_tick();
    assert!(!ends(&d), "held while a robot drives through E");
    assert_eq!(
        core.charge_assignments[&charging].stage,
        ChargeStage::Charging
    );

    core.clear_route(passing);
    core.releases.remove(&passing);
    let gone = input(passing, STEP, 0.0, true);
    let d = core.begin_tick(&[at_charger, gone]);
    core.finish_tick();
    assert!(ends(&d), "ended once E is free: {:?}", d.interrupts);
}

/// A robot driving `P`, `E`, `D`, `G` through a dock is held short of its
/// contact node `D` by one standing there with no way on and no port work. It
/// is sent round by `O`, keeping off the dock's entry node `E` as well as `D`:
/// the one in the dock comes back out at `E`, and a way round through `E`
/// would wait there until it does.
#[test]
fn a_way_round_a_robot_in_a_dock_keeps_off_the_entry_node() {
    let (mut nodes, mut links) = dock_off_a_line();
    nodes.push(at("O", 0.0, -1.0));
    links.extend([
        link("DG", "D", "G"),
        link("PO", "P", "O"),
        link("OG", "O", "G"),
    ]);
    let mut core = Scene::new(nodes, &links, Vec::new()).core();
    let (round, worker) = (Uuid::new_v4(), Uuid::new_v4());
    let (mission, task) = nav_mission_to("G");
    core.submit_mission(mission).expect("an order");
    core.take_route(
        round,
        task,
        ["P", "E", "D", "G"].map(str::to_owned).to_vec(),
        (-STEP, 0.0),
    );
    core.confirm_dispatch(task, round);
    let (mission, work) = nav_mission_to("D");
    core.submit_mission(mission).expect("an order");
    core.take_route(
        worker,
        work,
        ["E", "D"].map(str::to_owned).to_vec(),
        (0.0, 0.0),
    );
    core.confirm_dispatch(work, worker);
    core.node_waits.insert(
        round,
        NodeWait {
            node: "D".to_owned(),
            holders: vec![worker],
            kind: WaitKind::Node,
        },
    );
    let sent = core.reroute_blocked(&[
        input(round, -STEP, 0.0, false),
        input(worker, 0.0, STEP, false),
    ]);
    assert!(
        sent.iter()
            .any(|i| i.robot_id == round && i.interrupt == Interrupt::CancelTask { task_id: task }),
        "{sent:?}"
    );
    assert_eq!(core.reroute_cancels.get(&task), Some(&off_at(&["D", "E"])));
}

/// The robot in the dock at `D` of
/// [`a_way_round_a_robot_in_a_dock_keeps_off_the_entry_node`] works
/// the port there: it comes back out once its work ends, so the robot held
/// short of `D` waits behind it rather than going a long way round. Stopped
/// by a fault, it would stand there for good, and the robot is sent round.
#[test]
fn a_robot_at_work_at_a_port_is_waited_behind_not_sent_round() {
    let (mut nodes, mut links) = dock_off_a_line();
    nodes.push(at("O", 0.0, -1.0));
    links.extend([
        link("DG", "D", "G"),
        link("PO", "P", "O"),
        link("OG", "O", "G"),
    ]);
    let scene = Scene::new(nodes, &links, Vec::new());
    let mut core = scene.core();
    let port = probe_world::Port {
        enabled: true,
        id: "PD".to_owned(),
        label: None,
        node_id: "D".to_owned(),
        level: None,
        direction: probe_world::PortDirection::default(),
        equip_id: None,
        direct_comm: None,
        comm_id: None,
        workspace: None,
        contact_offset: None,
        senses_payload: false,
    };
    core.set_world_with_ports(scene.graph.clone(), Vec::new(), &[port]);
    let (round, worker) = (Uuid::new_v4(), Uuid::new_v4());
    let (mission, task) = nav_mission_to("G");
    core.submit_mission(mission).expect("an order");
    core.take_route(
        round,
        task,
        ["P", "E", "D", "G"].map(str::to_owned).to_vec(),
        (-STEP, 0.0),
    );
    core.confirm_dispatch(task, round);
    let (mission, work) = nav_mission_to("PD");
    core.submit_mission(mission).expect("an order");
    core.take_route(
        worker,
        work,
        ["E", "D"].map(str::to_owned).to_vec(),
        (0.0, 0.0),
    );
    core.confirm_dispatch(work, worker);
    core.node_waits.insert(
        round,
        NodeWait {
            node: "D".to_owned(),
            holders: vec![worker],
            kind: WaitKind::Node,
        },
    );
    let sent_round = |sent: &[InterruptIntent]| {
        sent.iter()
            .any(|i| i.robot_id == round && i.interrupt == Interrupt::CancelTask { task_id: task })
    };

    let at_work = input(worker, 0.0, STEP, false);
    let sent = core.reroute_blocked(&[input(round, -STEP, 0.0, false), at_work.clone()]);
    assert!(!sent_round(&sent), "waits behind the work: {sent:?}");
    let stopped = RobotInput {
        reported_fault: RobotFaultState::EmergencyStop,
        ..at_work
    };
    let sent = core.reroute_blocked(&[input(round, -STEP, 0.0, false), stopped]);
    assert!(sent_round(&sent), "sent round one stopped: {sent:?}");
}

/// A dock off `E` (contact node `D`) that robots come to one way from `Q`,
/// and a lane `E`, `X`, `Y` from its entry node, come into one way from `Z`.
fn dock_at_a_lane_end() -> (Vec<RouteNode>, Vec<RouteLink>) {
    let nodes = vec![
        at("Q", -1.0, 0.0),
        at("E", 0.0, 0.0),
        at("X", 1.0, 0.0),
        at("Y", 2.0, 0.0),
        at("Z", 3.0, 0.0),
        RouteNode {
            constraints: vec![node_constraint::DOCK.to_owned()],
            ..at("D", 0.0, 1.0)
        },
    ];
    let mut links = vec![
        link("QE", "Q", "E"),
        link("ED", "E", "D"),
        link("DE", "D", "E"),
        link("ZY", "Z", "Y"),
    ];
    links.extend(two_way("EX", "E", "X"));
    links.extend(two_way("XY", "X", "Y"));
    (nodes, links)
}

/// A robot let into the dock and one let into the lane at its entry node, in
/// the same tick, neither holding the lane before: whichever is judged first,
/// the other is held. Let into the
/// dock, a robot holds the lanes round the entry node it comes back out to
/// for the robots judged after it; held short of it while another drives the
/// lane toward it, it waits short of the entry node, not on it; one already
/// there is let in, and holds the lanes round it from before, so the other
/// waits short of the lane, not in it for the node the robot comes back out
/// to.
#[test]
fn a_robot_let_into_a_dock_and_one_into_the_lane_at_its_entry() {
    let (nodes, links) = dock_at_a_lane_end();
    let scene = Scene::new(nodes.clone(), &links, Vec::new())
        .robot("docked", &["Q", "E", "D"])
        .robot("passing", &["Z", "Y", "X"]);
    let at_entry = Scene::new(nodes, &links, Vec::new())
        .robot("docked", &["E", "D"])
        .robot("passing", &["Z", "Y", "X", "E"]);
    // How far each of the docked and the passing robot is let go, with the
    // docked one judged first and then last.
    for (scene, docked_first, docked_last) in [(scene, (2, 0), (0, 2)), (at_entry, (1, 0), (1, 0))]
    {
        let places = scene.places();
        for reversed in [false, true] {
            let mut core = scene.core();
            let mut bots = scene.bots(reversed);
            for bot in &mut bots {
                assert!(bot.start(&mut core, &places, 0));
            }
            let inputs: Vec<_> = bots.iter().map(|bot| bot.report(&places)).collect();
            core.gate_traffic(&inputs);
            let until = |name: &str| {
                let bot = bots.iter().find(|bot| bot.name == name).expect("a robot");
                core.releases[&bot.id].until
            };
            assert_eq!(
                (until("docked"), until("passing")),
                if reversed { docked_last } else { docked_first },
                "docked from {}, judged first: {}",
                bots.iter()
                    .find(|bot| bot.name == "docked")
                    .expect("a robot")
                    .at,
                bots[0].name
            );
        }
    }
}

/// As [`a_robot_let_into_a_dock_and_one_into_the_lane_at_its_entry`], with
/// the docked robot coming from further off: its first window ends at the
/// entry node `E`, short of the contact node, and the next reaches the contact
/// node with the robot not yet at `E`. The entry node is judged when the
/// window first reaches it, so whichever is judged first, the other is held,
/// and still so the next tick.
#[test]
fn a_dock_entry_is_judged_before_the_window_reaches_its_contact_node() {
    let (mut nodes, mut links) = dock_at_a_lane_end();
    nodes.extend([at("Q0", -3.0, 0.0), at("Q1", -2.0, 0.0)]);
    links.extend([link("Q0Q1", "Q0", "Q1"), link("Q1Q", "Q1", "Q")]);
    let scene = Scene::new(nodes, &links, Vec::new())
        .robot("docked", &["Q0", "Q1", "Q", "E", "D"])
        .robot("passing", &["Z", "Y", "X"]);
    let places = scene.places();
    // How far each of the docked and the passing robot is let go on the first
    // tick and then on the next, with the docked one judged first and last.
    let docked_first = [(3, 0), (4, 0)];
    let docked_last = [(2, 2), (2, 2)];
    for reversed in [false, true] {
        let mut core = scene.core();
        let mut bots = scene.bots(reversed);
        for bot in &mut bots {
            assert!(bot.start(&mut core, &places, 0));
        }
        let id = |name: &str| {
            bots.iter()
                .find(|bot| bot.name == name)
                .expect("a robot")
                .id
        };
        let (docked, passing) = (id("docked"), id("passing"));
        let mut inputs: Vec<_> = bots.iter().map(|bot| bot.report(&places)).collect();
        let want = if reversed { docked_last } else { docked_first };
        for (tick, want) in want.into_iter().enumerate() {
            if tick == 1 {
                let input = inputs
                    .iter_mut()
                    .find(|input| input.robot_id == docked)
                    .expect("an input");
                input.position = places["Q1"];
                input.route_next = Some(2);
            }
            core.gate_traffic(&inputs);
            assert_eq!(
                (core.releases[&docked].until, core.releases[&passing].until),
                want,
                "tick {tick}, judged first: {}",
                bots[0].name
            );
        }
    }
}

/// A robot held short of `E2` by one on its way aside that waits in turn for
/// the robot's own node is sent round by `O`: on its way aside or not, that
/// one moves only once the robot has gone.
#[test]
fn a_robot_held_by_one_moving_aside_round_a_ring_is_sent_round() {
    let (nodes, links) = entry_pair_with_a_way_round();
    let mut core = Scene::new(nodes, &links, Vec::new()).core();
    let (robot, aside) = (Uuid::new_v4(), Uuid::new_v4());
    let (mission, task) = nav_mission_to("G");
    core.submit_mission(mission).expect("an order");
    core.take_route(
        robot,
        task,
        ["E1", "E2", "G"].map(str::to_owned).to_vec(),
        (0.0, 0.0),
    );
    core.confirm_dispatch(task, robot);
    core.wait_moves.insert(
        aside,
        ParkMove {
            task: Uuid::new_v4(),
            node: "W".to_owned(),
            accepted: true,
            keeps_off_ends: false,
            aside: false,
        },
    );
    for (waiting, node, holder) in [(robot, "E2", aside), (aside, "E1", robot)] {
        core.node_waits.insert(
            waiting,
            NodeWait {
                node: node.to_owned(),
                holders: vec![holder],
                kind: WaitKind::Lane,
            },
        );
    }
    core.find_wait_rings(&[]);
    let inputs = [
        input(robot, 0.0, 0.0, false),
        input(aside, STEP, 0.0, false),
    ];
    let sent = core.reroute_blocked(&inputs);
    assert!(
        sent.iter()
            .any(|i| i.robot_id == robot && i.interrupt == Interrupt::CancelTask { task_id: task }),
        "{sent:?}"
    );
}

/// A one-way ring of three nodes, `a` to `b` to `c` and back to `a`, each with
/// a place off it reached only from the next node: `Ta` from `b`, `Tb` from
/// `c`, `Tc` from `a`. From each node in `round`, a longer way to its place
/// keeps off the next node.
fn ring_of_three(round: &[&str]) -> (Vec<RouteNode>, Vec<RouteLink>) {
    let mut nodes = vec![
        at("a", 0.0, 0.0),
        at("b", 2.0, 0.0),
        at("c", 1.0, 2.0),
        at("Ta", 3.0, 0.0),
        at("Tb", 1.0, 3.0),
        at("Tc", -1.0, 0.0),
    ];
    let mut links = vec![
        link("ab", "a", "b"),
        link("bc", "b", "c"),
        link("ca", "c", "a"),
        link("bTa", "b", "Ta"),
        link("cTb", "c", "Tb"),
        link("aTc", "a", "Tc"),
    ];
    for (from, to, x, y) in [
        ("a", "Ta", 2.0, -1.0),
        ("b", "Tb", 3.0, 2.0),
        ("c", "Tc", -1.0, 2.0),
    ] {
        if round.contains(&from) {
            let by = format!("w{from}");
            nodes.push(at(&by, x, y));
            links.push(link(&format!("{from}{by}"), from, &by));
            links.push(link(&format!("{by}{to}"), &by, to));
        }
    }
    (nodes, links)
}

/// Robots `A`, `B` and `C` at `a`, `b` and `c` of [`ring_of_three`], each
/// already sent to the place reached from the next node, past that node.
/// Sent, not ordered: given orders, each robot would be allocated the place it
/// reaches soonest, by no other robot's node, and no ring would form.
fn ring_scene(nodes: Vec<RouteNode>, links: &[RouteLink]) -> Scene {
    Scene::new(nodes, links, Vec::new())
        .sent("A", &["a", "b", "Ta"])
        .sent("B", &["b", "c", "Tb"])
        .sent("C", &["c", "a", "Tc"])
}

/// TC-14: three robots on a one-way ring of three nodes, each sent past the
/// next one's node: each waits for the next, which has its way on, and none
/// for the one waiting for it, so no two wait for each other. One with a way
/// round the next node is sent round it and the ring turns, whether one robot
/// has such a way or all three do. With none, the robots stay held, each
/// standing in the ring.
#[test]
fn waiting_ring() {
    for round in [&["a"][..], &["a", "b", "c"][..]] {
        let (nodes, links) = ring_of_three(round);
        assert_whole_clear(&ring_scene(nodes.clone(), &links));
        let outcome = ring_scene(nodes, &links).run_whole(false);
        assert_eq!(outcome.changed_cases, ["TC-14"], "{outcome:#?}");
    }
    let (nodes, links) = ring_of_three(&[]);
    let outcome = ring_scene(nodes, &links).run_whole(false);
    for bot in ["A", "B", "C"] {
        assert!(
            outcome
                .stuck
                .get(bot)
                .is_some_and(|at| at.ends_with("in a ring of A,B,C")),
            "{bot} stands in the ring: {outcome:#?}"
        );
        assert_eq!(outcome.cases.get(bot), Some(&"TC-14"), "{outcome:#?}");
    }
}

/// TC-25: the ring of [`ring_of_three`] made of moves to wait nodes. Sent
/// round or left standing for want of a way round, it is named for the moves,
/// not as the ring of robots at work is.
#[test]
fn a_ring_of_moves_to_wait_nodes_is_named_for_the_moves() {
    for (round, stands) in [(&["a"][..], false), (&[][..], true)] {
        let (mut nodes, links) = ring_of_three(round);
        for node in nodes.iter_mut().filter(|n| n.id.starts_with('T')) {
            node.service_point = true;
        }
        let scene = Scene::new(nodes, &links, Vec::new())
            .sent_to_wait("A", &["a", "b", "Ta"])
            .sent_to_wait("B", &["b", "c", "Tb"])
            .sent_to_wait("C", &["c", "a", "Tc"]);
        let outcome = scene.run_whole(false);
        if stands {
            assert_eq!(
                outcome.cases,
                BTreeMap::from([("A", "TC-25"), ("B", "TC-25"), ("C", "TC-25")]),
                "{outcome:#?}"
            );
        } else {
            assert_eq!(outcome.changed_cases, ["TC-25"], "{outcome:#?}");
        }
    }
}

/// Of three robots in a ring of waits, each with a way round the next one's
/// node, one is sent round, and no other while its cancel is out.
#[test]
fn one_robot_of_a_ring_is_sent_round_at_a_time() {
    let (nodes, links) = ring_of_three(&["a", "b", "c"]);
    let mut core = Scene::new(nodes, &links, Vec::new()).core();
    let legs = [
        ("a", "b", "Ta", 0.0, 0.0),
        ("b", "c", "Tb", 2.0, 0.0),
        ("c", "a", "Tc", 1.0, 2.0),
    ];
    let robots = [Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4()];
    let mut inputs = Vec::new();
    for (robot, (from, next, to, x, y)) in robots.iter().zip(legs) {
        let (mission, task) = nav_mission_to(to);
        core.submit_mission(mission).expect("an order");
        let place = (x * STEP, y * STEP);
        core.take_route(
            *robot,
            task,
            [from, next, to].map(str::to_owned).to_vec(),
            place,
        );
        core.confirm_dispatch(task, *robot);
        inputs.push(input(*robot, place.0, place.1, false));
    }
    for (i, robot) in robots.iter().enumerate() {
        core.node_waits.insert(
            *robot,
            NodeWait {
                node: legs[(i + 1) % 3].0.to_owned(),
                holders: vec![robots[(i + 1) % 3]],
                kind: WaitKind::Node,
            },
        );
    }
    core.find_wait_rings(&[]);
    let cancels = |sent: &[InterruptIntent]| {
        sent.iter()
            .filter(|i| matches!(i.interrupt, Interrupt::CancelTask { .. }))
            .count()
    };
    let first = core.reroute_blocked(&inputs);
    assert_eq!(cancels(&first), 1, "{first:?}");
    let next = core.reroute_blocked(&inputs);
    assert_eq!(cancels(&next), 0, "none while its cancel is out: {next:?}");
}

/// The ring of [`one_robot_of_a_ring_is_sent_round_at_a_time`] with each robot
/// on its way to a port off the ring: one on its way to a port is not at work
/// there, so it is no robot to wait behind, and one of the ring is still sent
/// round.
#[test]
fn a_ring_of_robots_on_their_way_to_ports_is_sent_round() {
    let (nodes, links) = ring_of_three(&["a", "b", "c"]);
    let scene = Scene::new(nodes, &links, Vec::new());
    let mut core = scene.core();
    let ports: Vec<_> = ["Ta", "Tb", "Tc"]
        .into_iter()
        .map(|node| probe_world::Port {
            enabled: true,
            id: format!("P{node}"),
            label: None,
            node_id: node.to_owned(),
            level: None,
            direction: probe_world::PortDirection::default(),
            equip_id: None,
            direct_comm: None,
            comm_id: None,
            workspace: None,
            contact_offset: None,
            senses_payload: false,
        })
        .collect();
    core.set_world_with_ports(scene.graph.clone(), Vec::new(), &ports);
    let legs = [
        ("a", "b", "Ta", 0.0, 0.0),
        ("b", "c", "Tb", 2.0, 0.0),
        ("c", "a", "Tc", 1.0, 2.0),
    ];
    let robots = [Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4()];
    let mut inputs = Vec::new();
    for (robot, (from, next, to, x, y)) in robots.iter().zip(legs) {
        let (mission, task) = nav_mission_to(&format!("P{to}"));
        core.submit_mission(mission).expect("an order");
        let place = (x * STEP, y * STEP);
        core.take_route(
            *robot,
            task,
            [from, next, to].map(str::to_owned).to_vec(),
            place,
        );
        core.confirm_dispatch(task, *robot);
        inputs.push(input(*robot, place.0, place.1, false));
    }
    for (i, robot) in robots.iter().enumerate() {
        core.node_waits.insert(
            *robot,
            NodeWait {
                node: legs[(i + 1) % 3].0.to_owned(),
                holders: vec![robots[(i + 1) % 3]],
                kind: WaitKind::Node,
            },
        );
    }
    core.find_wait_rings(&[]);
    let sent = core.reroute_blocked(&inputs);
    let cancels = sent
        .iter()
        .filter(|i| matches!(i.interrupt, Interrupt::CancelTask { .. }))
        .count();
    assert_eq!(cancels, 1, "{sent:?}");
}

/// TC-25: three robots on their way to wait nodes round the one-way ring of
/// [`ring_of_three`], each past the next one's node, wait for each other. A
/// move of the fleet's own carries no work, so no order would end the ring.
/// One with a way round is sent round it: it lets its move go, and the move
/// goes out again to the same node under a new task id, its route kept off the
/// node it waited for.
#[test]
fn a_ring_of_moves_to_wait_nodes_is_sent_round() {
    let (nodes, links) = ring_of_three(&["a", "b", "c"]);
    let mut core = Scene::new(nodes, &links, Vec::new()).core();
    let legs = [
        ("a", "b", "Ta", 0.0, 0.0),
        ("b", "c", "Tb", 2.0, 0.0),
        ("c", "a", "Tc", 1.0, 2.0),
    ];
    let robots = [Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4()];
    let mut inputs = Vec::new();
    for (robot, (from, next, to, x, y)) in robots.iter().zip(legs) {
        let task = Uuid::new_v4();
        core.wait_moves.insert(
            *robot,
            ParkMove {
                task,
                node: to.to_owned(),
                accepted: true,
                keeps_off_ends: false,
                aside: false,
            },
        );
        let place = (x * STEP, y * STEP);
        core.take_route(
            *robot,
            task,
            [from, next, to].map(str::to_owned).to_vec(),
            place,
        );
        inputs.push(input(*robot, place.0, place.1, false));
    }
    for (i, robot) in robots.iter().enumerate() {
        core.node_waits.insert(
            *robot,
            NodeWait {
                node: legs[(i + 1) % 3].0.to_owned(),
                holders: vec![robots[(i + 1) % 3]],
                kind: WaitKind::Node,
            },
        );
    }
    core.find_wait_rings(&[]);
    let sent = core.reroute_blocked(&inputs);
    let cancels: Vec<(Uuid, Uuid)> = sent
        .iter()
        .filter_map(|i| match i.interrupt {
            Interrupt::CancelTask { task_id } => Some((i.robot_id, task_id)),
            _ => None,
        })
        .collect();
    let [(robot, task)] = cancels[..] else {
        panic!("one robot of the ring is sent round: {sent:?}");
    };
    let i = robots
        .iter()
        .position(|r| *r == robot)
        .expect("a robot of the ring");
    assert_eq!(
        task, core.wait_moves[&robot].task,
        "its wait move is let go"
    );
    core.apply_robot_event(&RobotTaskEvent::TaskFailed {
        door: None,
        robot_id: robot,
        task_id: task,
        error: CANCELLED.to_owned(),
        handshake: None,
        attempt: 0,
    });
    let again = &core.wait_moves[&robot];
    assert_ne!(again.task, task, "the move goes out again under a new id");
    assert_eq!(again.node, legs[i].2, "to the same node");
    assert!(!again.accepted, "not yet taken again");
    let resent = core.send_charged_to_wait(&inputs, &HashSet::new());
    let spec = &resent
        .iter()
        .find(|d| d.robot_id == robot)
        .expect("the move is sent again")
        .spec;
    let (_, next, to, _, _) = legs[i];
    assert!(!spec.route.iter().any(|n| n == next), "{:?}", spec.route);
    assert_eq!(spec.route.last().map(String::as_str), Some(to));

    // Held in the ring again at the node where it was sent round, having turned
    // there for its new route, it is not sent round there a second time, which
    // would turn it twice in a row (see
    // `a_robot_turned_for_a_change_at_a_node_is_not_changed_there_again`).
    let mut turned = inputs.clone();
    turned[i].theta += 0.5;
    core.find_wait_rings(&[]);
    let again = core.reroute_blocked(&turned);
    assert!(
        !again.iter().any(|sent| sent.robot_id == robot),
        "not twice at one node: {again:?}"
    );
}

/// A charge cycle on its way to a charger by `node`, driven as `task`.
pub(super) fn charge_trip(task: Uuid, node: &str) -> ChargeAssignment {
    ChargeAssignment {
        charger: ChargerId(format!("C{node}")),
        stage: ChargeStage::EnRoute,
        nav_task: task,
        charge_task: Uuid::new_v4(),
        target_soc: 0.9,
        dock_node: Some(node.to_owned()),
        dock_xy: (0.0, 0.0),
        step: None,
        releasing_since_ms: None,
        docked_at: None,
        charging_from: None,
        for_work: false,
        rise_from: None,
        jump_from: None,
        jumped: false,
        trip: TripWatch::default(),
    }
}

/// The ring of [`a_ring_of_moves_to_wait_nodes_is_sent_round`] with each robot
/// on its way to a charger: a charge trip carries no work either, so no order
/// would end the ring. One with a way round is sent round it: it keeps its
/// charger, and its trip goes out again under a new task id, its route kept
/// off the node it waited for. Letting the trip go is no failed charge.
#[test]
fn a_ring_of_charge_trips_is_sent_round() {
    let (nodes, links) = ring_of_three(&["a", "b", "c"]);
    let mut core = Scene::new(nodes, &links, Vec::new()).core();
    let legs = [
        ("a", "b", "Ta", 0.0, 0.0),
        ("b", "c", "Tb", 2.0, 0.0),
        ("c", "a", "Tc", 1.0, 2.0),
    ];
    let robots = [Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4()];
    let mut inputs = Vec::new();
    for (robot, (from, next, to, x, y)) in robots.iter().zip(legs) {
        let task = Uuid::new_v4();
        core.charge_assignments
            .insert(*robot, charge_trip(task, to));
        let place = (x * STEP, y * STEP);
        core.take_route(
            *robot,
            task,
            [from, next, to].map(str::to_owned).to_vec(),
            place,
        );
        inputs.push(input(*robot, place.0, place.1, false));
    }
    for (i, robot) in robots.iter().enumerate() {
        core.node_waits.insert(
            *robot,
            NodeWait {
                node: legs[(i + 1) % 3].0.to_owned(),
                holders: vec![robots[(i + 1) % 3]],
                kind: WaitKind::Node,
            },
        );
    }
    core.find_wait_rings(&[]);
    let sent = core.reroute_blocked(&inputs);
    let cancels: Vec<(Uuid, Uuid)> = sent
        .iter()
        .filter_map(|i| match i.interrupt {
            Interrupt::CancelTask { task_id } => Some((i.robot_id, task_id)),
            _ => None,
        })
        .collect();
    let [(robot, task)] = cancels[..] else {
        panic!("one robot of the ring is sent round: {sent:?}");
    };
    let i = robots
        .iter()
        .position(|r| *r == robot)
        .expect("a robot of the ring");
    assert_eq!(
        task, core.charge_assignments[&robot].nav_task,
        "its charge trip is let go"
    );
    core.apply_robot_event(&RobotTaskEvent::TaskFailed {
        door: None,
        robot_id: robot,
        task_id: task,
        error: CANCELLED.to_owned(),
        handshake: None,
        attempt: 0,
    });
    assert!(
        !core.failed_charges.contains_key(&robot),
        "no failed charge"
    );
    let again = core.charge_assignments[&robot].clone();
    assert_eq!(
        again.charger,
        ChargerId(format!("C{}", legs[i].2)),
        "it keeps its charger"
    );
    assert_ne!(
        again.nav_task, task,
        "the trip goes out again under a new id"
    );
    assert_eq!(again.stage, ChargeStage::Dispatching, "not yet taken again");
    let (spec, unrouted) = core.charge_nav_spec(&again, robot, &inputs);
    assert!(unrouted.is_none(), "{unrouted:?}");
    let (_, next, to, _, _) = legs[i];
    assert!(!spec.route.iter().any(|n| n == next), "{:?}", spec.route);
    assert_eq!(spec.route.last().map(String::as_str), Some(to));
}

/// The ring of [`a_ring_of_charge_trips_is_sent_round`], where the robot sent
/// round gives its charger up to a robot lower on charge before it answers the
/// cancel: the answer ends its cycle and frees the charger for the robot handed
/// it, rather than sending the trip out again to a charger it no longer holds.
#[test]
fn a_charge_trip_sent_round_then_handed_over_lets_its_charger_go() {
    let (nodes, links) = ring_of_three(&["a", "b", "c"]);
    let mut core = Scene::new(nodes, &links, Vec::new()).core();
    let legs = [
        ("a", "b", "Ta", 0.0, 0.0),
        ("b", "c", "Tb", 2.0, 0.0),
        ("c", "a", "Tc", 1.0, 2.0),
    ];
    let robots = [Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4()];
    let mut inputs = Vec::new();
    for (robot, (from, next, to, x, y)) in robots.iter().zip(legs) {
        let task = Uuid::new_v4();
        core.charge_assignments
            .insert(*robot, charge_trip(task, to));
        let place = (x * STEP, y * STEP);
        core.take_route(
            *robot,
            task,
            [from, next, to].map(str::to_owned).to_vec(),
            place,
        );
        inputs.push(input(*robot, place.0, place.1, false));
    }
    for (i, robot) in robots.iter().enumerate() {
        core.node_waits.insert(
            *robot,
            NodeWait {
                node: legs[(i + 1) % 3].0.to_owned(),
                holders: vec![robots[(i + 1) % 3]],
                kind: WaitKind::Node,
            },
        );
    }
    core.find_wait_rings(&[]);
    let sent = core.reroute_blocked(&inputs);
    let [(giver, task)] = sent
        .iter()
        .filter_map(|i| match i.interrupt {
            Interrupt::CancelTask { task_id } => Some((i.robot_id, task_id)),
            _ => None,
        })
        .collect::<Vec<_>>()[..]
    else {
        panic!("one robot of the ring is sent round: {sent:?}");
    };
    let charger = core.charge_assignments[&giver].charger.clone();
    let taker = Uuid::new_v4();
    core.give_up_trip(giver).expect("the trip is given up");
    core.handed.insert(taker, (charger.clone(), 0));
    core.apply_robot_event(&RobotTaskEvent::TaskFailed {
        door: None,
        robot_id: giver,
        task_id: task,
        error: CANCELLED.to_owned(),
        handshake: None,
        attempt: 0,
    });
    assert!(
        !core.charge_assignments.contains_key(&giver),
        "the cycle it gave up ends: {:?}",
        core.charge_assignments.get(&giver)
    );
    assert!(
        !core.charger_held(&charger, taker),
        "the charger is free for the robot handed it"
    );
    assert!(
        !core.failed_charges.contains_key(&giver),
        "no failed charge"
    );
}

/// The ring of [`a_ring_of_charge_trips_is_sent_round`] where one robot has a
/// cancel out on its trip already, to take it back: that trip is not sent
/// round over it. A second cancel on one task would be answered once, and the
/// first answer read as the second's.
#[test]
fn a_task_with_a_cancel_out_is_not_sent_round_over_it() {
    for marked in 0..3 {
        let sent = ring_of_charge_trips_with_a_take_back(marked);
        assert!(sent.is_empty(), "robot {marked}: {sent:?}");
    }
}

/// The cancels [`FleetCore::reroute_blocked`] sends in the ring of
/// [`a_ring_of_charge_trips_is_sent_round`] when the trip of robot `marked`
/// has a take-back cancel out, those to that trip only.
fn ring_of_charge_trips_with_a_take_back(marked: usize) -> Vec<InterruptIntent> {
    let (nodes, links) = ring_of_three(&["a", "b", "c"]);
    let mut core = Scene::new(nodes, &links, Vec::new()).core();
    let legs = [
        ("a", "b", "Ta", 0.0, 0.0),
        ("b", "c", "Tb", 2.0, 0.0),
        ("c", "a", "Tc", 1.0, 2.0),
    ];
    let robots = [Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4()];
    let mut inputs = Vec::new();
    let mut marked_task = Uuid::nil();
    for (i, (robot, (from, next, to, x, y))) in robots.iter().zip(legs).enumerate() {
        let task = Uuid::new_v4();
        core.charge_assignments
            .insert(*robot, charge_trip(task, to));
        if i == marked {
            core.take_backs.insert(task, *robot);
            marked_task = task;
        }
        let place = (x * STEP, y * STEP);
        core.take_route(
            *robot,
            task,
            [from, next, to].map(str::to_owned).to_vec(),
            place,
        );
        inputs.push(input(*robot, place.0, place.1, false));
    }
    for (i, robot) in robots.iter().enumerate() {
        core.node_waits.insert(
            *robot,
            NodeWait {
                node: legs[(i + 1) % 3].0.to_owned(),
                holders: vec![robots[(i + 1) % 3]],
                kind: WaitKind::Node,
            },
        );
    }
    core.find_wait_rings(&[]);
    core.reroute_blocked(&inputs)
        .into_iter()
        .filter(
            |i| matches!(i.interrupt, Interrupt::CancelTask { task_id } if task_id == marked_task),
        )
        .collect()
}

/// Two robots face each other on the lane of [`entry_pair_with_spurs`] with no
/// way round, on a site where a laden robot never gives way: `B`, laden, on its
/// way through `E1` to `O`, and `A` on its way through `E2` to a charger by
/// `G`. The charge trip carries no work, so `A` gives way to the wait node off
/// `E1`: its cycle ends as no failed charge, the charger is let go, and the
/// robot moves to the wait node keeping off the nodes `B` holds. Waiting for a
/// laden robot that waits for it, the ring would stand for good.
#[test]
fn a_charge_trip_facing_a_laden_robot_with_no_way_round_gives_way() {
    let (nodes, links) = entry_pair_with_spurs(true, false);
    let mut core = Scene::new(nodes, &links, Vec::new()).laden_holding().core();
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    let trip = Uuid::new_v4();
    core.charge_assignments.insert(a, charge_trip(trip, "G"));
    let a_at = (0.0, 0.0);
    core.take_route(a, trip, ["E1", "E2", "G"].map(str::to_owned).to_vec(), a_at);
    let (mission, work) = nav_mission_to("O");
    core.submit_mission(mission).expect("an order");
    let b_at = (STEP, 0.0);
    core.take_route(b, work, ["E2", "E1", "O"].map(str::to_owned).to_vec(), b_at);
    core.confirm_dispatch(work, b);
    core.laden.insert(b);
    let inputs = vec![
        input(a, a_at.0, a_at.1, false),
        input(b, b_at.0, b_at.1, false),
    ];
    for (robot, node, holder) in [(a, "E2", b), (b, "E1", a)] {
        core.node_waits.insert(
            robot,
            NodeWait {
                node: node.to_owned(),
                holders: vec![holder],
                kind: WaitKind::Node,
            },
        );
    }
    core.find_wait_rings(&[]);
    let round = core.reroute_blocked(&inputs);
    assert!(round.is_empty(), "no way round: {round:?}");
    let sent = core.give_way(&inputs);
    assert_eq!(
        sent.iter()
            .map(|i| (i.robot_id, i.interrupt.clone()))
            .collect::<Vec<_>>(),
        [(a, Interrupt::CancelTask { task_id: trip })],
        "the charge trip gives way"
    );
    core.apply_robot_event(&RobotTaskEvent::TaskFailed {
        door: None,
        robot_id: a,
        task_id: trip,
        error: CANCELLED.to_owned(),
        handshake: None,
        attempt: 0,
    });
    assert!(!core.failed_charges.contains_key(&a), "no failed charge");
    assert!(
        !core.charge_assignments.contains_key(&a),
        "the charger is let go"
    );
    let aside = &core.wait_moves[&a];
    assert_eq!(aside.node, "W1", "it moves to the wait node");
    assert!(!aside.accepted, "not yet taken");
    assert!(
        core.reroutes
            .get(&aside.task)
            .is_some_and(|off| off.is_superset(&off_at(&["E2"]))),
        "keeping off the node B stands at: {:?}",
        core.reroutes.get(&aside.task)
    );
}

/// [`a_charge_trip_facing_a_laden_robot_with_no_way_round_gives_way`] with `A`
/// on its way to a wait node by `G` instead: it gives way the same, its move
/// going out again under a new task id to the wait node off `E1`.
#[test]
fn a_move_to_a_wait_node_facing_a_laden_robot_with_no_way_round_gives_way() {
    let (nodes, links) = entry_pair_with_spurs(true, false);
    let mut core = Scene::new(nodes, &links, Vec::new()).laden_holding().core();
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    let moving = Uuid::new_v4();
    core.wait_moves.insert(
        a,
        ParkMove {
            task: moving,
            node: "G".to_owned(),
            accepted: true,
            keeps_off_ends: false,
            aside: false,
        },
    );
    let a_at = (0.0, 0.0);
    core.take_route(
        a,
        moving,
        ["E1", "E2", "G"].map(str::to_owned).to_vec(),
        a_at,
    );
    let (mission, work) = nav_mission_to("O");
    core.submit_mission(mission).expect("an order");
    let b_at = (STEP, 0.0);
    core.take_route(b, work, ["E2", "E1", "O"].map(str::to_owned).to_vec(), b_at);
    core.confirm_dispatch(work, b);
    core.laden.insert(b);
    let inputs = vec![
        input(a, a_at.0, a_at.1, false),
        input(b, b_at.0, b_at.1, false),
    ];
    for (robot, node, holder) in [(a, "E2", b), (b, "E1", a)] {
        core.node_waits.insert(
            robot,
            NodeWait {
                node: node.to_owned(),
                holders: vec![holder],
                kind: WaitKind::Node,
            },
        );
    }
    core.find_wait_rings(&[]);
    assert!(core.reroute_blocked(&inputs).is_empty(), "no way round");
    let sent = core.give_way(&inputs);
    assert_eq!(
        sent.iter()
            .map(|i| (i.robot_id, i.interrupt.clone()))
            .collect::<Vec<_>>(),
        [(a, Interrupt::CancelTask { task_id: moving })],
        "the move to a wait node gives way"
    );
    core.apply_robot_event(&RobotTaskEvent::TaskFailed {
        door: None,
        robot_id: a,
        task_id: moving,
        error: CANCELLED.to_owned(),
        handshake: None,
        attempt: 0,
    });
    let aside = &core.wait_moves[&a];
    assert_ne!(aside.task, moving, "the move goes out again under a new id");
    assert_eq!(aside.node, "W1", "to the wait node it gives way at");
    assert!(aside.aside, "it is called to nothing else on the way");
    assert!(
        core.reroutes
            .get(&aside.task)
            .is_some_and(|off| off.is_superset(&off_at(&["E2"]))),
        "{:?}",
        core.reroutes.get(&aside.task)
    );
}

/// A late copy of the cancel a robot of
/// [`a_ring_of_moves_to_wait_nodes_is_sent_round`] answered (MQTT delivers at
/// least once) leaves the move sent again alone, whether it lands before the
/// move goes out again or after the robot took it.
#[test]
fn a_late_copy_of_a_cancel_leaves_the_move_sent_round_alone() {
    let (nodes, links) = ring_of_three(&["a", "b", "c"]);
    let mut core = Scene::new(nodes, &links, Vec::new()).core();
    let legs = [
        ("a", "b", "Ta", 0.0, 0.0),
        ("b", "c", "Tb", 2.0, 0.0),
        ("c", "a", "Tc", 1.0, 2.0),
    ];
    let robots = [Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4()];
    let mut inputs = Vec::new();
    for (robot, (from, next, to, x, y)) in robots.iter().zip(legs) {
        let task = Uuid::new_v4();
        core.wait_moves.insert(
            *robot,
            ParkMove {
                task,
                node: to.to_owned(),
                accepted: true,
                keeps_off_ends: false,
                aside: false,
            },
        );
        let place = (x * STEP, y * STEP);
        core.take_route(
            *robot,
            task,
            [from, next, to].map(str::to_owned).to_vec(),
            place,
        );
        inputs.push(input(*robot, place.0, place.1, false));
    }
    for (i, robot) in robots.iter().enumerate() {
        core.node_waits.insert(
            *robot,
            NodeWait {
                node: legs[(i + 1) % 3].0.to_owned(),
                holders: vec![robots[(i + 1) % 3]],
                kind: WaitKind::Node,
            },
        );
    }
    core.find_wait_rings(&[]);
    let sent = core.reroute_blocked(&inputs);
    let Some((robot, task)) = sent.iter().find_map(|i| match i.interrupt {
        Interrupt::CancelTask { task_id } => Some((i.robot_id, task_id)),
        _ => None,
    }) else {
        panic!("one robot of the ring is sent round: {sent:?}");
    };
    let cancel = RobotTaskEvent::TaskFailed {
        door: None,
        robot_id: robot,
        task_id: task,
        error: CANCELLED.to_owned(),
        handshake: None,
        attempt: 0,
    };
    // As the tick takes a robot's events: the gates first, then the event.
    let take = |core: &mut FleetCore| {
        if !core.is_stale_failure(&cancel) && !core.is_cancel_answer(&cancel) {
            core.apply_robot_event(&cancel);
        }
    };
    take(&mut core);
    assert!(
        core.is_cancel_answer(&cancel),
        "a copy answers a task that ended"
    );
    take(&mut core);
    assert!(
        core.wait_moves.get(&robot).is_some_and(|m| !m.accepted),
        "a copy before it goes out again: {:?}",
        core.wait_moves.get(&robot)
    );
    let resent = core.send_charged_to_wait(&inputs, &HashSet::new());
    let again = resent
        .iter()
        .find(|d| d.robot_id == robot)
        .expect("the move is sent again")
        .spec
        .task_id;
    core.confirm_dispatch(again, robot);
    let route = core.routes.get(&robot).cloned();
    assert!(route.is_some(), "routed again");
    take(&mut core);
    assert!(
        core.wait_moves
            .get(&robot)
            .is_some_and(|m| m.task == again && m.accepted),
        "a copy after it was taken again: {:?}",
        core.wait_moves.get(&robot)
    );
    assert_eq!(core.routes.get(&robot), route.as_ref());
}

/// A stop sent for an own move that already ended, to a robot still
/// reporting it, leaves the course change standing when it does not reach the
/// robot: it changed nothing of the robot's course. Only the cancel that made
/// the change undoes it by going undelivered. Wait and park moves alike, and
/// so too once so much other work has ended since that the fleet no longer
/// remembers the old move as ended.
#[test]
fn an_undelivered_stop_of_an_ended_move_keeps_the_course_change() {
    let (nodes, links) = ring_of_three(&["a"]);
    let scene = Scene::new(nodes, &links, Vec::new());
    for (parking, forgotten) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut core = scene.core();
        let robot = Uuid::new_v4();
        let old = Uuid::new_v4();
        let at = input(robot, 0.0, 0.0, false);
        let moves = if parking {
            &mut core.park_moves
        } else {
            &mut core.wait_moves
        };
        moves.insert(
            robot,
            ParkMove {
                task: old,
                node: "Ta".to_owned(),
                accepted: true,
                keeps_off_ends: false,
                aside: false,
            },
        );
        core.take_route(
            robot,
            old,
            ["a", "b", "Ta"].map(str::to_owned).to_vec(),
            at.position,
        );
        core.reroute_cancels.insert(old, off_at(&["b"]));
        core.note_course_change(&at, Some(old));
        core.apply_robot_event(&RobotTaskEvent::TaskFailed {
            robot_id: robot,
            task_id: old,
            error: CANCELLED.to_owned(),
            attempt: 0,
            handshake: None,
            door: None,
        });
        let new = if parking {
            core.park_moves[&robot].task
        } else {
            core.wait_moves[&robot].task
        };
        assert_ne!(old, new, "parking {parking}");
        core.take_route(
            robot,
            new,
            ["a", "wa", "Ta"].map(str::to_owned).to_vec(),
            at.position,
        );
        core.confirm_dispatch(new, robot);
        let turned = RobotInput {
            theta: at.theta + 0.5,
            ..at
        };
        assert!(!core.may_change_course(&turned, false));

        let stop = core
            .judge_reported_task(robot, Some(old), false, turned.handover.heard_wall_ms)
            .expect("the ended move the robot reports is stopped");
        assert_eq!(stop.interrupt, Interrupt::CancelTask { task_id: old });
        if forgotten {
            core.note_ended_tasks((0..ENDED_TASK_RETENTION).map(|_| Uuid::new_v4()));
            assert!(!core.ended_tasks.1.contains(&old));
        }
        core.interrupt_undelivered(robot, &stop.interrupt);
        assert!(core.changed_at.contains_key(&robot), "parking {parking}");
        assert!(!core.may_change_course(&turned, false));
        assert!(!core.may_change_course(&turned, true));

        core.reroute_cancels.insert(new, BTreeSet::new());
        core.note_course_change(&turned, Some(new));
        core.interrupt_undelivered(robot, &Interrupt::CancelTask { task_id: new });
        assert!(
            !core.changed_at.contains_key(&robot),
            "a cancel that made the change and never arrived undoes it"
        );
    }
}

/// A robot whose course the fleet changed at a node may be changed there
/// again while it still faces the way it did: it never set off on the changed
/// course, so a second change turns it once. Once it has turned there, it is
/// not, which would turn it twice in a row, until it has stood there a minute
/// left as it is for good; once at another node, it may be at once. See
/// ADR-106.
#[test]
fn a_robot_turned_for_a_change_at_a_node_is_not_changed_there_again() {
    let (nodes, links) = ring_of_three(&["a", "b", "c"]);
    let mut core = Scene::new(nodes, &links, Vec::new()).core();
    let at_a = input(Uuid::new_v4(), 0.0, 0.0, false);
    core.note_course_change(&at_a, None);
    assert!(core.may_change_course(&at_a, false), "not turned yet");
    let turned = RobotInput {
        theta: at_a.theta + 0.5,
        ..at_a
    };
    assert!(!core.may_change_course(&turned, false));
    core.clock.advance(SAME_NODE_CHANGE_AFTER_MS).unwrap();
    assert!(core.may_change_course(&turned, true), "left to stand");
    assert!(
        !core.may_change_course(&turned, false),
        "work waits for another node"
    );
    let elsewhere = RobotInput {
        position: (2.0 * STEP, 0.0),
        ..turned
    };
    core.forget_course_changes(std::slice::from_ref(&elsewhere));
    assert!(core.may_change_course(&elsewhere, false));
}

/// A loop off `N3` by `SD0`: from `SD0` two lanes run west and cross at no
/// node, `SDA0` to `SDA1` and `SDB0` to `SDB1`, and meet again at `SD1`. Every
/// node of the loop but `SD0` joins two links only, so the loop is one two-way
/// lane and `SD0` its only way out. Wait nodes `W1` off `N3` and `W2` off `N1`,
/// up the way past `N3`.
fn loop_lane() -> (Vec<RouteNode>, Vec<RouteLink>) {
    let nodes = vec![
        node("N3", 14.0, 10.0),
        node("N1", 14.0, 30.0),
        RouteNode {
            service_point: true,
            ..node("W1", 3.0, 20.0)
        },
        RouteNode {
            service_point: true,
            ..node("W2", 3.0, 23.0)
        },
        node("SD0", 12.0, 3.0),
        node("SD1", 1.0, 3.0),
        node("SDA0", 10.0, 5.0),
        node("SDA1", 3.0, 1.0),
        node("SDB0", 10.0, 1.0),
        node("SDB1", 3.0, 5.0),
    ];
    let mut links = Vec::new();
    for (a, b) in [
        ("N3", "N1"),
        ("N3", "W1"),
        ("N1", "W2"),
        ("N3", "SD0"),
        ("SD0", "SDA0"),
        ("SDA0", "SDA1"),
        ("SDA1", "SD1"),
        ("SD0", "SDB0"),
        ("SDB0", "SDB1"),
        ("SDB1", "SD1"),
    ] {
        links.extend(two_way(&format!("{a}{b}"), a, b));
    }
    (nodes, links)
}

/// Two robots sent at once into the loop of [`loop_lane`], each to stand inside
/// it where the other drives through: `A` from `SD0` to `SDA1`, `B` from `SD1`
/// to `SDB0`. Each waits for the other, a ring with no way round. Every way out
/// of the loop from `SDA0` runs the lane against the way `B` holds it, so a move
/// aside for `A` would wait for `B` where it stands and the ring would stand
/// again, with `A` asked to give way once more each time, round and round, and
/// never moving. `B` leaves the loop the way `A` drives it: it gives way, once,
/// and both get through.
#[test]
fn a_robot_whose_way_aside_the_ring_holds_is_not_asked_to_give_way() {
    let (nodes, links) = loop_lane();
    let scene = Scene::new(nodes, &links, Vec::new())
        .bodied()
        .sent("A", &["SD0", "SDA0", "SDA1"])
        .sent("B", &["SD1", "SDB1", "SDB0"]);
    for reversed in [false, true] {
        let outcome = scene.run_whole(reversed);
        assert!(
            outcome.clash.is_none() && outcome.stuck.is_empty(),
            "{outcome:#?}"
        );
        assert_eq!(
            outcome.cancels,
            BTreeMap::from([("B", 1)]),
            "B alone gives way, once: {outcome:#?}"
        );
    }
}

/// A zone one robot at a time drives, over `N1` and `CH`, off a lane end `N3`:
/// `N3` to `N1` and to `CH`, `CH` on to `X`, `N3` on to `G`, and off `N1` a wait
/// node `W2` and a spur `Y`, so that `N1` is a place to turn, not a lane's inside.
fn zone_off_a_lane_end() -> (Vec<RouteNode>, Vec<RouteLink>, Vec<Zone>) {
    let nodes = vec![
        at("N3", 0.0, 0.0),
        at("G", -1.0, 0.0),
        at("N1", 1.0, 1.0),
        at("CH", 1.0, -1.0),
        at("X", 2.0, -1.0),
        wait_at("W2", 2.0, 1.0),
        at("Y", 1.0, 2.0),
    ];
    let links = [
        two_way("N1Y", "N1", "Y"),
        two_way("N3N1", "N3", "N1"),
        two_way("N3CH", "N3", "CH"),
        two_way("CHX", "CH", "X"),
        two_way("N3G", "N3", "G"),
        two_way("N1W2", "N1", "W2"),
    ]
    .concat();
    (nodes, links, vec![columns("Z", 0.5, 1.5)])
}

/// A ring of a zone wait and a node wait: `A` at `N3` waits for the zone `B`
/// stands in, and `B` waits for `N3`. No way round frees either, so one gives
/// way: `B`, to the wait node, for every place `A` could go to lies through the
/// zone `B` holds and its move there would never set off.
#[test]
fn a_ring_of_a_zone_wait_and_a_node_wait_gives_way() {
    let (nodes, links, zones) = zone_off_a_lane_end();
    let scene = Scene::new(nodes, &links, zones)
        .sent("A", &["N3", "CH", "X"])
        .sent("B", &["N1", "N3", "G"]);
    for reversed in [false, true] {
        let outcome = scene.run_whole(reversed);
        assert!(
            outcome.clash.is_none() && outcome.stuck.is_empty(),
            "{outcome:#?}"
        );
        assert_eq!(
            outcome.cancels,
            BTreeMap::from([("B", 1)]),
            "B alone gives way, once: {outcome:#?}"
        );
        assert_eq!(outcome.changed_cases, ["TC-31"], "{outcome:#?}");
    }
}

/// TC-31 left standing: the ring of
/// [`a_ring_of_a_zone_wait_and_a_node_wait_gives_way`] with both robots laden
/// on a site where a laden robot never gives way.
#[test]
fn a_ring_of_a_zone_wait_and_a_node_wait_none_gives_way_in_is_named() {
    let (nodes, links, zones) = zone_off_a_lane_end();
    let outcome = Scene::new(nodes, &links, zones)
        .sent("A", &["N3", "CH", "X"])
        .sent("B", &["N1", "N3", "G"])
        .laden("A")
        .laden("B")
        .laden_holding()
        .run_whole(false);
    assert_eq!(
        outcome.cases,
        BTreeMap::from([("A", "TC-31"), ("B", "TC-31")]),
        "{outcome:#?}"
    );
}

/// [`zone_off_a_lane_end`] with two wait nodes for the robot at `N3`: `W1`, the
/// nearer, through the zone, and `H`, clear of it.
fn zone_off_a_lane_end_with_two_ways_aside() -> (Vec<RouteNode>, Vec<RouteLink>, Vec<Zone>) {
    let (mut nodes, mut links, zones) = zone_off_a_lane_end();
    nodes.push(wait_at("W1", 1.0, -2.0));
    nodes.push(wait_at("H", 0.0, -3.0));
    links.extend(two_way("CHW1", "CH", "W1"));
    links.extend(two_way("N3H", "N3", "H"));
    (nodes, links, zones)
}

/// Only `A` may give way, `B` being laden. The nearer place it could go to lies
/// through the zone `B` holds, so it goes to the farther one and both drive on.
#[test]
fn a_robot_gives_way_past_the_place_it_could_not_set_off_for() {
    let (nodes, links, zones) = zone_off_a_lane_end_with_two_ways_aside();
    let scene = Scene::new(nodes, &links, zones)
        .sent("A", &["N3", "CH", "X"])
        .sent("B", &["N1", "N3", "G"])
        .laden("B")
        .laden_holding();
    for reversed in [false, true] {
        let outcome = scene.run_whole(reversed);
        assert!(
            outcome.clash.is_none() && outcome.stuck.is_empty(),
            "{outcome:#?}"
        );
        assert_eq!(outcome.cancels, BTreeMap::from([("A", 1)]), "{outcome:#?}");
        assert!(
            outcome.stood["A"].contains("H") && !outcome.stood["A"].contains("W1"),
            "{outcome:#?}"
        );
    }
}

/// Every way off `N3` enters a free zone and then, along the same link, the one
/// `B` stands in: both are asked for before a robot leaves `N3`, so a move of
/// `A`'s would never set off, and `B` is the one asked, whichever ranks first.
#[test]
fn a_way_aside_through_two_zones_on_one_link_is_read_as_traffic_asks_for_it() {
    let (nodes, links, mut zones) = zone_off_a_lane_end();
    zones.push(columns("E", 0.2, 0.4));
    let scene = Scene::new(nodes, &links, zones)
        .sent("A", &["N3", "CH", "X"])
        .sent("B", &["N1", "N3", "G"]);
    // Robots alike otherwise rank by id, which each run draws anew.
    for run in 0..16 {
        let outcome = scene.run_whole(run % 2 == 1);
        assert!(
            outcome.clash.is_none() && outcome.stuck.is_empty(),
            "{outcome:#?}"
        );
        assert_eq!(outcome.cancels, BTreeMap::from([("B", 1)]), "{outcome:#?}");
    }
}

/// A robot of a ring whose cancel does not reach it is asked again only after
/// the other: the one that hears frees the ring.
#[test]
fn a_robot_that_does_not_hear_it_is_to_give_way_lets_another_be_asked() {
    let (nodes, links, zones) = zone_off_a_lane_end_with_two_ways_aside();
    let mut core = Scene::new(nodes, &links, zones).core();
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    let mut inputs = Vec::new();
    for (robot, at, route) in [
        (a, (0.0, 0.0), ["N3", "CH", "X"]),
        (b, (STEP, STEP), ["N1", "N3", "G"]),
    ] {
        let (mission, work) = nav_mission_to(route[2]);
        core.submit_mission(mission).expect("an order");
        core.take_route(robot, work, route.map(str::to_owned).to_vec(), at);
        core.confirm_dispatch(work, robot);
        inputs.push(input(robot, at.0, at.1, false));
    }
    core.traffic_waits.insert(
        a,
        vec![ZoneWait {
            zone: "Z".to_owned(),
            standing: vec![b],
            granted: Vec::new(),
        }],
    );
    core.node_waits.insert(
        b,
        NodeWait {
            node: "N3".to_owned(),
            holders: vec![a],
            kind: WaitKind::Lane,
        },
    );
    core.find_wait_rings(&inputs);
    let mut asked = Vec::new();
    for _ in 0..4 {
        assert!(core.reroute_blocked(&inputs).is_empty(), "no way round");
        let cancels = core.give_way(&inputs);
        assert_eq!(cancels.len(), 1);
        asked.push(cancels[0].robot_id);
        core.interrupt_undelivered(cancels[0].robot_id, &cancels[0].interrupt);
    }
    assert_ne!(asked[0], asked[1], "the other is asked next");
    assert_eq!(
        asked[2..],
        asked[..2],
        "and they take turns while none hears"
    );
}

/// A robot let into the zones it waited for that then waits for a node has
/// waited for the node from now, whatever the zone and the node are named.
#[test]
fn a_wait_for_a_node_begins_anew_after_one_for_a_zone() {
    let (nodes, links, zones) = zone_off_a_lane_end();
    let mut core = Scene::new(nodes, &links, zones).core();
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    core.traffic_waits.insert(
        a,
        vec![ZoneWait {
            zone: "Z".to_owned(),
            standing: vec![b],
            granted: Vec::new(),
        }],
    );
    core.reroute_blocked(&[]);
    let first = core.node_wait_since[&a].1;
    core.clock.advance(DEFAULT_TICK_DT_MS).expect("a clock");
    core.reroute_blocked(&[]);
    assert_eq!(core.node_wait_since[&a].1, first, "the same wait");
    core.traffic_waits.clear();
    core.node_waits.insert(
        a,
        NodeWait {
            node: "zone Z".to_owned(),
            holders: vec![b],
            kind: WaitKind::Node,
        },
    );
    core.reroute_blocked(&[]);
    assert!(core.node_wait_since[&a].1 > first, "another wait");
}

/// A ring of three with a zone wait in it: `A` at `N3` waits for the zone `B`
/// stands in, `B` for the node `C` stands at, and `C` for `N3`. None has a way
/// round, so one gives way, once, and all three drive to their ends.
#[test]
fn a_ring_of_three_with_a_zone_wait_in_it_gives_way() {
    let nodes = vec![
        at("N3", 0.0, 0.0),
        at("G", -1.0, 0.0),
        at("N1", 1.0, 1.0),
        at("CH", 1.0, -1.0),
        at("X", 2.0, -1.0),
        wait_at("W2", 2.0, 1.0),
        at("Y", 1.0, 2.0),
        at("M", 0.0, 1.0),
        at("P", -1.0, 1.0),
    ];
    let links = [
        two_way("N1Y", "N1", "Y"),
        two_way("N1M", "N1", "M"),
        two_way("MP", "M", "P"),
        two_way("MN3", "M", "N3"),
        two_way("N3CH", "N3", "CH"),
        two_way("CHX", "CH", "X"),
        two_way("N3G", "N3", "G"),
        two_way("N1W2", "N1", "W2"),
    ]
    .concat();
    for laden in [false, true] {
        let mut scene = Scene::new(nodes.clone(), &links, vec![columns("Z", 0.5, 1.5)])
            .sent("A", &["N3", "CH", "X"])
            .sent("B", &["N1", "M", "P"])
            .sent("C", &["M", "N3", "G"]);
        if laden {
            scene = scene.laden("B");
        }
        for reversed in [false, true] {
            let outcome = scene.run_whole(reversed);
            assert!(
                outcome.clash.is_none() && outcome.stuck.is_empty(),
                "laden {laden}: {outcome:#?}"
            );
            assert_eq!(
                outcome.cancels.values().sum::<u32>(),
                1,
                "one gives way, once; laden {laden}: {outcome:#?}"
            );
        }
    }
}

/// `A` gave way on a move the zone `B` stands in holds where it was asked, and
/// `B` waits for the node `A` stands at. `A` is not asked again, but `B` is: it
/// has a wait node to go to, and the ring would stand for good otherwise.
#[test]
fn where_one_gave_way_in_vain_another_of_the_ring_is_asked() {
    let (nodes, links, zones) = zone_off_a_lane_end();
    let mut core = Scene::new(nodes, &links, zones).core();
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    let (a_at, b_at) = ((0.0, 0.0), (STEP, STEP));
    let aside = Uuid::new_v4();
    core.wait_moves.insert(
        a,
        ParkMove {
            task: aside,
            node: "X".to_owned(),
            accepted: true,
            keeps_off_ends: false,
            aside: true,
        },
    );
    core.take_route(
        a,
        aside,
        ["N3", "CH", "X"].map(str::to_owned).to_vec(),
        a_at,
    );
    let (mission, work) = nav_mission_to("G");
    core.submit_mission(mission).expect("an order");
    core.take_route(b, work, ["N1", "N3", "G"].map(str::to_owned).to_vec(), b_at);
    core.confirm_dispatch(work, b);
    let inputs = vec![
        input(a, a_at.0, a_at.1, false),
        input(b, b_at.0, b_at.1, false),
    ];
    core.note_course_change(&inputs[0], None);
    core.traffic_waits.insert(
        a,
        vec![ZoneWait {
            zone: "Z".to_owned(),
            standing: vec![b],
            granted: Vec::new(),
        }],
    );
    core.node_waits.insert(
        b,
        NodeWait {
            node: "N3".to_owned(),
            holders: vec![a],
            kind: WaitKind::Lane,
        },
    );
    core.find_wait_rings(&inputs);
    assert!(core.reroute_blocked(&inputs).is_empty(), "no way round");
    let asked: Vec<Uuid> = core.give_way(&inputs).iter().map(|i| i.robot_id).collect();
    assert_eq!(asked, [b]);
}

/// Two robots facing each other on the lane of [`entry_pair`] with no way round
/// and work under way, `A` on its way through `E2` to `G` and `B` through `E1`
/// to `O`, on a site that steps aside to wait nodes only, with none: neither can
/// give way. The ring stands for a person, and each robot's stall alarm names
/// it at once, not once the drive-stall limit has passed: nothing the fleet
/// does would move either.
#[test]
fn a_ring_none_can_give_way_in_raises_its_stall_alarm_at_once() {
    let (nodes, links) = entry_pair();
    let mut core = Scene::new(nodes, &links, Vec::new())
        .aside_to_wait_nodes_only()
        .core();
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    let (a_at, b_at) = ((0.0, 0.0), (STEP, 0.0));
    for (robot, at, route, target) in [
        (a, a_at, ["E1", "E2", "G"], "G"),
        (b, b_at, ["E2", "E1", "O"], "O"),
    ] {
        let (mission, work) = nav_mission_to(target);
        core.submit_mission(mission).expect("an order");
        core.take_route(robot, work, route.map(str::to_owned).to_vec(), at);
        core.confirm_dispatch(work, robot);
    }
    let inputs = vec![
        input(a, a_at.0, a_at.1, false),
        input(b, b_at.0, b_at.1, false),
    ];
    for (robot, node, holder) in [(a, "E2", b), (b, "E1", a)] {
        core.node_waits.insert(
            robot,
            NodeWait {
                node: node.to_owned(),
                holders: vec![holder],
                kind: WaitKind::Node,
            },
        );
    }
    core.find_wait_rings(&inputs);
    assert!(core.reroute_blocked(&inputs).is_empty(), "no way round");
    assert!(core.give_way(&inputs).is_empty(), "nowhere to give way to");
    core.watch_drive_stalls(&inputs, &[]);
    for robot in [a, b] {
        assert_eq!(core.traffic_case(robot), Some("TC-12"));
        let alarm = core
            .active_alarms()
            .find(|alarm| {
                alarm.code.as_str() == DRIVE_STALLED_CODE && alarm.source == robot.to_string()
            })
            .expect("the stall alarm stands at once");
        assert_eq!(alarm.grade, AlarmGrade::Warning);
        assert_eq!(
            alarm.params.get("variant").map(String::as_str),
            Some("traffic_ring")
        );
        assert_eq!(
            alarm.params.get("give_way").map(String::as_str),
            Some("none")
        );
        assert_eq!(alarm.params["case"], "TC-12");
        assert_eq!(alarm.params["nodes"], "E1, E2");
    }
}

/// [`a_move_to_a_wait_node_facing_a_laden_robot_with_no_way_round_gives_way`]
/// once `A` has given way: its move to `W1` is held where it was asked, in a
/// ring with `B` again. Asked to give way once more it would only be sent
/// another move held the same way, so it is not: the ring stands under the
/// stall alarm, at once. Once `A` has left the node, it may be asked again.
#[test]
fn a_move_to_give_way_held_where_it_was_asked_is_not_sent_again() {
    let (nodes, links) = entry_pair_with_spurs(true, false);
    let mut core = Scene::new(nodes, &links, Vec::new()).laden_holding().core();
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    let moving = Uuid::new_v4();
    core.wait_moves.insert(
        a,
        ParkMove {
            task: moving,
            node: "G".to_owned(),
            accepted: true,
            keeps_off_ends: false,
            aside: false,
        },
    );
    let a_at = (0.0, 0.0);
    core.take_route(
        a,
        moving,
        ["E1", "E2", "G"].map(str::to_owned).to_vec(),
        a_at,
    );
    let (mission, work) = nav_mission_to("O");
    core.submit_mission(mission).expect("an order");
    let b_at = (STEP, 0.0);
    core.take_route(b, work, ["E2", "E1", "O"].map(str::to_owned).to_vec(), b_at);
    core.confirm_dispatch(work, b);
    core.laden.insert(b);
    let inputs = vec![
        input(a, a_at.0, a_at.1, false),
        input(b, b_at.0, b_at.1, false),
    ];
    let held = |core: &mut FleetCore, a_node: &str| {
        for (robot, node, holder) in [(a, a_node, b), (b, "E1", a)] {
            core.node_waits.insert(
                robot,
                NodeWait {
                    node: node.to_owned(),
                    holders: vec![holder],
                    kind: WaitKind::Node,
                },
            );
        }
        core.find_wait_rings(&inputs);
        assert!(core.reroute_blocked(&inputs).is_empty(), "no way round");
    };
    held(&mut core, "E2");
    let sent = core.give_way(&inputs);
    assert_eq!(sent.len(), 1, "A gives way: {sent:?}");
    core.apply_robot_event(&RobotTaskEvent::TaskFailed {
        door: None,
        robot_id: a,
        task_id: moving,
        error: CANCELLED.to_owned(),
        handshake: None,
        attempt: 0,
    });
    let aside = core.wait_moves[&a].task;
    core.take_route(a, aside, ["E1", "W1"].map(str::to_owned).to_vec(), a_at);
    held(&mut core, "W1");
    assert!(
        core.give_way(&inputs).is_empty(),
        "the move held where it was asked is not sent again"
    );
    core.watch_drive_stalls(&inputs, &[]);
    for robot in [a, b] {
        assert!(
            core.active_alarms().any(|alarm| {
                alarm.code.as_str() == DRIVE_STALLED_CODE
                    && alarm.source == robot.to_string()
                    && alarm.params.get("give_way").map(String::as_str) == Some("none")
            }),
            "the ring stands under the stall alarm"
        );
    }
}

/// A one-way line `N0` to `N8`, and beside it another, `U0` to `U8`, joined to it
/// both ways at each of the nodes `joined`.
fn two_lines_side_by_side(joined: &[u32]) -> (Vec<RouteNode>, Vec<RouteLink>) {
    let (mut nodes, mut links) = one_way_line("N", 9, 0.0, false);
    let (beside, along) = one_way_line("U", 9, 1.0, false);
    nodes.extend(beside);
    links.extend(along);
    for i in joined {
        links.extend(two_way(
            &format!("J{i}"),
            &format!("N{i}"),
            &format!("U{i}"),
        ));
    }
    (nodes, links)
}

/// A robot `H` faults on its way, at a node or on a link, with route still ahead
/// of it, and stands for good. `R`, behind it, does not wait for it but goes
/// round, though it was let drive up to it first; one robot down does not stop
/// the others. `H`, down, is sent nothing for that.
#[test]
fn a_robot_faulted_on_its_way_is_gone_round() {
    let (nodes, links) = two_lines_side_by_side(&[0, 1, 2, 3, 4, 5, 6, 7, 8]);
    for faults in 3..8 {
        let scene = Scene::new(nodes.clone(), &links, Vec::new())
            .staying()
            .sent("H", &["N2", "N3", "N4", "N5", "N6"])
            .sent("R", &["N0", "N1", "N2", "N3", "N4", "N5", "N6", "N7", "N8"])
            .faulted("H", faults, LIMIT);
        for reversed in [false, true] {
            let outcome = scene.run_whole(reversed);
            assert!(outcome.clash.is_none(), "{outcome:#?}");
            assert!(
                outcome.finished.contains_key("R"),
                "H down at {faults}: {outcome:#?}"
            );
            assert!(!outcome.cancels.contains_key("H"), "{outcome:#?}");
            assert_eq!(
                outcome.changes,
                [("stopped".to_owned(), "H".to_owned())],
                "H down at {faults}: {outcome:#?}"
            );
        }
    }
}

/// [`a_robot_faulted_on_its_way_is_gone_round`] where something stays in `H`'s
/// protective field: it is gone round as soon, though it would drive on by itself
/// and its alarm refuses no work.
#[test]
fn a_robot_that_stays_stopped_by_its_field_is_gone_round() {
    let (nodes, links) = two_lines_side_by_side(&[0, 1, 2, 3, 4, 5, 6, 7, 8]);
    let scene = Scene::new(nodes, &links, Vec::new())
        .staying()
        .sent("H", &["N2", "N3", "N4", "N5", "N6"])
        .sent("R", &["N0", "N1", "N2", "N3", "N4", "N5", "N6", "N7", "N8"])
        .faulted("H", 4, LIMIT)
        .by_field();
    for reversed in [false, true] {
        let outcome = scene.run_whole(reversed);
        assert!(outcome.clash.is_none(), "{outcome:#?}");
        assert!(outcome.finished.contains_key("R"), "{outcome:#?}");
    }
}

/// [`a_robot_faulted_on_its_way_is_gone_round`] where `H` recovers a few seconds
/// after, from a fault or once its protective field is clear: `R` waits behind it
/// and drives on after it.
#[test]
fn a_robot_that_faults_for_a_moment_is_waited_for() {
    let (nodes, links) = two_lines_side_by_side(&[0, 1, 2, 3, 4, 5, 6, 7, 8]);
    let scene = || {
        Scene::new(nodes.clone(), &links, Vec::new())
            .staying()
            .sent("H", &["N2", "N3", "N4", "N5", "N6"])
            .sent("R", &["N0", "N1", "N2", "N3", "N4", "N5", "N6", "N7", "N8"])
            .faulted("H", 3, 30)
    };
    for scene in [scene(), scene().by_field()] {
        for reversed in [false, true] {
            let outcome = scene.run_whole(reversed);
            assert!(
                outcome.clash.is_none() && outcome.stuck.is_empty(),
                "{outcome:#?}"
            );
            assert!(outcome.cancels.is_empty(), "{outcome:#?}");
        }
    }
}

/// `R1` stands behind the faulted `H` past the only way round, with none from
/// where it is. `R2`, behind `R1`, does not wait behind both: it goes round from
/// `N1`, off the nodes of either.
#[test]
fn a_robot_stuck_behind_a_faulted_one_is_gone_round_too() {
    let (nodes, links) = two_lines_side_by_side(&[1, 8]);
    let scene = Scene::new(nodes, &links, Vec::new())
        .staying()
        .sent("H", &["N3", "N4", "N5", "N6"])
        .sent("R1", &["N1", "N2", "N3", "N4"])
        .order("R2 to N8", 20, "N8")
        .idle("R2", "N0")
        .faulted("H", 1, LIMIT);
    for reversed in [false, true] {
        let outcome = scene.run_whole(reversed);
        assert!(outcome.clash.is_none(), "{outcome:#?}");
        assert!(outcome.finished.contains_key("R2 to N8"), "{outcome:#?}");
        assert!(outcome.stuck.contains_key("R1"), "{outcome:#?}");
    }
}

/// A robot faulted inside a zone one robot at a time drives keeps the others out
/// of it for good: one that waits for the zone goes round it.
#[test]
fn a_zone_a_faulted_robot_stands_in_is_gone_round() {
    let (mut nodes, mut links) = two_lines_side_by_side(&[0, 1, 2, 3, 4, 5, 6, 7, 8]);
    nodes.extend([at("X0", 3.0, -1.0), at("X1", 3.0, -3.0)]);
    links.push(link("X0X1", "X0", "X1"));
    let zone = Zone {
        polygon: Polygon::new(vec![[10.0, -6.0], [14.0, -6.0], [14.0, 2.0], [10.0, 2.0]]),
        ..square_zone("Z", 0.0, 0.0)
    };
    let scene = Scene::new(nodes, &links, vec![zone])
        .staying()
        .sent("H", &["X0", "X1"])
        .sent("R", &["N0", "N1", "N2", "N3", "N4", "N5"])
        .faulted("H", 0, LIMIT);
    for reversed in [false, true] {
        let outcome = scene.run_whole(reversed);
        assert!(outcome.clash.is_none(), "{outcome:#?}");
        assert!(outcome.finished.contains_key("R"), "{outcome:#?}");
    }
}

/// Both ways on lead through a zone one robot at a time drives, and in each a robot has
/// faulted beside the way. The robot that waits is not sent from the one zone to the other
/// and back: it stands, and says what holds it.
#[test]
fn a_robot_is_not_sent_to_and_fro_between_two_zones_with_a_faulted_robot_in_each() {
    let (mut nodes, mut links) = two_lines_side_by_side(&[1, 2, 5]);
    nodes.extend([
        at("X0", 3.0, -1.0),
        at("X1", 3.0, -3.0),
        at("Y0", 3.0, 2.0),
        at("Y1", 3.0, 4.0),
    ]);
    links.extend([link("X0X1", "X0", "X1"), link("Y0Y1", "Y0", "Y1")]);
    let zone = |id: &str, from: f64, to: f64| Zone {
        polygon: Polygon::new(vec![[10.0, from], [14.0, from], [14.0, to], [10.0, to]]),
        ..square_zone(id, 0.0, 0.0)
    };
    let zones = vec![zone("Z", -6.0, 1.5), zone("Y", 2.5, 10.0)];
    let scene = Scene::new(nodes, &links, zones)
        .staying()
        .sent("H", &["X0", "X1"])
        .sent("K", &["Y0", "Y1"])
        .sent("R", &["N0", "N1", "N2", "N3", "N4", "N5"])
        .faulted("H", 0, LIMIT)
        .faulted("K", 0, LIMIT);
    for reversed in [false, true] {
        let outcome = scene.run_whole(reversed);
        assert!(outcome.clash.is_none(), "{outcome:#?}");
        assert!(outcome.stuck.contains_key("R"), "{outcome:#?}");
        let sent = outcome.cancels.get("R").copied().unwrap_or_default();
        assert!(sent <= 1, "{outcome:#?}");
    }
}

/// Two robots face each other with no way round, one of them faulted: the other
/// is not asked to give way, as the faulted one would not drive on past it, nor
/// is the faulted one, which could not. The ring stands for a person.
#[test]
fn a_ring_with_a_faulted_robot_asks_none_to_give_way() {
    let (nodes, links) = entry_pair_with_spurs(true, true);
    let scene = Scene::new(nodes, &links, Vec::new())
        .sent("A", &["E1", "E2", "G"])
        .sent("B", &["E2", "E1", "O"])
        .rerouting_after(60)
        .faulted("B", 0, LIMIT);
    for reversed in [false, true] {
        let outcome = scene.run_whole(reversed);
        assert!(outcome.clash.is_none(), "{outcome:#?}");
        assert!(outcome.cancels.is_empty(), "{outcome:#?}");
        assert!(
            outcome.stuck["A"].contains("in a ring of A,B"),
            "{outcome:#?}"
        );
    }
}

/// A robot faulted itself behind a faulted one is not sent round it: it could not
/// go.
#[test]
fn a_faulted_robot_is_not_sent_round_another() {
    let (nodes, links) = two_lines_side_by_side(&[0, 1, 2, 3, 4, 5, 6, 7, 8]);
    let scene = Scene::new(nodes, &links, Vec::new())
        .staying()
        .sent("H", &["N3", "N4", "N5", "N6"])
        .sent("R", &["N0", "N1", "N2", "N3", "N4", "N5", "N6", "N7", "N8"])
        .rerouting_after(60)
        .faulted("H", 0, LIMIT)
        .faulted("R", 6, LIMIT);
    for reversed in [false, true] {
        let outcome = scene.run_whole(reversed);
        assert!(outcome.clash.is_none(), "{outcome:#?}");
        assert!(outcome.stuck["R"].contains("held by H"), "{outcome:#?}");
        assert!(outcome.cancels.is_empty(), "{outcome:#?}");
    }
}

/// Two robots faulted on links, one on each line: the way round the first leads up
/// to the second, so `R` waits where it is rather than be sent to and fro between
/// the two.
#[test]
fn a_robot_between_two_faulted_ones_is_not_sent_to_and_fro() {
    let (nodes, links) = two_lines_side_by_side(&[0, 1, 2, 3, 4, 5, 6, 7, 8]);
    let scene = Scene::new(nodes, &links, Vec::new())
        .staying()
        .sent("H1", &["N3", "N4"])
        .sent("H2", &["U4", "U5"])
        .sent("R", &["N0", "N1", "N2", "N3", "N4", "N5", "N6", "N7", "N8"])
        .faulted("H1", 1, LIMIT)
        .faulted("H2", 1, LIMIT);
    for reversed in [false, true] {
        let outcome = scene.run_whole(reversed);
        assert!(outcome.clash.is_none(), "{outcome:#?}");
        assert!(outcome.cancels.is_empty(), "{outcome:#?}");
        assert!(outcome.stuck["R"].contains("held by H1"), "{outcome:#?}");
    }
}

/// `H` drives by `B`, which waits beside its link for the node `H` drives to, and stops on
/// its protective field there: neither drives on until `B` has gone, which has no way round.
/// Its field stands breached while `B` is there, or for good where something else is in it
/// too (`more_in_it`). `makes` has it say what else a robot of its kind does. Gives how
/// often `B` was sent off its work, and who drove to the end.
fn driven_past_one_in_its_field(
    makes: impl Fn(&mut RobotInput),
    more_in_it: bool,
    ticks: u32,
) -> (u32, BTreeSet<&'static str>) {
    let nodes = vec![
        at("P", 0.0, 0.0),
        at("Q", 1.0, 0.0),
        at("G", 2.0, 0.0),
        at("S", 0.5, 0.2),
        at("G2", 1.0, -1.0),
        wait_at("W", 0.5, 1.2),
    ];
    let mut links = vec![
        link("PQ", "P", "Q"),
        link("QG", "Q", "G"),
        link("SQ", "S", "Q"),
        link("QG2", "Q", "G2"),
    ];
    links.extend(two_way("SW", "S", "W"));
    let scene = Scene::new(nodes, &links, Vec::new())
        .staying()
        .sent("H", &["P", "Q", "G"])
        .sent("B", &["S", "Q", "G2"]);
    let mut core = scene.core();
    let places = scene.places();
    let mut bots = scene.bots(false);
    let mut waiting = HashMap::new();
    let mut outcome = Outcome::default();
    scene.set_up_whole(&mut core, &mut bots, &places, &mut waiting);
    let (mut breached, mut done) = (false, BTreeSet::new());
    for _ in 0..ticks {
        let apart = {
            let (h, b) = (bots[0].position(&places), bots[1].position(&places));
            (h.0 - b.0).hypot(h.1 - b.1)
        };
        breached = apart < 1.0 || more_in_it && breached;
        bots[0].down = breached.then_some(Down::Field);
        let mut inputs: Vec<RobotInput> =
            bots.iter_mut().map(|b| b.report_whole(&places)).collect();
        if breached {
            makes(&mut inputs[0]);
        }
        let decision = core.begin_tick(&inputs);
        for dispatch in &decision.dispatches {
            core.confirm_dispatch(dispatch.task_uuid, dispatch.robot_id);
            let bot = bots.iter_mut().find(|bot| bot.id == dispatch.robot_id);
            bot.expect("a robot").take(&dispatch.spec);
        }
        for verdict in &decision.interrupts {
            outcome.deliver(&mut bots, verdict);
        }
        core.finish_tick();
        for bot in &mut bots {
            bot.drive_on(&places);
            for event in &bot.events {
                if let RobotTaskEvent::TaskCompleted { task_id, .. } = event
                    && let Some(name) = waiting.remove(task_id)
                {
                    done.insert(name);
                }
            }
        }
        let all: Vec<&Bot> = bots.iter().collect();
        assert_eq!(meeting(&core, &all, &places), None);
    }
    assert!(!outcome.cancels.contains_key("H"), "{outcome:?}");
    (outcome.cancels.get("B").copied().unwrap_or(0), done)
}

/// The robot in the field gives way, the other drives on once it has gone, and then both
/// end their work: a robot of the fleet's own, whose alarm for the field refuses work once
/// it has stood long, and one of VDA 5050, which says no more than that its field is
/// breached.
#[test]
fn a_ring_a_protective_field_closes_is_driven_out_of() {
    let ours = |grade| {
        move |robot: &mut RobotInput| {
            robot.reported_alarms = vec![probe_fleet_interface::ReportedAlarm {
                code: "SAFETY_FIELD_SW_PROTECTIVE".to_owned(),
                grade,
                message: String::new(),
                recovery: probe_fleet_interface::AlarmRecovery::Auto,
                blocks_work: None,
                category: None,
                params: BTreeMap::new(),
            }];
        }
    };
    let ends = [
        driven_past_one_in_its_field(ours(probe_fleet_interface::AlarmGrade::Warning), false, 400),
        driven_past_one_in_its_field(ours(probe_fleet_interface::AlarmGrade::Danger), false, 400),
        driven_past_one_in_its_field(|_| {}, false, 400),
    ];
    let both = BTreeSet::from(["H", "B"]);
    assert_eq!(ends, [(1, both.clone()), (1, both.clone()), (1, both)]);
}

/// Where the other is not what stands in the field, its going frees nothing: it gives way
/// once and is not sent to and fro.
#[test]
fn a_robot_that_gave_way_to_a_field_in_vain_is_not_sent_to_and_fro() {
    let (cancels, done) = driven_past_one_in_its_field(|_| {}, true, 1_500);
    assert_eq!((cancels, done), (1, BTreeSet::new()));
}
