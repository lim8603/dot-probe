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

use super::super::tests::{core_with_world, sensing};
use super::super::{FleetCore, RobotInput};
use crate::host_queue::QueuedHost;

/// What an order asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ask {
    /// Of the one robot, by name.
    Pick,
    Drop,
    Move,
    /// A pick and its drop, of any robot.
    Transport,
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

#[derive(Debug, Clone, Copy)]
struct Case {
    asks: [Ask; 3],
    urgent: [bool; 3],
    start: Start,
    sensor: bool,
    /// The robot is on other work when the orders come.
    busy: bool,
    low: bool,
    withdrawal: Withdrawal,
    /// How many ticks after the orders came the withdrawal does.
    withdrawn_at: u32,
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

struct Play {
    case: Case,
    core: FleetCore,
    host: QueuedHost,
    robot: Uuid,
    /// The payloads aboard, each by the order that picked it up, the oldest first.
    aboard: Vec<usize>,
    work: Option<Work>,
    /// What the robot says at its next report.
    events: Vec<RobotTaskEvent>,
    charge: f64,
    begun: BTreeSet<usize>,
    ended: BTreeSet<usize>,
    /// The drops that waited for a pick received before them as the withdrawal came:
    /// their payload was not aboard, sensor or not.
    unfilled: BTreeSet<usize>,
    broken: BTreeSet<String>,
}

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
        Ask::Transport => {
            let steps = vec![step(HostStepKind::Pick, "M"), step(HostStepKind::Drop, "B")];
            (steps, "B")
        }
    };
    let mut order = if ask == Ask::Transport {
        HostOrder::new(name, "M", at, "pallet")
    } else {
        let intent = OrderIntent::Move {
            destination: at.to_owned(),
            robot: Some("R-1".to_owned()),
        };
        HostOrder::from_intent(name, intent)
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
            work: None,
            events: Vec::new(),
            charge: if case.low { 0.2 } else { 0.85 },
            begun: BTreeSet::new(),
            ended: BTreeSet::new(),
            unfilled: BTreeSet::new(),
            broken: BTreeSet::new(),
        }
    }

    fn run(mut self) -> BTreeSet<String> {
        if self.case.busy {
            self.charge = 0.85;
            self.host.submit(order(BEFORE, Ask::Move, false));
            self.tick();
            if self.case.low {
                self.charge = 0.2;
            }
        }
        for (i, ask) in self.case.asks.into_iter().enumerate() {
            self.host.submit(order(&id(i), ask, self.case.urgent[i]));
        }
        let mut quiet = 0;
        for tick in 0..TICKS {
            if tick == self.case.withdrawn_at {
                self.withdraw();
            }
            self.tick();
            let over = self.ended.len() == 3 && self.work.is_none();
            quiet = if self.work.is_some() { 0 } else { quiet + 1 };
            if tick > self.case.withdrawn_at && (over || quiet >= QUIET_TICKS && self.said()) {
                break;
            }
        }
        self.check_the_end();
        self.broken
    }

    fn withdraw(&mut self) {
        let picks: Vec<usize> = self.waits(Ask::Pick).collect();
        let unfilled = |drop: &usize| picks.iter().any(|pick| pick < drop);
        self.unfilled = self.waits(Ask::Drop).filter(unfilled).collect();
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

    /// The robot gives `task` up, with nothing handed over.
    fn stop(&mut self, task: Uuid) {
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

    fn report(&mut self) -> RobotInput {
        if let Some(work) = &mut self.work {
            work.left -= 1;
        }
        if let Some(done) = self.work.take_if(|work| work.left == 0) {
            match done.kind.as_str() {
                "pick" => self.aboard.push(done.order.expect("an order's")),
                "drop" if !self.aboard.is_empty() => drop(self.aboard.remove(0)),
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
        let load = self.case.sensor.then_some(!self.aboard.is_empty());
        let mut reads = sensing(self.robot, 0.0, load);
        reads.battery = self.charge;
        reads.task_events = std::mem::take(&mut self.events);
        reads.available = self.work.is_none();
        reads.reported_task = self.work.as_ref().map(|work| work.task);
        reads.reported_executing = reads.reported_task;
        reads
    }

    fn tick(&mut self) {
        let reads = self.report();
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
        self.check_the_ended();
    }

    fn waits(&self, ask: Ask) -> impl Iterator<Item = usize> + '_ {
        (0..3).filter(move |i| {
            self.case.asks[*i] == ask && !self.begun.contains(i) && !self.ended.contains(i)
        })
    }

    fn check_begin(&mut self, order: usize) {
        let ask = self.case.asks[order];
        let mut broken = Vec::new();
        match ask {
            Ask::Transport if !self.aboard.is_empty() => {
                broken.push("a transport takes a robot that carries a payload");
            }
            Ask::Pick if !self.aboard.is_empty() && self.waits(Ask::Drop).next().is_some() => {
                broken.push("a pick goes ahead of the drop of what is aboard");
            }
            Ask::Transport | Ask::Pick | Ask::Move => {}
            Ask::Drop => {
                if self.aboard.is_empty() && self.case.sensor {
                    broken.push("a drop goes to a robot that reads empty");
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
        let ended = |state| {
            use HostOrderState::{Cancelled, Completed, Failed};
            matches!(state, Cancelled | Completed | Failed)
        };
        for order in 0..3 {
            let Some(report) = self.host.status_of(&id(order)) else {
                continue;
            };
            if ended(report.state) && self.ended.insert(order) {
                let told = matches!(
                    report.payload_location,
                    Some(HostPayloadLocation::OnRobot { .. })
                );
                if told && self.aboard.is_empty() && self.case.sensor {
                    self.broken
                        .insert("the upstream is told of a payload aboard an empty robot".into());
                }
            }
        }
        // Without a sensor, a drop that waits for nothing says itself that its payload
        // is aboard, and a person looks.
        let empty = |order: usize| self.case.sensor || self.unfilled.contains(&order);
        let held_for_nothing = self.core.held().keys().any(|mission| {
            let order = self.core.orders().iter().find_map(|record| {
                let of = record.missions().contains(mission);
                of.then(|| number(record.external_id())).flatten()
            });
            order.is_some_and(|order| !self.begun.contains(&order) && empty(order))
        });
        if held_for_nothing && self.aboard.is_empty() {
            self.broken
                .insert("an empty robot is held for a drop that never began".into());
        }
    }

    fn said(&self) -> bool {
        !self.core.held().is_empty() || self.core.active_alarms().next().is_some()
    }

    /// Every order ended, or something says why not. A robot left with a payload and
    /// no drop to do waits for one: other robots do the transports.
    fn check_the_end(&mut self) {
        let left: Vec<usize> = (0..3).filter(|i| !self.ended.contains(i)).collect();
        let excused =
            !self.aboard.is_empty() && left.iter().all(|i| self.case.asks[*i] == Ask::Transport);
        if !left.is_empty() && !self.said() && !excused {
            self.broken.insert("work waits and nothing says why".into());
        }
    }
}

/// The cases a rule covers. Left out is a robot that carries what neither the fleet
/// remembers nor a sensor reads: nothing can tell.
fn cases(withdrawals: &[(Withdrawal, u32)]) -> Vec<Case> {
    let mut cases = Vec::new();
    let asks = [Ask::Pick, Ask::Drop, Ask::Move, Ask::Transport];
    let both = [false, true];
    for n in 0..64_usize {
        for u in 0..8_usize {
            for start in [Start::Empty, Start::Remembered, Start::Unknown] {
                for sensor in both {
                    if start == Start::Unknown && !sensor {
                        continue;
                    }
                    for (busy, low) in both.into_iter().flat_map(|b| both.map(|l| (b, l))) {
                        for &(withdrawal, withdrawn_at) in withdrawals {
                            cases.push(Case {
                                asks: [asks[n % 4], asks[n / 4 % 4], asks[n / 16]],
                                urgent: [u & 1 != 0, u & 2 != 0, u & 4 != 0],
                                start,
                                sensor,
                                busy,
                                low,
                                withdrawal,
                                withdrawn_at,
                            });
                        }
                    }
                }
            }
        }
    }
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
    play(&cases(&[(Withdrawal::None, 0)]));
}

/// With the last order the urgent one or none, and the robot busy or low but not both.
#[test]
fn whatever_is_withdrawn_no_robot_is_held_for_a_payload_it_has_not() {
    let mut cases = cases(&WITHDRAWALS);
    cases.retain(|c| !(c.urgent[0] || c.urgent[1] || c.busy && c.low));
    play(&cases);
}

#[test]
#[ignore = "every combination: a minute on every core, for a change of the rule"]
fn whatever_is_withdrawn_in_every_combination() {
    play(&cases(&WITHDRAWALS));
}
