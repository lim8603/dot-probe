//! Every combination of three orders for one robot, played out with a robot that
//! really carries what it picked up: whatever comes together, no payload is taken on
//! over another or put down at another's place, and nothing waits unsaid.

use std::collections::{BTreeMap, BTreeSet};

use probe_fleet_interface::handover::CANCELLED;
use probe_fleet_interface::{Interrupt, RobotTaskEvent};
use probe_host_interface::{
    HostOrder, HostOrderState, HostOrderStep, HostPayloadLocation, HostStepKind, HostSystem,
    OrderIntent, OrderPriority,
};
use uuid::Uuid;

use super::super::tests::{core_with_world, holds_when_withdrawn, sensing};
use super::super::{CHARGE_HELD_LADEN_CODE, FleetCore, PAYLOAD_MISMATCH_CODE, RobotInput};
use crate::host_queue::QueuedHost;
use crate::payload_hold::{EvidenceGrade, Hold, PayloadPlace};
use crate::site_policy::SitePolicy;

/// What an order asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ask {
    /// Of the one robot, by name.
    Pick,
    Drop,
    Move,
    /// A pick and its drop, of any robot.
    Transport,
    /// A pick and its drop, of the one robot by name.
    Carry,
}

/// What the robot says of the payload aboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sensor {
    None,
    Prompt,
    /// A report later than the end of the pick or drop that changed it.
    Late,
}

/// What the robot carries when the orders come.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Start {
    Empty,
    Remembered,
    /// Aboard, and the fleet does not know.
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Withdrawal {
    None,
    One(usize),
    All,
    /// The solution stops at once.
    Stop,
}

/// A task the robot fails on its way, healthy again at once.
#[derive(Debug, Clone, Copy)]
struct Trouble {
    /// It is the first pick or drop from `at` on, not the first drive.
    handover: bool,
    /// The tick from which on it comes.
    at: u32,
    /// Somebody takes the payload off the robot that stands, and tells nobody.
    taken: bool,
    /// What the site takes for evidence that the payload is still aboard.
    min_grade: EvidenceGrade,
}

#[derive(Debug, Clone, Copy)]
struct Case {
    asks: [Ask; 3],
    urgent: [bool; 3],
    start: Start,
    sensor: Sensor,
    /// The robot is on other work when the orders come.
    busy: bool,
    low: bool,
    withdrawal: Withdrawal,
    /// How many ticks after the orders came the withdrawal does.
    withdrawn_at: u32,
    /// Told to stop, the robot ends the pick or drop it is in and says so when it is
    /// done, as one does that has begun a handover with equipment.
    ends_handover: bool,
    trouble: Option<Trouble>,
}

impl Case {
    /// Whether nothing tells what is aboard at the start.
    fn blind(&self) -> bool {
        self.start == Start::Unknown && self.sensor == Sensor::None
    }

    fn names_robot(&self, order: usize) -> bool {
        self.asks[order] != Ask::Transport
    }
}

/// Ticks a robot takes over one task: it can be told to stop in between.
const TASK_TICKS: u32 = 2;
const TICKS: u32 = 60;
/// Ticks without work after which a robot that waits with a reason given goes on so.
const QUIET_TICKS: u32 = 8;
/// The order the robot is on when the three come.
const BEFORE: &str = "BEFORE";
/// The payload aboard at the start, by where it came from.
const FROM_BEFORE: usize = usize::MAX;

struct Work {
    task: Uuid,
    order: Option<usize>,
    kind: String,
    left: u32,
}

#[allow(
    clippy::struct_excessive_bools,
    reason = "each is a fact of its own about the run"
)]
struct Play {
    case: Case,
    core: FleetCore,
    host: QueuedHost,
    robot: Uuid,
    /// The payloads aboard, each by the order that picked it up, the oldest first.
    aboard: Vec<usize>,
    /// Whether the last pick or drop done, or else the start, leaves the fleet
    /// knowing of a payload aboard.
    remembered: bool,
    /// Whether a payload was taken on over another. The fleet remembers one, and
    /// forgets both as that is put down.
    stacked: bool,
    /// What the load sensor said last.
    read: Option<bool>,
    work: Option<Work>,
    /// What the robot says at its next report.
    events: Vec<RobotTaskEvent>,
    /// Whether the trouble has come.
    failed: bool,
    /// Whether the time the robot waits before it has the work again it failed has passed.
    waited: bool,
    /// The order whose work failed this tick.
    broke_off: Option<usize>,
    /// The orders held as of the last tick.
    held: BTreeSet<usize>,
    ticks: u32,
    charge: f64,
    begun: BTreeSet<usize>,
    ended: BTreeSet<usize>,
    /// The drops that waited for work received before them as the withdrawal came: their
    /// payload was not aboard, sensor or not.
    unfilled: BTreeSet<usize>,
    /// The drops withdrawn before they began whose payload may be aboard.
    kept: Vec<usize>,
    broken: BTreeSet<String>,
}

const NOT_KEPT: &str = "a drop withdrawn with its payload aboard holds no robot";
const GONE: &str = "work goes on by itself though its payload was taken off";
const UNSEEN: &str = "work goes on by itself on what was known before it stopped";
const DONE_OVER: &str = "a failed pick or drop goes out again by itself";
const LEFT: &str = "work waits for a person though its robot reads the payload aboard";

fn id(order: usize) -> String {
    format!("H-{order}")
}

fn number(external_id: &str) -> Option<usize> {
    external_id.strip_prefix("H-")?.parse().ok()
}

fn order(name: &str, ask: Ask, urgent: bool) -> HostOrder {
    let step = |kind, at| HostOrderStep::new(kind, at);
    let (steps, at) = match ask {
        Ask::Pick => (vec![step(HostStepKind::Pick, "M")], "M"),
        Ask::Drop => (vec![step(HostStepKind::Drop, "B")], "B"),
        Ask::Move => (vec![step(HostStepKind::Move, "M")], "M"),
        Ask::Transport | Ask::Carry => {
            let steps = vec![step(HostStepKind::Pick, "M"), step(HostStepKind::Drop, "B")];
            (steps, "B")
        }
    };
    let named = Some("R-1".to_owned());
    let mut order = match ask {
        Ask::Transport => HostOrder::new(name, "M", at, "pallet"),
        Ask::Carry => HostOrder::new(name, "M", at, "pallet").pinned_to(named),
        Ask::Pick | Ask::Drop | Ask::Move => {
            let intent = OrderIntent::Move {
                destination: at.to_owned(),
                robot: named,
            };
            HostOrder::from_intent(name, intent)
        }
    };
    order.steps = steps;
    order.with_priority(if urgent {
        OrderPriority::Urgent
    } else {
        OrderPriority::Normal
    })
}

impl Play {
    fn new(case: Case) -> Self {
        let mut core = core_with_world()
            .with_charger(Box::new(probe_charger::StubCharger::new(
                "dock",
                (0.0, 0.0),
                7_000.0,
            )))
            .with_energy_policy(0.3, 0.9);
        holds_when_withdrawn(&mut core);
        if let Some(trouble) = case.trouble {
            core.set_site_policy(SitePolicy {
                min_grade: trouble.min_grade,
                ..core.site.clone()
            });
        }
        let host = QueuedHost::new("order-sim", HostSystem::Simulator);
        core.set_host(Box::new(host.clone()));
        let robot = Uuid::new_v4();
        let aboard = match case.start {
            Start::Empty => Vec::new(),
            Start::Remembered => {
                core.laden.insert(robot);
                vec![FROM_BEFORE]
            }
            Start::Unknown => vec![FROM_BEFORE],
        };
        Self {
            case,
            core,
            host,
            robot,
            aboard,
            remembered: case.start == Start::Remembered,
            stacked: false,
            read: None,
            work: None,
            events: Vec::new(),
            failed: false,
            waited: false,
            broke_off: None,
            held: BTreeSet::new(),
            ticks: 0,
            charge: if case.low { 0.2 } else { 0.85 },
            begun: BTreeSet::new(),
            ended: BTreeSet::new(),
            unfilled: BTreeSet::new(),
            kept: Vec::new(),
            broken: BTreeSet::new(),
        }
    }

    fn run(mut self) -> BTreeSet<String> {
        if self.case.busy {
            self.charge = 0.85;
            self.host.submit(order(BEFORE, Ask::Move, false));
            self.tick(false);
            if self.case.low {
                self.charge = 0.2;
            }
        }
        for (i, ask) in self.case.asks.into_iter().enumerate() {
            self.host.submit(order(&id(i), ask, self.case.urgent[i]));
        }
        let mut quiet = 0;
        for tick in 0..TICKS {
            let withdrawn = tick == self.case.withdrawn_at;
            let stops = self.case.withdrawal == Withdrawal::Stop;
            if withdrawn && stops {
                self.withdraw();
            }
            self.tick(withdrawn && !stops);
            if withdrawn {
                self.check_the_kept();
            }
            let over = self.ended.len() == 3 && self.work.is_none();
            quiet = if self.work.is_some() { 0 } else { quiet + 1 };
            if self.failed && !self.waited && quiet == QUIET_TICKS - 1 {
                self.waited = true;
                self.core.clock.advance(30_000).expect("the clock runs");
                quiet = 0;
            }
            if tick > self.case.withdrawn_at && (over || quiet >= QUIET_TICKS && self.said()) {
                break;
            }
        }
        self.check_the_end();
        if self.case.blind() {
            self.broken.retain(|rule| rule == NOT_KEPT);
        }
        // What the fleet was not told of it cannot tell the upstream, nor plan by.
        if self.case.trouble.is_some_and(|t| t.taken) {
            let resumes = [GONE, UNSEEN, DONE_OVER, LEFT];
            self.broken.retain(|rule| resumes.contains(&rule.as_str()));
        }
        self.broken
    }

    fn withdraw(&mut self) {
        let waiting: Vec<usize> = (0..3)
            .filter(|i| self.case.names_robot(*i) && !self.begun.contains(i) && !self.is_over(*i))
            .collect();
        let unfilled = |drop: &usize| waiting.iter().any(|other| other < drop);
        self.unfilled = self.waits(Ask::Drop).filter(unfilled).collect();
        let withdrawn = |drop: &usize| match self.case.withdrawal {
            Withdrawal::None => false,
            Withdrawal::One(i) => i == *drop,
            Withdrawal::All | Withdrawal::Stop => true,
        };
        let drops = self.waits(Ask::Drop).filter(withdrawn);
        self.kept = drops.filter(|drop| self.may_be_aboard(*drop)).collect();
        match self.case.withdrawal {
            Withdrawal::None => {}
            Withdrawal::One(i) => self.host.cancel(id(i)),
            Withdrawal::All => (0..3).for_each(|i| self.host.cancel(id(i))),
            Withdrawal::Stop => {
                for (_, task) in self.core.begin_stop(true) {
                    self.stop(task);
                }
            }
        }
    }

    /// Whether the payload of `drop`, which has not begun, may be aboard: the robot
    /// has one that no other order put or takes off, or nothing tells and no work
    /// received before could bring it yet.
    fn may_be_aboard(&self, drop: usize) -> bool {
        let handing = (0..drop).any(|i| self.case.asks[i] != Ask::Move && self.under_way(i));
        let waits = |i: usize| !self.begun.contains(&i) && !self.is_over(i);
        if handing {
            false
        } else if self.remembered || self.read == Some(true) {
            !self.waits(Ask::Drop).any(|other| other < drop)
        } else {
            self.read.is_none() && !(0..drop).any(|i| self.case.names_robot(i) && waits(i))
        }
    }

    /// A drop withdrawn with its payload aboard holds the robot, and the person who
    /// looks is shown the payload on it.
    fn check_the_kept(&mut self) {
        for drop in std::mem::take(&mut self.kept) {
            let on_robot = |hold: &Hold| matches!(hold.place, PayloadPlace::OnRobot { .. });
            if !self
                .held_orders()
                .any(|(order, hold)| order == drop && on_robot(hold))
            {
                self.broken.insert(NOT_KEPT.to_owned());
            }
        }
    }

    /// The robot gives `task` up, with nothing handed over.
    fn stop(&mut self, task: Uuid) {
        let handing = |work: &Work| matches!(work.kind.as_str(), "pick" | "drop");
        if self.case.ends_handover && self.work.as_ref().is_some_and(handing) {
            return;
        }
        if self.work.take_if(|work| work.task == task).is_some() {
            self.events.push(RobotTaskEvent::TaskFailed {
                robot_id: self.robot,
                task_id: task,
                error: CANCELLED.to_owned(),
                handshake: None,
                door: None,
                attempt: 1,
            });
        }
    }

    /// The robot fails the task it is on, where the case has it do so by now.
    fn meet_trouble(&mut self) {
        let Some(trouble) = self.case.trouble.filter(|_| !self.failed) else {
            return;
        };
        let hits = |work: &mut Work| {
            matches!(work.kind.as_str(), "pick" | "drop") == trouble.handover
                && work.order.is_some()
        };
        if self.ticks < trouble.at {
            return;
        }
        if let Some(work) = self.work.take_if(hits) {
            self.failed = true;
            self.broke_off = work.order;
            if trouble.taken {
                self.aboard.clear();
            }
            self.events.push(RobotTaskEvent::TaskFailed {
                robot_id: self.robot,
                task_id: work.task,
                error: "blocked".to_owned(),
                handshake: None,
                door: None,
                attempt: 0,
            });
        }
    }

    /// Checks the work that goes on since the last tick with nobody having looked.
    fn check_the_resumed(&mut self) {
        let held: BTreeSet<usize> = self.held_orders().map(|(order, _)| order).collect();
        let before = std::mem::replace(&mut self.held, held);
        let Some(trouble) = self.case.trouble else {
            return;
        };
        let resumed = before
            .into_iter()
            .any(|order| !self.held.contains(&order) && !self.is_over(order));
        if !resumed {
            return;
        }
        if trouble.handover {
            self.broken.insert(DONE_OVER.to_owned());
        }
        if self.case.sensor == Sensor::None {
            if trouble.min_grade < EvidenceGrade::L3 {
                self.broken.insert(UNSEEN.to_owned());
            }
        } else if self.aboard.is_empty() {
            self.broken.insert(GONE.to_owned());
        }
    }

    fn report(&mut self) -> RobotInput {
        self.ticks += 1;
        self.meet_trouble();
        let before = !self.aboard.is_empty();
        if let Some(work) = &mut self.work {
            work.left -= 1;
        }
        if let Some(done) = self.work.take_if(|work| work.left == 0) {
            match done.kind.as_str() {
                "pick" => {
                    self.stacked |= before;
                    self.aboard.push(done.order.expect("an order's"));
                    self.remembered = true;
                }
                "drop" => {
                    drop(self.aboard.drain(..1.min(self.aboard.len())));
                    self.remembered = false;
                }
                _ => {}
            }
            self.events.push(RobotTaskEvent::TaskCompleted {
                robot_id: self.robot,
                task_id: done.task,
            });
        }
        if self.core.charge_assignments.contains_key(&self.robot) {
            self.charge = 0.95;
        }
        self.read = match self.case.sensor {
            Sensor::None => None,
            Sensor::Prompt => Some(!self.aboard.is_empty()),
            Sensor::Late => Some(before),
        };
        let mut reads = sensing(self.robot, 0.0, self.read);
        reads.battery = self.charge;
        reads.task_events = std::mem::take(&mut self.events);
        reads.available = self.work.is_none();
        reads.reported_task = self.work.as_ref().map(|work| work.task);
        reads.reported_executing = reads.reported_task;
        reads
    }

    fn tick(&mut self, withdraws: bool) {
        let reads = self.report();
        if withdraws {
            self.withdraw();
        }
        let decision = self.core.begin_tick(&[reads]);
        for intent in &decision.interrupts {
            if let Interrupt::CancelTask { task_id } = intent.interrupt {
                self.stop(task_id);
            }
        }
        for sent in &decision.dispatches {
            let order = sent.spec.external_id.as_deref().and_then(number);
            if let Some(order) = order.filter(|order| self.begun.insert(*order)) {
                self.check_begin(order);
            }
            self.core.confirm_dispatch(sent.task_uuid, self.robot);
            if self.work.is_some() {
                self.broken.insert("two tasks at once".to_owned());
            }
            self.work = Some(Work {
                task: sent.task_uuid,
                order,
                kind: sent.spec.task_type.clone(),
                left: TASK_TICKS,
            });
        }
        self.core.finish_tick();
        if let Some(order) = self.broke_off.take()
            && !self.is_over(order)
            && !self.held_orders().any(|(held, _)| held == order)
        {
            // Given out again, it is yet to begin.
            self.begun.remove(&order);
        }
        self.check_the_ended();
        self.check_the_resumed();
        // Whatever ended or was withdrawn, and in which tick.
        let known = self.core.carrying_robots().contains(&self.robot);
        if self.remembered && !self.stacked && !known {
            self.broken
                .insert("the fleet forgets a payload it put aboard".into());
        }
        let tells = self.remembered || self.read == Some(true);
        let charges = self.core.charge_assignments.contains_key(&self.robot);
        if charges && tells && !self.aboard.is_empty() {
            self.broken
                .insert("a robot goes to charge with a payload".into());
        }
    }

    fn waits(&self, ask: Ask) -> impl Iterator<Item = usize> + '_ {
        (0..3).filter(move |i| {
            self.case.asks[*i] == ask && !self.begun.contains(i) && !self.ended.contains(i)
        })
    }

    /// Whether the upstream has been told that `order` ended.
    fn is_over(&self, order: usize) -> bool {
        use HostOrderState::{Cancelled, Completed, Failed};
        let report = self.host.status_of(&id(order));
        report.is_some_and(|r| matches!(r.state, Cancelled | Completed | Failed))
    }

    fn under_way(&self, order: usize) -> bool {
        self.begun.contains(&order) && !self.is_over(order)
    }

    /// The orders with a mission held for a person, each with its hold.
    fn held_orders(&self) -> impl Iterator<Item = (usize, &Hold)> {
        self.core.held().iter().filter_map(|(mission, hold)| {
            let mut orders = self.core.orders().iter();
            let of = orders.find(|record| record.missions().contains(mission))?;
            Some((number(of.external_id())?, hold))
        })
    }

    fn check_begin(&mut self, order: usize) {
        let ask = self.case.asks[order];
        let mut broken = Vec::new();
        if ask != Ask::Move && (0..3).any(|other| other != order && self.under_way(other)) {
            broken.push("a pick or drop goes out in the middle of another order");
        }
        match ask {
            Ask::Transport if !self.aboard.is_empty() && !self.stacked => {
                broken.push("a transport takes a robot that carries a payload");
            }
            Ask::Pick | Ask::Carry
                if !self.aboard.is_empty() && self.waits(Ask::Drop).next().is_some() =>
            {
                broken.push("a pick goes ahead of the drop of what is aboard");
            }
            Ask::Transport | Ask::Pick | Ask::Carry | Ask::Move => {}
            Ask::Drop => {
                if self.aboard.is_empty() && self.case.sensor != Sensor::None {
                    broken.push("a drop goes to a robot that reads empty");
                }
                let comes_first = |i: usize| self.case.names_robot(i) && !self.is_over(i);
                if self.aboard.is_empty() && (0..order).any(comes_first) {
                    broken.push("a drop goes ahead of the work that brings its payload");
                }
                if self.waits(Ask::Drop).any(|other| other < order) {
                    broken.push("a drop goes ahead of one received before it");
                }
                let taken_on = self.aboard.first().filter(|from| **from != FROM_BEFORE);
                if taken_on.is_some_and(|from| *from > order) {
                    broken.push("a drop puts down what was picked up for another");
                }
            }
        }
        self.broken.extend(broken.into_iter().map(str::to_owned));
    }

    fn check_the_ended(&mut self) {
        for order in 0..3 {
            let Some(report) = self.host.status_of(&id(order)) else {
                continue;
            };
            if self.is_over(order) && self.ended.insert(order) {
                let told = matches!(
                    report.payload_location,
                    Some(HostPayloadLocation::OnRobot { .. })
                );
                if told && self.aboard.is_empty() && self.case.sensor != Sensor::None {
                    self.broken
                        .insert("the upstream is told of a payload aboard an empty robot".into());
                }
            }
        }
        // Without a sensor, a drop that waits for nothing says itself that its payload
        // is aboard, and a person looks.
        let sensed = self.case.sensor != Sensor::None;
        let empty = |order: &usize| sensed || self.unfilled.contains(order);
        let held_for_nothing = self
            .held_orders()
            .any(|(order, _)| !self.begun.contains(&order) && empty(&order));
        if held_for_nothing && self.aboard.is_empty() {
            self.broken
                .insert("an empty robot is held for a drop that never began".into());
        }
    }

    /// Whether a person is told why the robot does no more, and it is true: it is held
    /// for a payload; its turn has come to a drop and it is empty; it carries what
    /// nobody told of and no drop comes first; or it is low, and nothing takes off
    /// the payload that keeps it from a charger.
    fn said(&self) -> bool {
        let mut waiting = (0..3).filter(|i| self.case.names_robot(*i) && !self.is_over(*i));
        let drops_next = waiting
            .next()
            .is_some_and(|i| self.case.asks[i] == Ask::Drop);
        let says = |code: &str, variant: Option<&str>| {
            self.core.active_alarms().any(|alarm| {
                let of = alarm.params.get("variant").map(String::as_str);
                alarm.code.as_str() == code && of == variant
            })
        };
        let loaded = !self.aboard.is_empty();
        !self.core.held().is_empty()
            || says(PAYLOAD_MISMATCH_CODE, Some("missing")) && !loaded && drops_next
            || says(PAYLOAD_MISMATCH_CODE, Some("unexpected"))
                && loaded
                && !self.remembered
                && !drops_next
            || says(CHARGE_HELD_LADEN_CODE, None)
                && self.remembered
                && self.waits(Ask::Drop).next().is_none()
    }

    /// Every order ended, or something says why not. A robot left with a payload and
    /// no drop to do waits for one: other robots do the transports.
    fn check_the_end(&mut self) {
        let drive_failed = self.failed && self.case.trouble.is_some_and(|t| !t.handover);
        if drive_failed && self.read == Some(true) && !self.core.held().is_empty() {
            self.broken.insert(LEFT.to_owned());
        }
        let left: Vec<usize> = (0..3).filter(|i| !self.ended.contains(i)).collect();
        let excused =
            !self.aboard.is_empty() && left.iter().all(|i| self.case.asks[*i] == Ask::Transport);
        if !left.is_empty() && !self.said() && !excused {
            self.broken.insert("work waits and nothing says why".into());
        }
    }
}

/// Which of the ways a robot can differ the cases take in.
struct Ways {
    asks: &'static [Ask],
    sensors: &'static [Sensor],
    ends_handover: &'static [bool],
}

const EVERYDAY: Ways = Ways {
    asks: &[Ask::Pick, Ask::Drop, Ask::Move, Ask::Transport],
    sensors: &[Sensor::None, Sensor::Prompt],
    ends_handover: &[false],
};

/// Every case of `ways`.
///
/// Of a robot that carries what neither the fleet remembers nor a sensor reads, only
/// the withdrawal of its drop is looked at: nothing else can be told. Left out:
///
/// - a pick for a loaded robot with no drop to do goes out, and is no fault here:
///   how many payloads a robot takes is not this rule's, nor what the fleet knows
///   of a robot that has taken two;
/// - an order that drops and then picks, and an order for a job at equipment: they
///   start as a drop and as a move do, and end as a pick and as a move do.
fn cases(ways: &Ways, withdrawals: &[(Withdrawal, u32)]) -> Vec<Case> {
    let kinds = ways.asks.len();
    let mut cases = Vec::new();
    let both = [false, true];
    let starts = [Start::Empty, Start::Remembered, Start::Unknown];
    for n in 0..kinds.pow(3) {
        let asks = [n % kinds, n / kinds % kinds, n / kinds / kinds].map(|i| ways.asks[i]);
        for urgent in (0..8).map(|u| [u & 1 != 0, u & 2 != 0, u & 4 != 0]) {
            for (start, &sensor) in starts
                .into_iter()
                .flat_map(|start| ways.sensors.iter().map(move |sensor| (start, sensor)))
            {
                for (busy, low) in both.into_iter().flat_map(|b| both.map(|l| (b, l))) {
                    for &(withdrawal, withdrawn_at) in withdrawals {
                        cases.extend(ways.ends_handover.iter().map(|&ends_handover| Case {
                            asks,
                            urgent,
                            start,
                            sensor,
                            busy,
                            low,
                            withdrawal,
                            withdrawn_at,
                            ends_handover,
                            trouble: None,
                        }));
                    }
                }
            }
        }
    }
    cases.retain(|case| !case.blind() || case.withdrawal != Withdrawal::None);
    cases
}

/// Plays `cases` out on every core, and fails with how many broke each rule and the
/// first that did.
fn play(cases: &[Case]) {
    let workers = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let parts: Vec<Vec<(String, Case)>> = std::thread::scope(|scope| {
        let play = |part: &[Case]| {
            let broken = part.iter().flat_map(|case| {
                let broken = Play::new(*case).run().into_iter();
                broken.map(|rule| (rule, *case))
            });
            broken.collect::<Vec<_>>()
        };
        let running: Vec<_> = cases
            .chunks(cases.len().div_ceil(workers))
            .map(|part| scope.spawn(move || play(part)))
            .collect();
        running
            .into_iter()
            .map(|part| part.join().expect("played"))
            .collect()
    });
    let mut broken: BTreeMap<String, (usize, Case)> = BTreeMap::new();
    for (rule, case) in parts.into_iter().flatten() {
        broken.entry(rule).or_insert((0, case)).0 += 1;
    }
    assert!(broken.is_empty(), "of {} cases: {broken:#?}", cases.len());
}

const WITHDRAWALS: [(Withdrawal, u32); 6] = [
    (Withdrawal::One(0), 2),
    (Withdrawal::One(1), 2),
    (Withdrawal::One(2), 2),
    (Withdrawal::All, 1),
    (Withdrawal::All, 6),
    (Withdrawal::Stop, 1),
];

#[test]
fn whatever_comes_together_each_payload_goes_where_it_should() {
    play(&cases(&EVERYDAY, &[(Withdrawal::None, 0)]));
}

/// With the last order the urgent one or none, and the robot busy or low but not both.
#[test]
fn whatever_is_withdrawn_no_robot_is_held_for_a_payload_it_has_not() {
    let mut cases = cases(&EVERYDAY, &WITHDRAWALS);
    cases.retain(|c| !(c.urgent[0] || c.urgent[1] || c.busy && c.low));
    play(&cases);
}

#[test]
#[ignore = "every combination: a minute on every core, for a change of the rule"]
fn whatever_is_withdrawn_in_every_combination() {
    play(&cases(&EVERYDAY, &WITHDRAWALS));
}

/// With orders that pick and drop for the robot they name, and a sensor that says late
/// what is aboard.
#[test]
#[ignore = "every combination: a minute on every core, for a change of the rule"]
fn whatever_the_sensor_says_late_in_every_combination() {
    let ways = Ways {
        asks: &[Ask::Pick, Ask::Drop, Ask::Move, Ask::Transport, Ask::Carry],
        sensors: &[Sensor::None, Sensor::Late],
        ends_handover: &[false],
    };
    play(&cases(&ways, &[(Withdrawal::None, 0)]));
    play(&cases(&ways, &WITHDRAWALS));
}

/// With a robot that ends the pick or drop it is in before it stops.
#[test]
#[ignore = "every combination: a minute on every core, for a change of the rule"]
fn whatever_is_withdrawn_in_the_middle_of_a_handover() {
    let ways = Ways {
        asks: &[Ask::Pick, Ask::Drop, Ask::Move, Ask::Transport, Ask::Carry],
        ends_handover: &[true],
        ..EVERYDAY
    };
    let mut withdrawals = WITHDRAWALS.to_vec();
    withdrawals.extend([(Withdrawal::All, 3), (Withdrawal::Stop, 4)]);
    play(&cases(&ways, &withdrawals));
}

/// `cases` with a drive, or a pick or drop, that fails early or late, with its payload left
/// alone or taken off, at a site of each grade.
fn troubled(cases: &[Case]) -> Vec<Case> {
    let mut troubled = Vec::new();
    for case in cases {
        for handover in [false, true] {
            for at in [1, 3, 6] {
                for taken in [false, true] {
                    for min_grade in [EvidenceGrade::L1, EvidenceGrade::L2, EvidenceGrade::L3] {
                        let trouble = Trouble {
                            handover,
                            at,
                            taken,
                            min_grade,
                        };
                        troubled.push(Case {
                            trouble: Some(trouble),
                            ..*case
                        });
                    }
                }
            }
        }
    }
    troubled
}

/// With none urgent, and the robot neither busy nor low.
#[test]
fn work_that_stopped_goes_on_by_itself_only_with_its_payload_seen_aboard() {
    let mut cases = cases(&EVERYDAY, &[(Withdrawal::None, 0)]);
    cases.retain(|c| !(c.urgent.contains(&true) || c.busy || c.low));
    play(&troubled(&cases));
}

#[test]
#[ignore = "every combination: a minute on every core, for a change of the rule"]
fn work_that_stopped_goes_on_in_every_combination() {
    let ways = Ways {
        asks: &[Ask::Pick, Ask::Drop, Ask::Move, Ask::Transport, Ask::Carry],
        ..EVERYDAY
    };
    play(&troubled(&cases(&ways, &[(Withdrawal::None, 0)])));
}
