//! The linked bench: the fleet runtime, its adapters and virtual robots in one
//! process, on tokio's paused clock.
//!
//! What runs is the product's own: [`FleetRuntime::tick_gated`] with its actors,
//! the waits for the robots' answers and the ledger gate, and the adapter's side
//! of the protocol. The bench stands in for what is around them: the server's
//! loop and its boot sequence, the order ledger (in memory, see [`ledger`]), the
//! broker (see [`wire`]) and the upstream.
//!
//! A fleet run can be cut off after any tick, or at a place inside one ([`Cut`]), and
//! another started from the ledger, the robots driving on meanwhile. A scene picks
//! the moment by what happened ([`Bench::until`]), not by the time.
//!
//! After every tick the bench holds the run to eight rules, and a broken one fails
//! the test with all that was said and done until then. The [`Witness`] says what
//! really became of the work.
//!
//! - Work whose payload may be aboard a robot goes to no other robot.
//! - An order not finished moves on, is held, or an alarm about it or its robot stands.
//! - An order is done only once a robot did it.
//! - Work ends in no failure and no hold, unless the upstream withdrew it or a robot lost
//!   its power with the work on it ([`Bench::may_give_up`]): nothing else a scene does
//!   here explains one.
//! - An order whose payload may be aboard ends in no failure and no cancel: it is held,
//!   for a person to see to the payload.
//! - No two robots are at the same task.
//!
//! - No robot that does as it is told, and says what is so, stands under an alarm that
//!   its places do not add up or that it moves on its own.
//! - An order whose withdrawal the upstream was told is refused does not end withdrawn,
//!   and is held only where the site has its robot wait.
//! - Once the upstream has given a payload another destination, no robot is sent to put it
//!   down at the one before.
//!
//! And no two robots drive into each other: no robot of the bench has a scanner, which
//! would stop it.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use probe_charger::StubCharger;
use probe_fleet_interface::capability;
use probe_host_interface::{
    HostOrder, HostOrderState, HostRejectionReason, HostSystem, HostWithdrawal, OrderStatusReport,
};
use probe_router_astar::AstarRouter;
use probe_scheduler_greedy::GreedyScheduler;
use probe_traffic_basic::BasicTrafficManager;
use probe_world::{RouteGraph, RouteLink, RouteNode, Zone};
use uuid::Uuid;

use crate::clock;
use crate::estop_latch::{EstopLatch, Stored, StoredStop};
use crate::fleet_core::{
    CHARGE_SOC_JUMP_CODE, DEFAULT_CLAIM_WINDOW_MS, DEFAULT_TICK_DT_MS, DestinationRefusal,
    OrderKey, POSITION_IMPLAUSIBLE_CODE, WorldParts,
};
use crate::host_queue::QueuedHost;
use crate::order::OrderSource;
use crate::payload_hold::Settlement;
use crate::runtime::{FleetRuntime, WorldInstall};
use crate::session::RobotSession;
use crate::site_policy::AppliedPolicy;
use crate::wire::HeldMission;
pub(crate) use ledger::MemoryLedger;
use ledger::UnderWay;
pub(crate) use ledger::tasks_of;
use wire::{BenchRobot, STEP};
use witness::{WatchedPort, Witness};

#[cfg(feature = "serve")]
mod against_database;
mod conduit;
mod ledger;
mod random;
mod robot;
mod scenes;
mod scenes_between_nodes;
mod scenes_by_hand;
mod scenes_elsewhere;
mod scenes_estop;
mod scenes_giving_way;
mod scenes_misplaced;
mod scenes_ours;
mod scenes_overlap;
mod scenes_places;
mod scenes_refused;
mod scenes_rejoin;
mod scenes_scans;
mod scenes_set_pose;
mod scenes_strays;
mod scenes_unanswered;
mod scenes_vda_word;
#[cfg(feature = "serve")]
mod scenes_waiting;
mod scenes_withdrawn;
mod vda;
mod wire;
mod witness;

const MAP: &str = "floor";
/// The solution that hands over.
const SOLUTION: &str = "line";
const TICK: Duration = Duration::from_millis(DEFAULT_TICK_DT_MS);
/// How long after a tick the robots' actors start, which look at their robot from then on
/// at a fixed pace. What two sides do in the same instant goes either way: looking as a
/// tick reads what they saw or sends them work, a run would not repeat.
const OFF_THE_TICK: Duration = Duration::from_millis(7);
/// The window a restarted fleet waits for its robots in.
const CLAIM_WINDOW: Duration = Duration::from_millis(DEFAULT_CLAIM_WINDOW_MS);
/// Past that window, and short of [`STANDS_STILL`].
const PAST_THE_WINDOW: Duration = CLAIM_WINDOW.saturating_add(Duration::from_secs(15));
/// How long an order may stand still with no alarm about it. Longer than the window
/// restored work waits for its robot in, which is a wait of its own.
const STANDS_STILL: Duration = CLAIM_WINDOW.saturating_add(Duration::from_secs(30));

/// How long a started fleet serves before it has read its stored emergency stops.
const STOPS_READ_AFTER: Duration = Duration::from_secs(3);

/// How the words begin that a bench ends with where two robots drove into each other and no
/// fleet could know of it. That breaks no rule, and what comes after tells nothing more: a
/// scanner, which the robots of the bench do not have, would have stopped one short.
const UNFORESEEN: &str = "nothing told the fleet: ";

/// How long into a tick a run is cut off that is to go while it waits for an answer. All
/// before that wait takes no time on a paused clock, and the wait is a little longer than
/// this: a message that takes no time has reached its robot, and no answer has come.
const WAITING: Duration = Duration::from_millis(45);

/// The places inside a tick a fleet run is cut off at. Between them they tell apart all
/// that the ledger and a robot can know of work the fleet has decided on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cut {
    /// An order's work is decided and written, and not sent.
    Written,
    /// Work is sent, and its answer awaited in the tick that sent it: nothing written
    /// says it went out.
    Sent,
    /// An answer that work was taken is in, and not written.
    Answered,
}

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

/// What the fleet database would hold of the stops of `latch`.
fn stored_stops(latch: &EstopLatch) -> Stored {
    let state = latch.state();
    let stops = state.stops.iter().map(|stop| StoredStop {
        id: stop.id,
        scope: stop.scope,
        by: stop.by.clone(),
        cause: stop.cause.clone(),
        since_ms: stop.since_ms,
        released: stop.released.clone(),
        robots: stop.robots.clone(),
    });
    Stored {
        stops: stops.collect(),
        owed: state.owed().collect(),
        released: state.released.clone(),
        resumed: state.resumed.clone(),
    }
}

/// The policy of a site that takes the withdrawal of an order whose payload is aboard, and
/// holds the order.
const HOLDS_WHEN_WITHDRAWN: &str = r#"{"payload_hold": {"on_cancel": "accept_hold"}}"#;

/// The floor and what the site set for it.
struct Site {
    nodes: Vec<RouteNode>,
    links: Vec<RouteLink>,
    /// The policy document the handover carries.
    policy: &'static str,
}

impl Site {
    /// Where the node `id` is.
    fn place(&self, id: &str) -> (f64, f64) {
        let mut nodes = self.nodes.iter();
        let node = nodes.find(|node| node.id == id);
        let node = node.expect("a node of the site");
        (node.position.x, node.position.y)
    }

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

/// A request of the upstream's to have a payload go elsewhere that it has no answer to.
struct Elsewhere {
    request: String,
    to: String,
    /// The fleet run took it, and answers once the ledger holds it.
    taken: bool,
}

/// One run of the fleet, from its start until it is cut off.
struct Run {
    fleet: FleetRuntime,
    host: QueuedHost,
}

/// See the module.
struct Bench {
    site: Site,
    /// The chargers on the floor, by name, and where a robot stands at each.
    chargers: Vec<(String, (f64, f64))>,
    /// The zones on the floor.
    zones: Vec<Zone>,
    robots: Vec<Arc<dyn BenchRobot>>,
    witness: Arc<Witness>,
    ledger: MemoryLedger,
    run: Option<Run>,
    log: Arc<Log>,
    next_tick: tokio::time::Instant,
    /// The last the upstream heard of each order handed in.
    orders: BTreeMap<String, Option<OrderStatusReport>>,
    /// By order: the robots that could do it, or the one it names.
    could_do: HashMap<String, Vec<Uuid>>,
    /// The robots on the floor that the solution has not named yet (see [`Self::join`]).
    yet_to_join: BTreeSet<Uuid>,
    /// The orders the upstream withdrew, but for those last refused.
    withdrawn: BTreeSet<String>,
    /// The last the upstream asked to withdraw each order by, and how many times it has
    /// asked for any.
    asked: BTreeMap<String, HostWithdrawal>,
    requests: usize,
    /// By order: where it was asked to take its payload last, with no answer yet.
    elsewhere: BTreeMap<String, Elsewhere>,
    /// How many of those requests were taken, and how many were refused, by why.
    changes: BTreeMap<String, usize>,
    /// The held orders a person settled.
    settled: BTreeSet<String>,
    /// The emergency stops as the fleet database holds them, while no fleet runs.
    stops: Stored,
    /// By unfinished order: all that shows it move, and since when it is the same with no
    /// alarm about it.
    unmoved: HashMap<String, (String, Instant)>,
    /// The fleet may give work up: fail it, or hold it for a person.
    may_give_up: bool,
    /// A robot says what is not so, or moves on its own: the fleet may stand an alarm that
    /// it does.
    may_accuse: bool,
    /// Moves the robots, whether a fleet runs or not.
    legs: tokio::task::JoinHandle<()>,
}

impl Drop for Bench {
    /// The robots would go on for as long as the test runs, at each bench's cost.
    fn drop(&mut self) {
        self.legs.abort();
    }
}

impl Bench {
    /// The floor with its robots on it and no fleet yet.
    fn new(site: Site, robots: Vec<Arc<dyn BenchRobot>>, log: Arc<Log>) -> Self {
        let moved = robots.clone();
        let witness = Arc::new(Witness::default());
        let sees = Arc::clone(&witness);
        let legs = tokio::spawn(async move {
            let mut step = tokio::time::interval(STEP);
            loop {
                step.tick().await;
                for robot in &moved {
                    robot.step();
                    sees.step(robot.id(), robot.standing(), robot.last_word());
                }
            }
        });
        Self {
            site,
            chargers: Vec::new(),
            zones: Vec::new(),
            robots,
            witness,
            ledger: MemoryLedger::default(),
            run: None,
            log,
            next_tick: tokio::time::Instant::now(),
            orders: BTreeMap::new(),
            could_do: HashMap::new(),
            yet_to_join: BTreeSet::new(),
            withdrawn: BTreeSet::new(),
            asked: BTreeMap::new(),
            requests: 0,
            elsewhere: BTreeMap::new(),
            changes: BTreeMap::new(),
            settled: BTreeSet::new(),
            stops: Stored::default(),
            unmoved: HashMap::new(),
            may_give_up: false,
            may_accuse: false,
            legs,
        }
    }

    /// The fleet ran here before, with `robot` standing where it does: on the very first day
    /// a robot is heard for a minute before its place is believed.
    fn knows(&mut self, robot: &dyn BenchRobot) {
        self.ledger.knows_place(robot.id(), robot.standing());
    }

    /// Starts a fleet run from what the ledger holds and hands the solution over
    /// to it. The steps and their order are the server's own at a boot and an
    /// `InitFleet`, with the fleet ticking between them.
    async fn start_fleet(&mut self) {
        self.start_fleet_and(None).await;
    }

    /// [`Self::start_fleet`]; with `early` the stored emergency stops are read before the
    /// fleet knows of any robot, and `early` is done to them then.
    async fn start_fleet_and(&mut self, early: Option<&dyn Fn(&EstopLatch)>) {
        assert!(self.run.is_none(), "one fleet at a time");
        self.log.note("--- the fleet starts");
        let mut fleet = FleetRuntime::new(
            Box::new(GreedyScheduler::new()),
            Box::new(AstarRouter::new(RouteGraph::default())),
            Box::new(BasicTrafficManager::new()),
        );
        let stops_to_read = self.stops != Stored::default();
        if stops_to_read {
            fleet.estop_latch().await_stored();
        }
        fleet.await_handover(Duration::from_secs(30), None);
        let host = QueuedHost::new("mes", HostSystem::Mes);
        self.ledger.connect(&host);
        fleet.set_host(Box::new(host.clone()));
        fleet.set_claim_window_ms(DEFAULT_CLAIM_WINDOW_MS);
        fleet.restore(self.ledger.read_back());
        fleet.retire_on_commit();
        self.run = Some(Run { fleet, host });
        self.tick().await;
        if let Some(early) = early {
            early(&self.read_stops());
            self.tick().await;
        }

        self.fleet().ready_for_service().expect("takes a solution");
        self.name_robots();
        self.tick().await;
        let mut world = self.site.world();
        for (id, at) in &self.chargers {
            let charger = StubCharger::new(id.as_str(), *at, 7_000.0);
            world.parts.chargers.push(Box::new(charger));
        }
        world.parts.zones.clone_from(&self.zones);
        self.fleet().install_world(world);
        self.tick().await;
        self.connect_robots().await;
        self.tick().await;
        let policy = AppliedPolicy::read(self.site.policy).expect("a policy");
        assert!(policy.ignored.is_empty(), "{:?}", policy.ignored);
        self.fleet().apply_policy(policy);
        self.tick().await;
        self.fleet().begin_service(SOLUTION).expect("serves");
        if stops_to_read && early.is_none() {
            Box::pin(self.pass(STOPS_READ_AFTER)).await;
            self.read_stops();
        }
    }

    /// Has the fleet read the stops its database holds.
    fn read_stops(&mut self) -> Arc<EstopLatch> {
        let stops = std::mem::take(&mut self.stops);
        let latch = self.fleet().estop_latch();
        latch.restore(stops);
        latch.mark_read();
        latch
    }

    /// Hands the fleet the roster of the solution.
    fn name_robots(&mut self) {
        let robots = self.robots.iter();
        let named = robots.filter(|robot| !self.yet_to_join.contains(&robot.id()));
        let roster = named.map(|robot| robot.declaration()).collect();
        self.fleet().apply_robot_roster(SOLUTION, roster, None);
    }

    /// The solution names `robot`, which stood on the floor unnamed.
    async fn join(&mut self, robot: Uuid) {
        self.log.note(&format!("--- robot {robot} joins"));
        assert!(self.yet_to_join.remove(&robot), "it was named before");
        self.name_robots();
        self.tick().await;
        self.connect_robots().await;
    }

    /// Opens the channel of each robot of the roster that has none.
    async fn connect_robots(&mut self) {
        tokio::time::sleep(OFF_THE_TICK).await;
        let mut asked = self.fleet().unconnected_channels();
        asked.sort_by_key(|asked| asked.robot_id);
        for asked in asked {
            let layouts = self.fleet().bundle_shelf();
            let robot = self.robots.iter().find(|r| r.id() == asked.robot_id);
            let port = robot.expect("a robot of the roster").open(layouts);
            let port = Box::new(WatchedPort::new(port, &self.witness));
            let session = RobotSession::new(port)
                .with_serial_number(asked.serial_number)
                .with_first_place_checked();
            self.fleet().register_robot(session);
        }
    }

    /// Cuts the fleet run off as a power cut would: nobody is told, and what was on its
    /// way is lost. Between two ticks the ledger holds all the last one decided.
    fn cut_fleet(&mut self) {
        self.log.note("--- the fleet is cut off");
        let latch = self.fleet().estop_latch();
        self.stops = stored_stops(&latch);
        self.run = None;
        for held in self.ledger.holds() {
            self.log.note(&format!("the ledger holds {held}"));
        }
        self.ledger.disconnect();
        // What was taken and not written is gone, and is asked for again.
        for (order, asked) in &mut self.elsewhere {
            if std::mem::take(&mut asked.taken)
                && let Some(goes) = self.ledger.destination_of(order)
            {
                let at = self.site.place(&goes);
                self.witness.goes_to(order, &goes, at);
            }
        }
        self.witness.forget_words();
        for robot in &self.robots {
            robot.close();
        }
        self.unmoved.clear();
    }

    /// Ticks until a tick comes to `place`, and cuts the fleet run off there.
    async fn cut_fleet_at(&mut self, place: Cut) {
        let from = clock::now();
        while !self.tick_up_to(Some(place)).await {
            if clock::since(from) >= STANDS_STILL {
                self.fail(&format!("no tick came to {place:?}"));
            }
        }
        self.log.note(&format!("--- {place:?}"));
        self.cut_fleet();
    }

    fn fleet(&mut self) -> &mut FleetRuntime {
        &mut self.run.as_mut().expect("a fleet runs").fleet
    }

    /// The work held for a person.
    fn held(&self) -> Vec<HeldMission> {
        let run = self.run.as_ref().expect("a fleet runs");
        run.fleet.held_missions()
    }

    /// A person takes the payload `held` is about off its robot.
    fn settle_held(&mut self, held: &HeldMission) {
        self.log
            .note(&format!("a person settles {}", held.external_id));
        let mission = held.mission_id.parse().expect("a mission's id");
        let place = "beside the robot".to_owned();
        let taken = self
            .fleet()
            .settle_held(mission, &Settlement::Elsewhere { place });
        taken.expect("a held mission");
        self.settled.insert(held.external_id.clone());
    }

    /// The upstream hands `order` in.
    fn submit(&mut self, order: HostOrder) {
        self.log.note(&format!("the upstream orders {order:?}"));
        self.orders.insert(order.external_id.clone(), None);
        let id = order.order_id.unwrap_or_else(Uuid::new_v4);
        let order = order.with_order_id(id);
        self.witness.follow(&order, |place| self.site.place(place));
        let handles = !order.steps.is_empty();
        let could_do = self.robots.iter().filter(|robot| {
            let robot = robot.declaration();
            order
                .pinned_robot()
                .is_none_or(|serial| serial == robot.serial_number)
                && (!handles || robot.capabilities.has(capability::LOAD_HANDLING))
        });
        let could_do = could_do.map(|robot| robot.id()).collect();
        self.could_do.insert(order.external_id.clone(), could_do);
        self.ledger.receive(&order);
        let run = self.run.as_ref().expect("a fleet runs");
        run.host.submit(order);
    }

    /// The upstream withdraws `order`, as a request of its own each time.
    fn withdraw(&mut self, order: &str) {
        self.requests += 1;
        let request = HostWithdrawal::new(order, format!("m-{}", self.requests));
        self.log
            .note(&format!("the upstream withdraws: {request:?}"));
        assert!(self.ledger.withdraw(&request), "{order} has ended");
        self.withdrawn.insert(order.to_owned());
        let message = request.message_id.as_deref().expect("its id");
        let run = self.run.as_ref().expect("a fleet runs");
        run.host.cancel_request(order, message);
        self.asked.insert(order.to_owned(), request);
    }

    /// The upstream asks for the payload of `order` to go to `to`, as a request of its own
    /// each time, and asks again until it has an answer. Says why the fleet refuses, if it
    /// does at once.
    fn send_elsewhere(&mut self, order: &str, to: &str) -> Result<(), DestinationRefusal> {
        self.requests += 1;
        let request = format!("m-{}", self.requests);
        self.log
            .note(&format!("the upstream sends {order} to {to}: {request}"));
        let asked = Elsewhere {
            request,
            to: to.to_owned(),
            taken: false,
        };
        self.elsewhere.insert(order.to_owned(), asked);
        self.ask_elsewhere(order)
    }

    fn ask_elsewhere(&mut self, order: &str) -> Result<(), DestinationRefusal> {
        let asked = &self.elsewhere[order];
        let (to, request) = (asked.to.clone(), asked.request.clone());
        let key = OrderKey::External {
            source: OrderSource::Mes,
            external_id: order.to_owned(),
        };
        let fleet = self.fleet();
        let answer = fleet.change_destination(&key, &to, Some(&request));
        // As the server does: the ledger knows of orders that no tick has taken in yet.
        let answer = answer.map_err(|why| match why {
            DestinationRefusal::Unknown if self.ledger.is_open(order) => {
                DestinationRefusal::NotTakenIn
            }
            why => why,
        });
        if answer != Err(DestinationRefusal::NotTakenIn) {
            self.log.note(&format!("the fleet answers {answer:?}"));
        }
        match answer {
            Ok(_) => {
                self.witness.goes_to(order, &to, self.site.place(&to));
                let asked = self.elsewhere.get_mut(order).expect("asked");
                asked.taken = true;
                Ok(())
            }
            Err(DestinationRefusal::NotTakenIn) => Err(DestinationRefusal::NotTakenIn),
            Err(why) => {
                self.elsewhere.remove(order);
                *self.changes.entry(format!("{why:?}")).or_default() += 1;
                Err(why)
            }
        }
    }

    /// Hears the answer to each request to send a payload elsewhere that the ledger holds by
    /// now, and asks again by those no fleet run has taken.
    fn hear_of_elsewhere(&mut self) {
        let mut again = Vec::new();
        for (order, asked) in std::mem::take(&mut self.elsewhere) {
            let goes = self.ledger.destination_of(&order);
            if asked.taken && goes.as_ref().is_none_or(|goes| *goes == asked.to) {
                *self.changes.entry("taken".to_owned()).or_default() += 1;
                continue;
            }
            if !asked.taken {
                again.push(order.clone());
            }
            self.elsewhere.insert(order, asked);
        }
        for order in again {
            let _ = self.ask_elsewhere(&order);
        }
    }

    /// Whether the upstream was told that its last request to withdraw `order` is refused.
    fn is_refused(&self, order: &str) -> bool {
        let asked = self.asked.get(order);
        asked.is_some_and(|request| self.ledger.is_refused(request))
    }

    /// Whether the site has a robot wait, held, once the withdrawal of its order is refused.
    fn waits_once_refused(&self) -> bool {
        self.site.policy.contains("refuse_wait")
    }

    /// What the upstream last heard of `order`.
    fn state_of(&self, order: &str) -> Option<HostOrderState> {
        self.orders[order].as_ref().map(|told| told.state)
    }

    fn is_completed(&self, order: &str) -> bool {
        self.state_of(order) == Some(HostOrderState::Completed)
    }

    /// Lets the next tick come and, with a fleet running, does what the server's
    /// loop does in one.
    async fn tick(&mut self) {
        self.tick_up_to(None).await;
    }

    /// [`Self::tick`], which goes no further than `cut` if it comes there. Returns
    /// whether it did.
    async fn tick_up_to(&mut self, cut: Option<Cut>) -> bool {
        self.next_tick += TICK;
        tokio::time::sleep_until(self.next_tick).await;
        assert!(!self.legs.is_finished(), "a robot's step panicked");
        self.ledger.tick = Some(clock::now());
        let Some(run) = &mut self.run else {
            return false;
        };
        run.fleet.retire_finished(&self.ledger.take_committed());
        let written = (cut == Some(Cut::Written)).then(|| self.ledger.cut_once_written());
        let tick = run.fleet.tick_gated(Some(&mut self.ledger));
        let whole = match (cut, written) {
            (Some(Cut::Written), Some(written)) => tokio::select! {
                biased;
                report = tick => Some(report),
                () = written.notified() => None,
            },
            (Some(Cut::Sent), _) => tokio::time::timeout(WAITING, tick).await.ok(),
            _ => Some(tick.await),
        };
        let Some(report) = whole else { return true };
        if cut == Some(Cut::Answered) && report.dispatched > 0 {
            return true;
        }
        let offer = run
            .fleet
            .ledger_offer(|stamps| stamps.iter().map(|(order, _)| *order).collect());
        self.ledger.hand_over(offer);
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
        let mut ended = Vec::new();
        for (order, told) in &mut self.orders {
            let last = self.ledger.status_of(order);
            let now = last.map(|(_, now)| now);
            if now.is_some() && now != told.as_ref() {
                self.log.note(&format!("the upstream hears {now:?}"));
                *told = now.cloned();
                ended.extend(last.filter(|(_, now)| now.state.is_final()).cloned());
            }
        }
        self.hear_of_elsewhere();
        let refused = self.withdrawn.iter().filter(|order| self.is_refused(order));
        for order in refused.cloned().collect::<Vec<_>>() {
            self.withdrawn.remove(&order);
        }
        self.judge(&ended);
        false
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

    /// The codes and variants of the alarms that say why `order` does not move on: one that names it
    /// or a robot it has to do with. An order no robot has waits for one of those that
    /// could do it, so there one stands about each of them, or about the payload held on
    /// it or the order it is on.
    fn told_why(&self, order: &UnderWay<'_>) -> Vec<String> {
        let run = self.run.as_ref().expect("a fleet runs");
        let lists = |value: &str, name: &str| value.split(", ").any(|one| one == name);
        let naming = |name: &str| -> Vec<String> {
            let alarms = run.fleet.active_alarms();
            // A battery that reads wrong keeps nobody from anything, and the robots of the
            // bench charge faster than any charger does.
            alarms
                .filter(|a| a.code.to_string() != CHARGE_SOC_JUMP_CODE)
                .filter(|a| a.source == name || a.params.values().any(|v| lists(v, name)))
                .map(|a| match a.params.get("variant") {
                    Some(variant) => format!("{} {variant}", a.code),
                    None => a.code.to_string(),
                })
                .collect()
        };
        let held = run.fleet.held_missions();
        let ids: Vec<Uuid> = self.robots.iter().map(|robot| robot.id()).collect();
        let under_way = self.ledger.under_way(&ids);
        let about_robot = |robot: &Uuid| {
            let on = under_way.iter().filter(|on| on.robots.contains(robot));
            let of_order = on.flat_map(|on| naming(on.external_id));
            let robot = robot.to_string();
            let holds = held.iter().filter(|held| held.robot_id == robot);
            let of_held = holds.flat_map(|held| naming(&held.external_id));
            let of_work = of_held.chain(of_order);
            of_work.chain(naming(&robot)).collect::<Vec<_>>()
        };
        let mut codes = naming(order.external_id);
        codes.extend(naming(&order.order_id.to_string()));
        if order.robots.is_empty() {
            let each: Vec<_> = self.could_do[order.external_id]
                .iter()
                .map(about_robot)
                .collect();
            if each.iter().all(|codes| !codes.is_empty()) {
                codes.extend(each.into_iter().flatten());
            }
        } else {
            codes.extend(order.robots.iter().flat_map(about_robot));
        }
        codes
    }

    /// Whether `told` refuses an order because the fleet run knows where none of its
    /// robots is, and it does not, in a tick that began at `began`. See ADR-034.
    fn knows_no_place(&self, told: &OrderStatusReport, began: Instant) -> bool {
        told.reason == Some(HostRejectionReason::PositionUnknown)
            && !self.witness.heard_any_before(began)
    }

    /// Holds the fleet to the rules of the module after a tick, with the orders whose ending
    /// the upstream has heard of since the last, each with when the tick that ended it began.
    fn judge(&mut self, ended: &[(Instant, OrderStatusReport)]) {
        let Some(run) = &self.run else { return };
        if let Some(why) = self.witness.take_broken() {
            self.fail(&why);
        }
        for &(began, ref told) in ended {
            let order = &told.external_id;
            if told.state == HostOrderState::Completed && !self.witness.was_delivered(order) {
                self.fail(&format!("{order} is said to be done, and no robot did it"));
            }
            if told.state == HostOrderState::Completed || self.knows_no_place(told, began) {
                continue;
            }
            let ended = format!(
                "{order} ended {:?}: {:?}, {:?}",
                told.state, told.end_reason, told.detail
            );
            let carrier = self.witness.carrier(order, began).filter(|carrier| {
                let mut robots = self.robots.iter();
                let empty = robots.any(|robot| robot.id() == *carrier && robot.reads_empty());
                // Its pick failed, say.
                !(empty && self.witness.is_loaded_by_robot(order))
            });
            if let Some(robot) = carrier.filter(|_| !self.settled.contains(order)) {
                self.fail(&format!("{ended}, its payload aboard robot {robot}"));
            }
            let withdrawn =
                told.state == HostOrderState::Cancelled && self.withdrawn.contains(order);
            // What a person takes off a robot that waits with it ends as they left it.
            let waited = self.waits_once_refused() && self.settled.contains(order);
            if !withdrawn && !waited && !self.may_give_up {
                self.fail(&format!("{ended}, though nothing was wrong with its robot"));
            }
        }
        let mut alarms = run.fleet.active_alarms();
        let accuses = alarms.find(|a| {
            a.code.as_str() == POSITION_IMPLAUSIBLE_CODE || a.params.contains_key("moved_m")
        });
        if let Some(alarm) = accuses.filter(|_| !self.may_accuse) {
            self.fail(&format!(
                "a robot is accused that did as it was told and said so: {alarm:?}"
            ));
        }
        let held = run.fleet.held_missions();
        let mut unasked = held.iter();
        let unasked = unasked.find(|held| {
            let waits = self.waits_once_refused() && self.is_refused(&held.external_id);
            !waits && !self.withdrawn.contains(&held.external_id)
        });
        if let Some(held) = unasked.filter(|_| !self.may_give_up) {
            self.fail(&format!(
                "held though nothing was wrong with its robot: {held:?}"
            ));
        }

        let now = clock::now();
        let mut unmoved = HashMap::new();
        let robots: Vec<Uuid> = self.robots.iter().map(|robot| robot.id()).collect();
        for order in self.ledger.under_way(&robots) {
            if held
                .iter()
                .any(|held| held.external_id == order.external_id)
            {
                continue;
            }
            let mut shows = order.text.clone();
            // Work that waits for a robot moves on as those do that could take it.
            let robots = if order.robots.is_empty() {
                &self.could_do[order.external_id]
            } else {
                &order.robots
            };
            for robot in self.robots.iter().filter(|r| robots.contains(&r.id())) {
                let (x, y) = robot.standing();
                shows = format!("{shows}\n{x:.2} {y:.2} {:.2}", robot.charge());
            }
            let same = self.unmoved.get(order.external_id);
            let same = same.filter(|(was, _)| *was == shows);
            // The time counts from when the last alarm about it went.
            let same = same.filter(|_| self.told_why(&order).is_empty());
            let since = same.map_or(now, |(_, since)| *since);
            if now.duration_since(since) >= STANDS_STILL {
                self.fail(&format!(
                    "{} has stood still for {STANDS_STILL:?} with no alarm about it",
                    order.external_id
                ));
            }
            unmoved.insert(order.external_id.to_owned(), (shows, since));
        }
        self.unmoved = unmoved;
        // Last, so that a rule broken in the same tick is not lost beside it.
        if let Some(why) = self.witness.take_unforeseen() {
            self.fail(&format!("{UNFORESEEN}{why}"));
        }
    }

    /// Fails the test with all that was said and done.
    fn fail(&self, why: &str) -> ! {
        let lines = self.log.lines.lock().expect("the log").join("\n");
        panic!("{why}\n\n{lines}\n\n{why}");
    }
}
