//! Runs of the linked bench that a seed decides whole: the floor, the robots and how
//! late their messages are, the orders, and when the upstream withdraws one or gives its
//! payload another destination, a robot goes out of reach, a person takes one over and brings it elsewhere, and the fleet is cut
//! off.
//!
//! What tends to break is where these meet, so most of them come together, within
//! [`TOGETHER`] of each other. The rules of the bench hold after every tick. At the end
//! every order is done, withdrawn or held for a person, or an alarm says why not, and
//! each robot nobody is to see to still does an order of its own. A person is there for
//! what the fleet leaves to one and would keep a robot standing: ending the pause a fleet
//! started anew finds it in, and now and then taking a held payload off it.
//!
//! Two robots that drive into each other end a run. Where nothing could tell a fleet that one
//! of them was there, that breaks no rule: such runs are counted apart, their seeds named.
//!
//! A failure names its seed. [`ONE_SEED`] runs that one alone.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};

use probe_fleet_interface_vda5050::link::PAUSED_AT_ROBOT;
use probe_host_interface::{HostOrder, HostOrderStep, HostStepKind};
use probe_vda_robot::message::OperatingMode;
use probe_world::{RouteLink, RouteNode};
use uuid::Uuid;

use super::robot::{Dials, OurRobot, OurSpec};
use super::vda::{VdaRobot, VdaSpec};
use super::wire::BenchRobot;
use super::{Bench, CLAIM_WINDOW, Cut, HOLDS_WHEN_WITHDRAWN, Log, Site, UNFORESEEN};
use crate::clock;
use crate::fleet_core::tests::{link, node};

/// The variable that holds the one seed to run.
const ONE_SEED: &str = "LINKED_BENCH_SEED";
/// The variable that says which seeds the many runs are of, as `<first>+<how many>`.
const SEEDS: &str = "LINKED_BENCH_SEEDS";

/// The variable that says how long after it is handed something the ledger holds it, ms, in
/// the many runs and the one.
const LAG_MS: &str = "LINKED_BENCH_LAG_MS";

/// Nodes of the floor along each axis, and how far apart they are, m.
const COLUMNS: u32 = 4;
const ROWS: u32 = 3;
const APART: f64 = 6.0;
/// Where the floor begins on either axis, m: far off the origin, where a robot never
/// heard is taken to stand.
const FROM: f64 = 100.0;

/// Orders come and trouble starts within this time.
const BUSY_S: u64 = 60;
/// How near each other the parts of one trouble start.
const TOGETHER: Duration = Duration::from_secs(3);
/// How long a run waits for the place in a tick it is to be cut off at.
const COMES_THERE: Duration = Duration::from_secs(10);
/// How long the work may take once nothing more happens to it.
const SETTLES: Duration = Duration::from_mins(10);
/// How far a person who drives a robot by hand keeps it from every other as they give it
/// back, m: a robot of the bench has no scanner to stop it short.
const GIVEN_BACK_CLEAR: f64 = 4.0;
/// How long after its alarm a person is at a robot.
const PERSON_COMES: Duration = Duration::from_secs(20);
/// How long nothing moves before it is taken to stand for good: longer than anything the
/// fleet waits for.
const STANDS_FOR_GOOD: Duration = CLAIM_WINDOW.saturating_add(Duration::from_mins(1));
/// How lately an alarm about an order that does not end must have stood: a drive called
/// off and sent out again takes its alarm down for a while.
const LATELY: Duration = Duration::from_secs(45);

/// How late the ledger writes in a run the environment asks for.
fn lag() -> Duration {
    let ms = std::env::var(LAG_MS).map_or(0, |ms| ms.parse().expect("a number"));
    Duration::from_millis(ms)
}

struct Dice(u64);

impl Dice {
    fn roll(&mut self) -> u64 {
        // SplitMix64.
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.roll() % n as u64).expect("below a usize")
    }

    /// From `least` to `most`, both among them.
    fn between(&mut self, least: usize, most: usize) -> usize {
        least + self.below(most - least + 1)
    }

    /// True `part` times in `of` on average.
    fn chance(&mut self, part: usize, of: usize) -> bool {
        self.below(of) < part
    }

    /// Up to `most`, in tenths of a second.
    fn time(&mut self, most: Duration) -> Duration {
        let tenths = most.as_millis() / 100;
        let tenths = self.below(usize::try_from(tenths).expect("minutes") + 1);
        Duration::from_millis(tenths as u64 * 100)
    }

    /// The fleet goes by the order of ids where nothing else decides.
    fn id(&mut self) -> Uuid {
        Uuid::from_u64_pair(self.roll(), self.roll())
    }

    fn pick<'a, T>(&mut self, of: &'a [T]) -> &'a T {
        &of[self.below(of.len())]
    }

    fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            items.swap(i, self.below(i + 1));
        }
    }
}

/// What happens in a run.
#[derive(Debug, Clone)]
enum Event {
    Submit(Box<HostOrder>),
    /// The upstream withdraws one of its open orders, the number taken modulo how many.
    Withdraw(usize),
    /// The upstream sends the payload of one of its open orders, the number taken as for
    /// [`Self::Withdraw`], to the place of the second.
    SendElsewhere(usize, usize),
    /// The fleet is cut off at a place inside a tick or after one, for so long.
    CutFleet(Option<Cut>, Duration),
    /// The robot of that number goes out of reach, for so long.
    LoseReach(usize, Duration),
    RegainReach(usize),
    /// A person takes the robot of that number over, drives it to the node of the second and
    /// gives it back, no sooner than after so long.
    TakeOver(usize, usize, Duration),
}

impl Event {
    /// Whether it takes a fleet to happen.
    fn needs_fleet(&self) -> bool {
        matches!(
            self,
            Self::Submit(_) | Self::Withdraw(_) | Self::SendElsewhere(..) | Self::CutFleet(..)
        )
    }
}

/// A grid of two-way links with its corners joined to the nodes inside, some of them left
/// out or one way. The ways part at every node: between two that have only one way on they
/// are one lane, which a robot that stands at its end keeps to itself for as long as it
/// does. And with any one node taken by a robot that stands, every other is still in reach
/// of every other. A floor without either tells of its traffic and not of restarts.
fn floor(dice: &mut Dice) -> (Vec<RouteNode>, Vec<RouteLink>) {
    let name = |x: u32, y: u32| format!("N{x}{y}");
    let nodes: Vec<RouteNode> = (0..COLUMNS)
        .flat_map(|x| (0..ROWS).map(move |y| (x, y)))
        .map(|(x, y)| {
            let at = |i: u32| FROM + APART * f64::from(i);
            node(&name(x, y), at(x), at(y))
        })
        .collect();
    let mut links: Vec<(String, String)> = Vec::new();
    for x in 0..COLUMNS {
        for y in 0..ROWS {
            let mut both = |to: String| {
                links.push((name(x, y), to.clone()));
                links.push((to, name(x, y)));
            };
            if x + 1 < COLUMNS {
                both(name(x + 1, y));
            }
            if y + 1 < ROWS {
                both(name(x, y + 1));
            }
        }
    }
    let (right, top) = (COLUMNS - 1, ROWS - 1);
    for (x, y, inside) in [
        (0, 0, name(1, 1)),
        (0, top, name(1, top - 1)),
        (right, 0, name(right - 1, 1)),
        (right, top, name(right - 1, top - 1)),
    ] {
        links.push((name(x, y), inside.clone()));
        links.push((inside, name(x, y)));
    }
    let mut leave_out = links.clone();
    dice.shuffle(&mut leave_out);
    leave_out.truncate(dice.below(links.len() / 2));
    for out in leave_out {
        let without: Vec<_> = links.iter().filter(|l| **l != out).cloned().collect();
        if parts_everywhere(&nodes, &without) && goes_round_any(&nodes, &without) {
            links = without;
        }
    }
    let links = links
        .iter()
        .map(|(from, to)| link(&format!("{from}-{to}"), from, to))
        .collect();
    (nodes, links)
}

/// Whether every node has three others next to it.
fn parts_everywhere(nodes: &[RouteNode], links: &[(String, String)]) -> bool {
    nodes.iter().all(|node| {
        let beside = links.iter().filter_map(|(from, to)| match &node.id {
            id if id == from => Some(to),
            id if id == to => Some(from),
            _ => None,
        });
        beside.collect::<BTreeSet<_>>().len() >= 3
    })
}

/// Whether every node is in reach of every other with any one of them taken.
fn goes_round_any(nodes: &[RouteNode], links: &[(String, String)]) -> bool {
    let reached = |taken: &str, start: &str, back: bool| {
        let mut seen = BTreeSet::from([start]);
        let mut next = vec![start];
        while let Some(at) = next.pop() {
            for (from, to) in links {
                let (from, to) = if back { (to, from) } else { (from, to) };
                if from == at && to != taken && seen.insert(to) {
                    next.push(to);
                }
            }
        }
        seen.len()
    };
    nodes.iter().all(|taken| {
        let start = nodes.iter().find(|n| n.id != taken.id).expect("two nodes");
        [false, true]
            .iter()
            .all(|back| reached(&taken.id, &start.id, *back) == nodes.len() - 1)
    })
}

/// What becomes of an order withdrawn with its payload aboard: refused, with the robot going
/// on or waiting where it can stop, the floor having no wait node, or held.
const POLICIES: [&str; 3] = [
    "",
    r#"{"payload_hold": {"on_cancel": "refuse_wait"}}"#,
    HOLDS_WHEN_WITHDRAWN,
];

/// How an order stands at the end of a run.
type Ends = BTreeMap<String, usize>;

struct Play {
    bench: Bench,
    /// Those that can be paused by hand, and since when each is said to stand so.
    by_hand: Vec<(VdaRobot, Option<Instant>)>,
    /// A person sees to each held payload, once it is held for [`PERSON_COMES`], but for
    /// one the robot itself took up: the virtual robot lets nobody else take it off.
    settles: bool,
    held_since: HashMap<String, Instant>,
    /// By the number an event names it by: whether it is out of reach.
    out_of_reach: Vec<bool>,
    events: Vec<(Duration, Event)>,
    serials: Vec<&'static str>,
    /// The nodes orders go to.
    places: Vec<String>,
    /// By the number an event names it by: where a person drives it, and the soonest it is
    /// given back.
    taken_over: Vec<Option<((f64, f64), Instant)>>,
    /// The order each of [`by_hand`](Self::by_hand) had as a person last took it over.
    order_then: HashMap<Uuid, String>,
}

impl Play {
    fn new(dice: &mut Dice) -> Self {
        let log = Log::new();
        // Off the seed itself, so that it keeps all the rest it had.
        let policy = POLICIES[usize::try_from(dice.0 % 3).expect("one of three")];
        let (nodes, links) = floor(dice);
        let mut places: Vec<String> = nodes.iter().map(|n| n.id.clone()).collect();
        dice.shuffle(&mut places);
        let at = |id: &str| {
            let node = nodes.iter().find(|n| n.id == id).expect("a node");
            (node.position.x, node.position.y)
        };
        let charger = dice
            .chance(1, 3)
            .then(|| places.pop().expect("a node for the charger"));

        let mut robots: Vec<Arc<dyn BenchRobot>> = Vec::new();
        let mut serials = Vec::new();
        let mut by_hand = Vec::new();
        let names = [
            ["VDA-1", "OUR-1"],
            ["VDA-2", "OUR-2"],
            ["VDA-3", "OUR-3"],
            ["VDA-4", "OUR-4"],
        ];
        for (i, names) in names.iter().enumerate().take(dice.between(2, 4)) {
            let at = at(&places[i]);
            let lag = Duration::from_millis(*dice.pick(&[0, 100, 300]));
            if dice.chance(1, 2) {
                let low = charger.is_some() && dice.chance(1, 2);
                let spec = VdaSpec {
                    id: dice.id(),
                    lag,
                    most_nodes: dice.chance(1, 4).then_some(4),
                    charge: if low { 25.0 } else { 100.0 },
                    taken_over: if i % 2 == 0 {
                        OperatingMode::Manual
                    } else {
                        OperatingMode::Intervened
                    },
                    ..VdaSpec::new(names[0], at)
                };
                let robot = VdaRobot::new(&spec, &log);
                by_hand.push((robot.clone(), None));
                robots.push(Arc::new(robot));
                serials.push(names[0]);
            } else {
                let dials = if dice.chance(1, 2) {
                    Dials::BeforeThePort
                } else {
                    Dials::After(dice.time(Duration::from_secs(5)))
                };
                let spec = OurSpec {
                    id: dice.id(),
                    serial: names[1],
                    at,
                    lag,
                    dials,
                };
                robots.push(Arc::new(OurRobot::new(&spec, &log)));
                serials.push(names[1]);
            }
        }
        dice.shuffle(&mut places);

        let mut events = events(dice, &serials, &places);
        // Of dice of their own, so that a seed keeps all the rest it had.
        people(&mut Dice(!dice.0), &mut events, serials.len());
        changes(&mut Dice(dice.0.rotate_left(32)), &mut events);
        for (at, event) in &events {
            log.note(&format!("to come at {:.1}: {event:?}", at.as_secs_f64()));
        }
        let settles = dice.chance(3, 4);
        let chargers = charger.map(|id| ("dock".to_owned(), at(&id)));
        for link in &links {
            log.note(&format!("a link {}", link.id));
        }
        let site = Site {
            nodes,
            links,
            policy,
        };
        let mut bench = Bench::new(site, robots, log);
        bench.chargers.extend(chargers);
        // The fleet ran here before: on its very first day nothing tells it where a robot
        // it never heard stands, and it lets others drive there.
        for robot in bench.robots.clone() {
            bench.knows(&*robot);
        }
        Self {
            out_of_reach: vec![false; serials.len()],
            taken_over: vec![None; serials.len()],
            order_then: HashMap::new(),
            by_hand,
            settles,
            held_since: HashMap::new(),
            bench,
            events,
            serials,
            places,
        }
    }

    /// Plays the run to its end. Returns how its orders stand there.
    async fn run(mut self) -> (Ends, String) {
        self.bench.start_fleet().await;
        self.play_events().await;
        let mut ends = self.settle().await;
        if !ends.keys().any(|end| end.starts_with("stuck")) {
            self.order_each_robot_once();
            for (end, count) in self.settle().await {
                *ends.entry(end).or_default() = count;
            }
        }
        let lines = self.bench.log.lines.lock().expect("the log").join("\n");
        (ends, lines)
    }

    async fn play_events(&mut self) {
        let began = clock::now();
        // The cut to come and since when, and when the fleet starts again.
        let mut armed = None;
        let mut starts_at = None;
        while !self.events.is_empty() || armed.is_some() || starts_at.is_some() {
            if starts_at.is_some_and(|at| clock::now() >= at) {
                starts_at = None;
                self.bench.start_fleet().await;
            }
            let now = clock::since(began);
            for (at, event) in std::mem::take(&mut self.events) {
                let waits = event.needs_fleet() && (starts_at.is_some() || armed.is_some());
                if at > now || waits {
                    self.events.push((at, event));
                    continue;
                }
                match event {
                    Event::Submit(order) => self.bench.submit(*order),
                    Event::Withdraw(number) => self.withdraw_one(number),
                    Event::SendElsewhere(number, place) => {
                        self.send_one_elsewhere(number, place);
                    }
                    Event::CutFleet(place, gone) => armed = Some((place, gone, clock::now())),
                    Event::LoseReach(robot, time) => {
                        if !std::mem::replace(&mut self.out_of_reach[robot], true) {
                            self.bench.robots[robot].lose_reach();
                            self.events.push((now + time, Event::RegainReach(robot)));
                        }
                    }
                    Event::RegainReach(robot) => {
                        self.out_of_reach[robot] = false;
                        self.bench.robots[robot].regain_reach();
                    }
                    Event::TakeOver(robot, node, time) => self.take_over(robot, node, time),
                }
            }
            if let Some((place, gone, since)) = armed {
                let there = self.bench.tick_up_to(place).await;
                if there || place.is_none() || clock::since(since) >= COMES_THERE {
                    self.bench
                        .log
                        .note(&format!("--- {place:?}, come to: {there}"));
                    self.bench.cut_fleet();
                    armed = None;
                    starts_at = Some(clock::now() + gone);
                }
            } else {
                self.tick().await;
            }
        }
    }

    fn node_at(&self, number: usize) -> (f64, f64) {
        let nodes = &self.bench.site.nodes;
        let node = &nodes[number % nodes.len()];
        (node.position.x, node.position.y)
    }

    fn take_over(&mut self, number: usize, node: usize, time: Duration) {
        if self.taken_over[number].is_some() {
            return;
        }
        // Heard elsewhere after a restart or out of reach, it may be doubted for a while.
        self.bench.may_accuse = true;
        let place = self.node_at(node);
        let robot = &self.bench.robots[number];
        // Where it handles a payload just then, nobody can tell how far that got.
        let handles = |robot: &VdaRobot| {
            let actions = robot.events().action_states;
            actions.iter().any(|action| !action.action_status.ended())
        };
        let mut vda = self.by_hand.iter().map(|(vda, _)| vda);
        if let Some(vda) = vda.find(|vda| vda.id() == robot.id()) {
            self.bench.may_give_up |= handles(vda);
            self.order_then.insert(vda.id(), vda.events().order_id);
        }
        let witness = &self.bench.witness;
        witness.is_taken_over(robot.id(), robot.is_out_of_reach());
        robot.is_driven_by_hand(true);
        robot.is_driven_to(place);
        self.taken_over[number] = Some((place, clock::now() + time));
    }

    /// Gives back each robot a person has brought to where it goes, once no other is near it;
    /// where one is, it is brought to the node farthest from the others and from where those
    /// a person has are taken: two that stand on one node would go to the same one ever after.
    fn give_back(&mut self) {
        let standing: Vec<(f64, f64)> = self.bench.robots.iter().map(|r| r.standing()).collect();
        for number in 0..standing.len() {
            let Some((place, soonest)) = self.taken_over[number] else {
                continue;
            };
            let clear = |at: (f64, f64)| {
                let others = standing.iter().enumerate().filter(|(i, _)| *i != number);
                let far = others.map(|(_, other)| (at.0 - other.0).hypot(at.1 - other.1));
                far.fold(f64::INFINITY, f64::min)
            };
            let at = standing[number];
            if clock::now() < soonest || (at.0 - place.0).hypot(at.1 - place.1) > 0.01 {
                continue;
            }
            let robot = &self.bench.robots[number];
            if clear(at) >= GIVEN_BACK_CLEAR {
                robot.is_driven_by_hand(false);
                self.bench.witness.is_given_back(robot.id());
                self.taken_over[number] = None;
                continue;
            }
            let taken = self.taken_over.iter().enumerate();
            let taken = taken.filter(|(i, _)| *i != number);
            let going: Vec<(f64, f64)> = taken.filter_map(|(_, to)| to.map(|to| to.0)).collect();
            let free = |at: (f64, f64)| {
                let far = going.iter().map(|to| (at.0 - to.0).hypot(at.1 - to.1));
                far.fold(clear(at), f64::min)
            };
            let nodes = (0..self.bench.site.nodes.len()).map(|i| self.node_at(i));
            let farthest = nodes.max_by(|a, b| free(*a).total_cmp(&free(*b)));
            let place = farthest.expect("a node");
            if place != at {
                robot.is_driven_to(place);
                self.taken_over[number] = Some((place, soonest));
            }
        }
    }

    /// Notes each robot a person has that was sent on to handle a payload meanwhile, before
    /// the fleet heard who has it. It takes that order where it stands, and nobody can tell
    /// how far it got with the payload before it was driven off.
    fn note_payload_work_by_hand(&mut self) {
        for (number, robot) in self.bench.robots.iter().enumerate() {
            let mut vda = self.by_hand.iter().map(|(vda, _)| vda);
            let Some(vda) = vda.find(|vda| vda.id() == robot.id()) else {
                continue;
            };
            let events = vda.events();
            let new = self.order_then.get(&vda.id()) != Some(&events.order_id);
            if self.taken_over[number].is_some() && new && !events.action_states.is_empty() {
                self.bench.may_give_up = true;
            }
        }
    }

    /// A tick, and what a person does after it.
    async fn tick(&mut self) {
        self.bench.tick().await;
        self.note_payload_work_by_hand();
        self.give_back();
        if self.settles && self.bench.run.is_some() {
            let mut held = self.bench.held();
            held.retain(|held| {
                let mut robots = self.by_hand.iter().map(|(robot, _)| robot);
                let robot = robots.find(|robot| robot.id().to_string() == held.robot_id);
                robot.is_none_or(|robot| robot.events().loads.is_empty())
            });
            for held in held {
                let since = self.held_since.entry(held.mission_id.clone());
                if clock::since(*since.or_insert_with(clock::now)) >= PERSON_COMES {
                    self.bench.settle_held(&held);
                }
            }
        }
        let Some(run) = &self.bench.run else { return };
        for (robot, since) in &mut self.by_hand {
            let id = robot.id().to_string();
            let mut alarms = run.fleet.active_alarms();
            if !alarms.any(|a| a.source == id && a.code.to_string() == PAUSED_AT_ROBOT) {
                *since = None;
            } else if clock::since(*since.get_or_insert_with(clock::now)) >= PERSON_COMES {
                *since = None;
                robot.pause_by_hand(false);
            }
        }
    }

    fn withdraw_one(&mut self, number: usize) {
        let open: Vec<String> = self
            .bench
            .ledger
            .under_way(&[])
            .iter()
            .map(|order| order.external_id.to_owned())
            .filter(|order| !self.bench.withdrawn.contains(order))
            .collect();
        if !open.is_empty() {
            self.bench.withdraw(&open[number % open.len()]);
        }
    }

    /// Not to where the payload comes from: the witness could not tell that it was fetched
    /// there from that it was brought there.
    fn send_one_elsewhere(&mut self, number: usize, place: usize) {
        let open = self.bench.ledger.under_way(&[]);
        let open: Vec<(String, String)> = open
            .iter()
            .filter(|order| !self.bench.elsewhere.contains_key(order.external_id))
            .filter_map(|order| {
                let from = self.bench.witness.fetched_from(order.external_id)?;
                Some((order.external_id.to_owned(), from))
            })
            .collect();
        if open.is_empty() {
            return;
        }
        let (order, from) = &open[number % open.len()];
        let to = self.places[place % self.places.len()].clone();
        if to != *from {
            let _ = self.bench.send_elsewhere(order, &to);
        }
    }

    /// Gives every robot with nothing held aboard an order only it can do, each to a place
    /// of its own: work it still holds in some way would keep it from it.
    fn order_each_robot_once(&mut self) {
        let held = self.bench.held();
        for (i, robot) in self.bench.robots.clone().iter().enumerate() {
            if held.iter().all(|h| h.robot_id != robot.id().to_string()) {
                let order = HostOrder::moving(format!("LAST-{i}"), self.places[i].as_str());
                self.bench
                    .submit(order.pinned_to(Some(self.serials[i].to_owned())));
            }
        }
    }

    /// Ticks until every order has ended or is held, nothing moves any more, or for
    /// [`SETTLES`]. Fails if an order is then neither with no alarm about it.
    async fn settle(&mut self) -> Ends {
        let from = clock::now();
        let mut alarmed = HashMap::new();
        let mut moved = (String::new(), from);
        loop {
            let held = self.bench.held();
            let mut open = self.bench.ledger.under_way(&self.robot_ids());
            open.retain(|order| held.iter().all(|h| h.external_id != order.external_id));
            for order in &open {
                let codes = self.bench.told_why(order);
                if !codes.is_empty() {
                    alarmed.insert(order.external_id.to_owned(), (codes, clock::now()));
                }
            }
            let mut shows = String::new();
            for order in &open {
                shows += &order.text;
            }
            for robot in &self.bench.robots {
                let ((x, y), charge) = (robot.standing(), robot.charge());
                write!(shows, "\n{x:.2} {y:.2} {charge:.2}").expect("into a string");
            }
            if shows != moved.0 {
                moved = (shows, clock::now());
            }
            if open.is_empty()
                || clock::since(moved.1) >= STANDS_FOR_GOOD
                || clock::since(from) >= SETTLES
            {
                let mut ends = Ends::new();
                for order in &open {
                    let alarm = alarmed.get(order.external_id);
                    let Some((codes, _)) = alarm.filter(|(_, at)| clock::since(*at) < LATELY)
                    else {
                        let order = order.external_id;
                        self.bench
                            .fail(&format!("{order} does not end, and no alarm says why"));
                    };
                    *ends.entry(format!("stuck: {codes:?}")).or_default() += 1;
                }
                *ends.entry("held".to_owned()).or_default() += held.len();
                let mut refused = self.bench.asked.keys().cloned().collect::<Vec<_>>();
                refused.retain(|order| self.bench.is_refused(order));
                *ends.entry("withdrawal refused".to_owned()).or_default() += refused.len();
                for (answer, count) in &self.bench.changes {
                    *ends.entry(format!("sent elsewhere: {answer}")).or_default() += count;
                }
                for told in self.bench.orders.values().flatten() {
                    if told.state.is_final() {
                        *ends.entry(format!("{:?}", told.state)).or_default() += 1;
                    }
                }
                return ends;
            }
            self.tick().await;
        }
    }

    fn robot_ids(&self) -> Vec<Uuid> {
        self.bench.robots.iter().map(|robot| robot.id()).collect()
    }
}

/// Adds what people do with the robots to `events`: in half of the runs one or two are taken
/// over, near another part of the trouble.
fn people(dice: &mut Dice, events: &mut Vec<(Duration, Event)>, robots: usize) {
    if dice.chance(1, 2) {
        return;
    }
    for _ in 0..dice.between(1, 2) {
        let near = events[dice.below(events.len())].0;
        let at = near + dice.time(TOGETHER);
        let robot = dice.below(robots);
        let time = dice.time(Duration::from_secs(20));
        events.push((at, Event::TakeOver(robot, dice.below(64), time)));
    }
    events.sort_by_key(|(at, _)| *at);
}

/// Adds where the upstream sends payloads instead to `events`: two to five of them, most near
/// another part of the trouble.
fn changes(dice: &mut Dice, events: &mut Vec<(Duration, Event)>) {
    for _ in 0..dice.between(2, 5) {
        let near = events[dice.below(events.len())].0;
        let at = if dice.chance(2, 3) {
            near + dice.time(TOGETHER)
        } else {
            dice.time(Duration::from_secs(BUSY_S))
        };
        events.push((at, Event::SendElsewhere(dice.below(64), dice.below(64))));
    }
    events.sort_by_key(|(at, _)| *at);
}

/// The orders of a run and the trouble in it, in time.
fn events(dice: &mut Dice, serials: &[&'static str], places: &[String]) -> Vec<(Duration, Event)> {
    let busy = Duration::from_secs(BUSY_S);
    let mut events = Vec::new();
    for i in 0..dice.between(3, 7) {
        let at = dice.time(busy);
        events.push((at, Event::Submit(Box::new(order(dice, i, serials, places)))));
    }
    for _ in 0..dice.between(2, 5) {
        let start = dice.time(busy) + Duration::from_secs(1);
        // Of three parts each comes in some of the troubles, and one at least in all.
        let sure = dice.below(3);
        if sure == 0 || dice.chance(1, 2) {
            let place = *dice.pick(&[
                None,
                Some(Cut::Written),
                Some(Cut::Sent),
                Some(Cut::Answered),
            ]);
            let gone = dice.time(Duration::from_secs(13));
            events.push((start + dice.time(TOGETHER), Event::CutFleet(place, gone)));
        }
        if sure == 1 || dice.chance(1, 3) {
            events.push((start + dice.time(TOGETHER), Event::Withdraw(dice.below(64))));
        }
        if sure == 2 || dice.chance(1, 2) {
            let all = dice.chance(1, 5);
            let one = dice.below(serials.len());
            for robot in (0..serials.len()).filter(|i| all || *i == one) {
                let time = Duration::from_secs(1) + dice.time(Duration::from_secs(24));
                events.push((start + dice.time(TOGETHER), Event::LoseReach(robot, time)));
            }
        }
    }
    events.sort_by_key(|(at, _)| *at);
    events
}

/// A drive, a payload people load and unload, or one the robot picks and drops itself,
/// which only a robot that says it handles loads is given.
fn order(dice: &mut Dice, number: usize, serials: &[&'static str], places: &[String]) -> HostOrder {
    let from = dice.below(places.len());
    let to = (from + dice.between(1, places.len() - 1)) % places.len();
    let (from, to) = (places[from].as_str(), places[to].as_str());
    let handles: Vec<&str> = serials
        .iter()
        .copied()
        .filter(|serial| serial.starts_with("VDA"))
        .collect();
    let id = format!("O-{number}");
    let (order, can) = match dice.below(4) {
        0 if !handles.is_empty() => {
            let steps = vec![
                HostOrderStep::new(HostStepKind::Pick, from),
                HostOrderStep::new(HostStepKind::Drop, to),
            ];
            let order = HostOrder::new(id, from, to, "pallet").with_steps(steps);
            (order, handles)
        }
        0 | 1 => (HostOrder::moving(id, to), serials.to_vec()),
        _ => (HostOrder::new(id, from, to, "pallet"), serials.to_vec()),
    };
    let pinned = dice.chance(1, 5).then(|| (*dice.pick(&can)).to_owned());
    order.pinned_to(pinned).with_order_id(dice.id())
}

/// `text` with each id written as the number of its first appearance: what is made anew
/// in every run then reads alike in two that went alike.
fn without_ids(text: &str) -> String {
    const LONG: usize = 36;
    const DATED: &str = "known_at_ms: Some(";
    let mut names: HashMap<&str, usize> = HashMap::new();
    let mut out = String::new();
    let mut from = 0;
    while from < text.len() {
        // When the fleet learned where a payload is, by the wall: each run has its own.
        if text[from..].starts_with(DATED) {
            out.push_str(DATED);
            from += DATED.len();
            from += text[from..].bytes().take_while(u8::is_ascii_digit).count();
            continue;
        }
        let id = text
            .get(from..from + LONG)
            .filter(|id| Uuid::try_parse(id).is_ok());
        if let Some(id) = id {
            let next = names.len();
            let number = *names.entry(id).or_insert(next);
            write!(out, "id{number}").expect("into a string");
            from += LONG;
        } else {
            let letter = text[from..].chars().next().expect("not at the end");
            out.push(letter);
            from += letter.len_utf8();
        }
    }
    out
}

/// Plays the run of `seed`, on a clock of its own. Returns how its orders stand at the
/// end and all that was said and done.
fn play(seed: u64, lag: Duration) -> (Ends, String) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .start_paused(true)
        .build()
        .expect("a runtime");
    runtime.block_on(async {
        let mut play = Play::new(&mut Dice(seed));
        play.bench.ledger.lag = lag;
        play.run().await
    })
}

/// What became of a run.
#[derive(Debug)]
enum Played {
    Ended(Ends),
    /// Two robots drove into each other, and no fleet could know of it: how.
    Unforeseen(String),
    /// It broke a rule: which.
    Broke(String),
}

fn judged(seed: u64, lag: Duration) -> Played {
    match std::panic::catch_unwind(|| play(seed, lag).0) {
        Ok(ends) => Played::Ended(ends),
        Err(why) => {
            let why = first_line(&*why);
            match why.strip_prefix(UNFORESEEN) {
                Some(how) => Played::Unforeseen(how.to_owned()),
                None => Played::Broke(why),
            }
        }
    }
}

/// Plays every run of `seeds` and fails with the seeds of those that broke a rule.
fn play_all(seeds: Range<u64>, lag: Duration) {
    // Half the cores: the machine is shared.
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let workers = (cores / 2).max(1) as u64;
    let played: Vec<(u64, Played)> = std::thread::scope(|scope| {
        let running: Vec<_> = (0..workers)
            .map(|worker| {
                let mine = seeds.clone().filter(move |seed| seed % workers == worker);
                scope.spawn(move || {
                    mine.map(|seed| (seed, judged(seed, lag)))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        running
            .into_iter()
            .flat_map(|part| part.join().expect("each run is caught"))
            .collect()
    });
    let mut all = Ends::new();
    let mut broken = Vec::new();
    let mut unforeseen = Vec::new();
    let mut stuck = Vec::new();
    for (seed, played) in &played {
        match played {
            Played::Ended(ends) => {
                for (end, count) in ends {
                    *all.entry(end.clone()).or_default() += count;
                    if end.starts_with("stuck") {
                        stuck.push(format!("seed {seed}: {end}"));
                    }
                }
            }
            Played::Unforeseen(how) => unforeseen.push(format!("seed {seed}: {how}")),
            Played::Broke(why) => broken.push(format!("seed {seed}: {why}")),
        }
    }
    println!("{} runs: {all:#?}\n{}", played.len(), stuck.join("\n"));
    println!(
        "{} broke a rule; in {} two robots drove into each other and no fleet could know:\n{}",
        broken.len(),
        unforeseen.len(),
        unforeseen.join("\n")
    );
    assert!(
        broken.is_empty(),
        "{} of {} runs broke a rule:\n{}",
        broken.len(),
        played.len(),
        broken.join("\n")
    );
}

fn first_line(why: &(dyn std::any::Any + Send)) -> String {
    let text = why
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| why.downcast_ref::<&str>().copied());
    let line = text.and_then(|text| text.lines().next());
    line.unwrap_or("a panic with no words").to_owned()
}

#[test]
fn whatever_comes_together_the_work_ends_or_somebody_is_told() {
    play_all(0..12, Duration::ZERO);
}

/// Each time the fleet is cut off, what it handed the ledger last is lost with it.
#[test]
fn whatever_comes_together_the_work_ends_with_a_ledger_that_writes_late() {
    play_all(1_002..1_014, Duration::from_millis(700));
}

/// In the first two a person brings a robot elsewhere while it is out of reach, and the fleet
/// sends another there before it hears of the first again. In the others the fleet last hears
/// of a robot in a person's hands, who brings it on to where another was let drive before.
#[test]
fn a_crash_nothing_told_the_fleet_of_is_counted_apart() {
    for seed in [1_745, 1_805, 1_739, 2_680] {
        let played = judged(seed, Duration::ZERO);
        assert!(
            matches!(played, Played::Unforeseen(_)),
            "seed {seed}: {played:?}"
        );
    }
}

/// Four robots wait for each other round a node in the middle of the floor. The one at the head
/// of the queue for it gets it, and two others do not give way to it and to each other for good.
#[test]
fn robots_that_give_way_round_one_node_all_get_on() {
    let played = judged(5_369, Duration::ZERO);
    let Played::Ended(ends) = &played else {
        panic!("{played:?}");
    };
    assert!(!ends.keys().any(|end| end.starts_with("stuck")), "{ends:?}");
}

/// A robot at a fork finds both ways held by robots that stand elsewhere and may not be moved.
/// It is not sent from the one to the other and back for as long as they stand.
#[test]
fn a_robot_whose_two_ways_are_held_is_not_sent_to_and_fro() {
    for seed in [5_782, 7_990] {
        let (_, lines) = play(seed, Duration::ZERO);
        let mut changes: BTreeMap<&str, usize> = BTreeMap::new();
        for line in lines.lines() {
            let raised = line.contains("robot_route_changed") && line.contains("AlarmRaised");
            let source = line.split("\"source\":\"").nth(1);
            if let Some(source) = source.filter(|_| raised) {
                let robot = source.split('"').next().unwrap_or_default();
                *changes.entry(robot).or_default() += 1;
            }
        }
        let most = changes.values().max().copied().unwrap_or_default();
        assert!(most <= 8, "seed {seed}: {changes:?}");
    }
}

#[test]
fn a_seed_is_one_run() {
    for seed in [2, 4] {
        let (one, other) = (
            without_ids(&play(seed, lag()).1),
            without_ids(&play(seed, lag()).1),
        );
        let mut lines = one.lines().zip(other.lines());
        let differ = lines.find(|(a, b)| a != b);
        assert!(differ.is_none(), "seed {seed} went two ways: {differ:#?}");
        assert_eq!(one.len(), other.len(), "seed {seed} went on for longer");
    }
}

#[test]
#[ignore = "minutes on half the cores, for a change of what the fleet does at a restart"]
fn whatever_comes_together_over_many_more_runs() {
    let (first, count) = std::env::var(SEEDS).map_or((1_000, 2_000), |of| {
        let (first, count) = of.split_once('+').expect("a first seed and how many");
        let number = |text: &str| text.parse::<u64>().expect("a number");
        (number(first), number(count))
    });
    play_all(first..first + count, lag());
}

#[test]
#[ignore = "one run, of the seed the environment names"]
fn one_seed() {
    let seed = std::env::var(ONE_SEED).expect("a seed");
    let (ends, lines) = play(seed.parse().expect("a number"), lag());
    println!("{lines}\n{ends:?}");
}
