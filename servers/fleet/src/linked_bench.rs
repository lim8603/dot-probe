//! The linked bench: the fleet runtime, its adapters and virtual robots in one
//! process, on tokio's paused clock.
//!
//! What runs is the product's own: [`FleetRuntime::tick_gated`] with its actors,
//! the waits for the robots' answers and the ledger gate, and the adapter's side
//! of the protocol. The bench stands in for what is around them: the server's
//! loop and its boot sequence, the order ledger (in memory, see [`ledger`]), the
//! broker (see [`wire`]) and the upstream.
//!
//! A fleet run can be cut off at any tick and another started from the ledger,
//! the robots driving on meanwhile. A scene picks the moment by what happened
//! ([`Bench::until`]), not by the time.
//!
//! After every tick the bench holds the run to two rules, and a broken one fails
//! the test with all that was said and done until then:
//!
//! - Work ends in no failure and no hold: nothing a scene does here explains one,
//!   unless a robot lost its power with the work on it ([`Bench::may_give_up`]).
//! - An order not finished moves on, or an alarm about it or its robot stands.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use probe_host_interface::{HostOrder, HostOrderState, HostSystem, OrderStatusReport};
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::{RouteGraph, RouteLink, RouteNode};
use uuid::Uuid;

use crate::clock;
use crate::fleet_core::{DEFAULT_CLAIM_WINDOW_MS, DEFAULT_TICK_DT_MS, WorldParts};
use crate::host_queue::QueuedHost;
use crate::runtime::{FleetRuntime, WorldInstall};
use crate::session::RobotSession;
use crate::site_policy::AppliedPolicy;
use ledger::MemoryLedger;
use wire::{BenchRobot, STEP};

mod conduit;
mod ledger;
mod robot;
mod scenes;
mod scenes_ours;
mod vda;
mod wire;

const MAP: &str = "floor";
/// The solution that hands over.
const SOLUTION: &str = "line";
const TICK: Duration = Duration::from_millis(DEFAULT_TICK_DT_MS);
/// How long an order may stand still with no alarm about it. Longer than the window
/// restored work waits for its robot in, which is a wait of its own.
const STANDS_STILL: Duration = Duration::from_secs(90);

/// What was said and done, with the time since the bench began.
struct Log {
    began: Instant,
    lines: Mutex<Vec<String>>,
}

impl Log {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            began: clock::now(),
            lines: Mutex::default(),
        })
    }

    fn note(&self, what: &str) {
        let at = clock::since(self.began).as_secs_f64();
        let mut lines = self.lines.lock().expect("the log");
        lines.push(format!("{at:8.2}  {what}"));
    }
}

/// The floor and what the site set for it.
struct Site {
    nodes: Vec<RouteNode>,
    links: Vec<RouteLink>,
    /// The policy document the handover carries.
    policy: &'static str,
}

impl Site {
    fn world(&self) -> WorldInstall {
        let graph = RouteGraph::from_nodes_and_links(self.nodes.clone(), &self.links);
        WorldInstall {
            hash: Some(MAP.to_owned()),
            parts: WorldParts {
                planner: Box::new(AstarRouter::new(graph.clone())),
                graph,
                zones: Vec::new(),
                ports: Vec::new(),
                equipments: Vec::new(),
                protocols: Vec::new(),
                map: MAP.to_owned(),
                chargers: Vec::new(),
            },
        }
    }
}

/// One run of the fleet, from its start until it is cut off.
struct Run {
    fleet: FleetRuntime,
    host: QueuedHost,
}

/// See the module.
struct Bench {
    site: Site,
    robots: Vec<Arc<dyn BenchRobot>>,
    ledger: MemoryLedger,
    run: Option<Run>,
    log: Arc<Log>,
    next_tick: tokio::time::Instant,
    /// The last the upstream heard of each order handed in.
    orders: BTreeMap<String, Option<OrderStatusReport>>,
    /// By unfinished order: all that shows it move, and since when it is the same.
    unmoved: HashMap<String, (String, Instant)>,
    /// The fleet may give work up: fail it, or hold it for a person.
    may_give_up: bool,
    /// Moves the robots, whether a fleet runs or not.
    legs: tokio::task::JoinHandle<()>,
}

impl Bench {
    /// The floor with its robots on it and no fleet yet.
    fn new(site: Site, robots: Vec<Arc<dyn BenchRobot>>, log: Arc<Log>) -> Self {
        let moved = robots.clone();
        let legs = tokio::spawn(async move {
            let mut step = tokio::time::interval(STEP);
            loop {
                step.tick().await;
                for robot in &moved {
                    robot.step();
                }
            }
        });
        Self {
            site,
            robots,
            ledger: MemoryLedger::default(),
            run: None,
            log,
            next_tick: tokio::time::Instant::now(),
            orders: BTreeMap::new(),
            unmoved: HashMap::new(),
            may_give_up: false,
            legs,
        }
    }

    /// Starts a fleet run from what the ledger holds and hands the solution over
    /// to it. The steps and their order are the server's own at a boot and an
    /// `InitFleet`, with the fleet ticking between them.
    async fn start_fleet(&mut self) {
        assert!(self.run.is_none(), "one fleet at a time");
        self.log.note("--- the fleet starts");
        let mut fleet = FleetRuntime::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(RouteGraph::default())),
            Box::new(BasicTrafficManager::new()),
        );
        fleet.await_handover(Duration::from_secs(30), None);
        let host = QueuedHost::new("mes", HostSystem::Mes);
        fleet.set_host(Box::new(host.clone()));
        fleet.set_claim_window_ms(DEFAULT_CLAIM_WINDOW_MS);
        fleet.restore(self.ledger.read_back());
        fleet.retire_on_commit();
        self.run = Some(Run { fleet, host });
        self.tick().await;

        self.fleet().ready_for_service().expect("takes a solution");
        let roster = self.robots.iter().map(|r| r.declaration()).collect();
        self.fleet().apply_robot_roster(SOLUTION, roster, None);
        self.tick().await;
        let world = self.site.world();
        self.fleet().install_world(world);
        self.tick().await;
        for asked in self.fleet().unconnected_channels() {
            let layouts = self.fleet().bundle_shelf();
            let robot = self.robots.iter().find(|r| r.id() == asked.robot_id);
            let port = robot.expect("a robot of the roster").open(layouts);
            let session = RobotSession::new(port).with_serial_number(asked.serial_number);
            self.fleet().register_robot(session);
        }
        self.tick().await;
        let policy = AppliedPolicy::read(self.site.policy).expect("a policy");
        assert!(policy.ignored.is_empty(), "{:?}", policy.ignored);
        self.fleet().apply_policy(policy);
        self.tick().await;
        self.fleet().begin_service(SOLUTION).expect("serves");
    }

    /// Cuts the fleet run off after a tick the ledger holds, as a power cut
    /// would: nobody is told, and what was on its way is lost.
    fn cut_fleet(&mut self) {
        self.log.note("--- the fleet is cut off");
        for order in self.orders.keys() {
            assert!(self.ledger.holds(order), "{order} is not in the ledger yet");
        }
        self.run = None;
        for robot in &self.robots {
            robot.close();
        }
        self.unmoved.clear();
    }

    fn fleet(&mut self) -> &mut FleetRuntime {
        &mut self.run.as_mut().expect("a fleet runs").fleet
    }

    /// The upstream hands `order` in.
    fn submit(&mut self, order: HostOrder) {
        self.log.note(&format!("the upstream orders {order:?}"));
        self.orders.insert(order.external_id.clone(), None);
        let run = self.run.as_ref().expect("a fleet runs");
        run.host.submit(order.with_order_id(Uuid::new_v4()));
    }

    fn is_completed(&self, order: &str) -> bool {
        let told = self.orders[order].as_ref();
        told.is_some_and(|told| told.state == HostOrderState::Completed)
    }

    /// Lets the next tick come and, with a fleet running, does what the server's
    /// loop does in one.
    async fn tick(&mut self) {
        self.next_tick += TICK;
        tokio::time::sleep_until(self.next_tick).await;
        assert!(!self.legs.is_finished(), "a robot's step panicked");
        let Some(run) = &mut self.run else { return };
        run.fleet.retire_finished(&self.ledger.take_committed());
        run.fleet.tick_gated(Some(&mut self.ledger)).await;
        let offer = run
            .fleet
            .ledger_offer(|stamps| stamps.iter().map(|(order, _)| *order).collect());
        self.ledger.commit(offer);
        for event in run.fleet.take_events() {
            let mut event = serde_json::to_value(event).expect("an event");
            let kind = event["type"].as_str().unwrap_or_default();
            if ["Mission", "Task", "Alarm"]
                .iter()
                .any(|k| kind.starts_with(k))
            {
                event.as_object_mut().expect("fields").remove("envelope");
                self.log.note(&format!("the fleet records {event}"));
            }
        }
        for (order, told) in &mut self.orders {
            let now = run.host.status_of(order);
            if now.is_some() && now != *told {
                self.log.note(&format!("the upstream hears {now:?}"));
                *told = now;
            }
        }
        self.judge();
    }

    /// Ticks until `done`, which must come within `within`.
    async fn until(&mut self, within: Duration, what: &str, done: impl Fn(&Self) -> bool) {
        let from = clock::now();
        while !done(self) {
            if clock::since(from) >= within {
                self.fail(&format!("not within {within:?}: {what}"));
            }
            self.tick().await;
        }
        self.log.note(&format!("--- {what}"));
    }

    async fn pass(&mut self, time: Duration) {
        let from = clock::now();
        while clock::since(from) < time {
            self.tick().await;
        }
    }

    /// Holds the fleet to the rules of the module.
    fn judge(&mut self) {
        let Some(run) = &self.run else { return };
        for told in self.orders.values().flatten() {
            if told.state.is_final() && told.state != HostOrderState::Completed && !self.may_give_up
            {
                self.fail(&format!(
                    "{} ended {:?} though nothing was wrong with its robot: {:?}, {:?}",
                    told.external_id, told.state, told.end_reason, told.detail
                ));
            }
        }
        let held = run.fleet.held_missions();
        if !held.is_empty() && !self.may_give_up {
            self.fail(&format!(
                "held though nothing was wrong with its robot: {held:?}"
            ));
        }

        let now = clock::now();
        let mut unmoved = HashMap::new();
        let robots: Vec<Uuid> = self.robots.iter().map(|robot| robot.id()).collect();
        for order in self.ledger.under_way(&robots) {
            let mut shows = order.text;
            let mut about = vec![order.external_id.to_owned(), order.order_id.to_string()];
            for robot in self
                .robots
                .iter()
                .filter(|r| order.robots.contains(&r.id()))
            {
                let (x, y) = robot.standing();
                shows = format!("{shows}\n{x:.2} {y:.2}");
                about.push(robot.id().to_string());
            }
            let same = self.unmoved.remove(order.external_id);
            let same = same.filter(|(was, _)| *was == shows);
            let since = same.map_or(now, |(_, since)| since);
            let mut alarms = run.fleet.active_alarms();
            if now.duration_since(since) >= STANDS_STILL
                && !alarms.any(|a| {
                    about.contains(&a.source) || a.params.values().any(|v| about.contains(v))
                })
            {
                self.fail(&format!(
                    "{} has stood still for {STANDS_STILL:?} with no alarm about it",
                    order.external_id
                ));
            }
            unmoved.insert(order.external_id.to_owned(), (shows, since));
        }
        self.unmoved = unmoved;
    }

    /// Fails the test with all that was said and done.
    fn fail(&self, why: &str) -> ! {
        let lines = self.log.lines.lock().expect("the log").join("\n");
        panic!("{why}\n\n{lines}\n\n{why}");
    }
}
