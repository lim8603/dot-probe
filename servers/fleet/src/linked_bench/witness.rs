//! What became of each order on the floor, whatever the fleet makes of it: where the
//! robots stood, and all that was said between them and the fleet's adapters.
//!
//! It outlives the fleet runs, so it knows of work a run forgot, and it does not know
//! which protocol a robot speaks.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use probe_fleet_interface::handover::{InitRobot, RobotAnnounce, SyncRobot};
use probe_fleet_interface::{
    AdapterAck, AdapterError, Capabilities, CountersCommand, CountersReceipt, DispatchReceipt,
    FleetInterfacePort, Interrupt, PoseGiven, PoseReceipt, ReleaseReceipt, RobotCounters,
    RobotSettingsReport, RobotStateUpdated, RobotTaskEvent, TaskSpec,
};
use probe_host_interface::{HostOrder, OrderIntent};
use uuid::Uuid;

use super::wire::{Word, off_way};
use crate::clock;

#[cfg(test)]
mod tests;

/// How near a place a robot that stands there is, m.
const NEAR_M: f64 = 0.3;
/// Two robots whose centres are nearer than this are in one another whichever way they
/// face, m: every robot of the bench is 0.8 m wide or more.
const WIDTH_M: f64 = 0.8;
/// Two robots whose centres are farther apart than this do not touch whichever way they
/// face, m: a robot of the bench is 1.0 m by 0.8 m.
const TOUCH_M: f64 = 1.3;
/// Two places a robot says one after the other that are farther apart than this it cannot
/// have driven between, m: it says one a second or more often, and drives 2 m/s at most.
const JUMP_M: f64 = 3.0;

/// See the module.
#[derive(Default)]
pub(super) struct Witness(Mutex<Seen>);

#[derive(Default)]
struct Seen {
    /// By the upstream's id.
    orders: BTreeMap<String, Work>,
    /// By task sent out for an order.
    tasks: HashMap<Uuid, Sent>,
    /// Those of them a robot has said it finished.
    done: BTreeSet<Uuid>,
    /// By robot: where it was a step ago.
    was_at: HashMap<Uuid, (f64, f64)>,
    /// The robots people drive by hand, who keep them off the others.
    by_hand: BTreeSet<Uuid>,
    /// By robot: when a person last took it over.
    taken_over: HashMap<Uuid, TakenOver>,
    /// By robot: the last any fleet heard of it.
    heard: HashMap<Uuid, Heard>,
    /// The ways the fleet let robots onto and has not heard the end of.
    ways: Vec<Way>,
    /// By robot: the task it last said to this fleet run that it is at.
    at_work: HashMap<Uuid, Uuid>,
    /// When a robot first said something to this fleet run.
    first_word: Option<Instant>,
    /// The first rule found broken.
    broken: Option<String>,
    /// The first two robots that drove into each other where no fleet could know of it.
    unforeseen: Option<([Uuid; 2], String)>,
}

struct TakenOver {
    at: Instant,
    /// It was out of reach by then.
    out_of_reach: bool,
    /// When the person gave it back; `None` while the person has it.
    given_back: Option<Instant>,
}

struct Heard {
    word: Word,
    /// Where it said it was before it last said that it was somewhere it cannot have driven
    /// to since: a fleet that doubts the new place keeps this one from the others too.
    before: Option<(f64, f64)>,
}

/// The way a robot was sent on with one try of a task.
struct Way {
    robot: Uuid,
    task: Uuid,
    attempt: u32,
    /// Where it was heard last as it was sent, and the nodes of its route.
    points: Vec<(f64, f64)>,
    /// How many of `points` it is let drive to.
    let_on: usize,
}

struct Place {
    id: String,
    at: (f64, f64),
}

/// A task of an order: which, where it is, and of what type.
struct Sent {
    order: String,
    place: String,
    task_type: String,
}

struct Work {
    /// Where its payload is taken up; `None` for an order that carries none.
    from: Option<Place>,
    to: Place,
    /// The robot takes its payload up and puts it down itself; people do otherwise.
    by_itself: bool,
    /// The robots its work was sent to.
    sent_to: BTreeSet<Uuid>,
    /// How many times a robot was sent to `from` for it.
    fetches: usize,
    /// Those of them that stood at `from` since, or all with nothing to take up.
    been_there: BTreeSet<Uuid>,
    /// One of those stood at `to` since.
    delivered: bool,
    /// The robot that said it finished its way to `from`, and since when: from then on
    /// the payload may be aboard it, until it says it is where it goes.
    carrier: Option<(Uuid, Instant)>,
    /// A robot said so. A robot lists what it finished for as long as its order goes on.
    put_down: bool,
}

fn near(a: (f64, f64), b: (f64, f64), within: f64) -> bool {
    (a.0 - b.0).hypot(a.1 - b.1) < within
}

impl Witness {
    fn seen(&self) -> MutexGuard<'_, Seen> {
        self.0.lock().expect("no use of what was seen panicked")
    }

    /// Follows `order` from here on. `at` says where a place is.
    pub(super) fn follow(&self, order: &HostOrder, at: impl Fn(&str) -> (f64, f64)) {
        let place = |id: &str| Place {
            id: id.to_owned(),
            at: at(id),
        };
        let (from, to) = match &order.intent {
            OrderIntent::Transport {
                origin,
                destination,
                ..
            } => (Some(place(origin)), place(destination)),
            OrderIntent::Move { destination, .. } => (None, place(destination)),
            other => panic!("the bench does not follow {other:?}"),
        };
        let work = Work {
            from,
            to,
            by_itself: !order.steps.is_empty(),
            sent_to: BTreeSet::new(),
            fetches: 0,
            been_there: BTreeSet::new(),
            delivered: false,
            carrier: None,
            put_down: false,
        };
        self.seen().orders.insert(order.external_id.clone(), work);
    }

    /// The payload of `order` goes to `id`, at `at`, from here on: what a robot finished
    /// before put it down nowhere.
    pub(super) fn goes_to(&self, order: &str, id: &str, at: (f64, f64)) {
        let mut seen = self.seen();
        let Seen {
            orders,
            tasks,
            done,
            ..
        } = &mut *seen;
        let work = orders.get_mut(order).expect("an order followed");
        if work.to.id == id {
            return;
        }
        let id = id.to_owned();
        work.to = Place { id, at };
        work.delivered = false;
        work.put_down = false;
        tasks.retain(|task, sent| sent.order != order || !done.contains(task));
    }

    /// A person takes `robot` over and drives it by hand from now on, `out_of_reach` or not:
    /// whom it comes near meanwhile is for that person to see to.
    pub(super) fn is_taken_over(&self, robot: Uuid, out_of_reach: bool) {
        let at = clock::now();
        let mut seen = self.seen();
        seen.by_hand.insert(robot);
        let taken_over = TakenOver {
            at,
            out_of_reach,
            given_back: None,
        };
        seen.taken_over.insert(robot, taken_over);
    }

    /// The person who has `robot` gives it back.
    pub(super) fn is_given_back(&self, robot: Uuid) {
        let mut seen = self.seen();
        seen.by_hand.remove(&robot);
        if let Some(taken_over) = seen.taken_over.get_mut(&robot) {
            taken_over.given_back = Some(clock::now());
        }
    }

    /// A step after which `robot` is at `at`, with the last a fleet heard of it.
    pub(super) fn step(&self, robot: Uuid, at: (f64, f64), word: Option<Word>) {
        let mut seen = self.seen();
        if let Some(word) = word {
            seen.hear(robot, word);
        }
        let was = seen.was_at.insert(robot, at);
        seen.look_for_a_crash(robot, at);
        if !was.is_some_and(|was| near(was, at, 1e-6)) {
            return;
        }
        for work in seen.orders.values_mut() {
            if !work.sent_to.contains(&robot) {
                continue;
            }
            if work
                .from
                .as_ref()
                .is_none_or(|from| near(from.at, at, NEAR_M))
            {
                work.been_there.insert(robot);
            }
            work.delivered |= work.been_there.contains(&robot) && near(work.to.at, at, NEAR_M);
        }
    }

    /// Whether a robot took `order` where it goes, and its payload from where it was.
    pub(super) fn was_delivered(&self, order: &str) -> bool {
        let seen = self.seen();
        let work = &seen.orders[order];
        // With no lag the fleet hears of a stop before the step that sees the robot stand.
        let mut robots = work.been_there.iter().filter_map(|r| seen.was_at.get(r));
        work.delivered || robots.any(|at| near(work.to.at, *at, NEAR_M))
    }

    /// The robot the payload of `order` may be aboard, as the fleet could know at `at`.
    pub(super) fn carrier(&self, order: &str, at: Instant) -> Option<Uuid> {
        let carrier = self.seen().orders[order].carrier;
        carrier
            .filter(|(_, since)| *since < at)
            .map(|(robot, _)| robot)
    }

    /// Whether the robot of `order` takes its payload up itself, so that its own word tells
    /// whether that is aboard.
    pub(super) fn is_loaded_by_robot(&self, order: &str) -> bool {
        self.seen().orders[order].by_itself
    }

    /// Where the payload of `order` is taken up; `None` for one that carries none.
    pub(super) fn fetched_from(&self, order: &str) -> Option<String> {
        let seen = self.seen();
        let work = seen.orders.get(order)?;
        work.from.as_ref().map(|from| from.id.clone())
    }

    /// How many times a robot was sent to where the payload of `order` was, by any run.
    pub(super) fn fetches(&self, order: &str) -> usize {
        self.seen().orders[order].fetches
    }

    /// The first rule found broken between the robots and the fleet, once.
    pub(super) fn take_broken(&self) -> Option<String> {
        self.seen().broken.take()
    }

    /// The first two robots found to have driven into each other with no fleet able to know
    /// of it, once: that breaks no rule.
    pub(super) fn take_unforeseen(&self) -> Option<String> {
        self.seen().unforeseen.take().map(|(_, why)| why)
    }

    /// The fleet run is gone: the next hears every robot anew.
    pub(super) fn forget_words(&self) {
        let mut seen = self.seen();
        seen.at_work.clear();
        seen.first_word = None;
    }

    /// Whether any robot said something to this fleet run before `at`.
    pub(super) fn heard_any_before(&self, at: Instant) -> bool {
        self.seen().first_word.is_some_and(|first| first < at)
    }

    /// `robot` is told `interrupt`.
    fn told(&self, robot: Uuid, interrupt: &Interrupt) {
        let Interrupt::Release {
            task_id,
            attempt,
            released_until,
            released_beyond_mm,
            ..
        } = interrupt
        else {
            return;
        };
        let let_on = points_let_on(Some(*released_until), *released_beyond_mm);
        let mut seen = self.seen();
        let ways = seen.ways.iter_mut();
        let its = ways.filter(|way| (way.robot, way.task) == (robot, *task_id));
        for way in its.filter(|way| way.attempt == *attempt) {
            way.let_on = way.let_on.max(let_on);
        }
    }

    fn sent(&self, robot: Uuid, task: &TaskSpec) {
        self.seen().let_onto(robot, task);
        let (Some(order), Some(target)) = (&task.external_id, &task.target) else {
            return;
        };
        let mut seen = self.seen();
        let place = target.place().to_owned();
        let sent = Sent {
            order: order.clone(),
            place: place.clone(),
            task_type: task.task_type.clone(),
        };
        seen.tasks.insert(task.task_id, sent);
        let Some(work) = seen.orders.get_mut(order) else {
            return;
        };
        if task.task_type == "drop" && work.to.id != place {
            let to = &work.to.id;
            let why = format!("robot {robot} is sent to put {order} down at {place}, not at {to}");
            seen.broken.get_or_insert(why);
            return;
        }
        let fetches = work.from.as_ref().is_some_and(|from| from.id == place);
        work.fetches += usize::from(fetches);
        work.sent_to.insert(robot);
        let another = work
            .carrier
            .filter(|(carrier, since)| *carrier != robot && *since < clock::now());
        if let Some((carrier, _)) = another {
            seen.broken.get_or_insert(format!(
                "{order} went out to robot {robot} while its payload may be aboard robot {carrier}"
            ));
        }
    }

    fn heard(&self, state: &RobotStateUpdated) {
        let robot = state.robot_id;
        let mut seen = self.seen();
        seen.first_word.get_or_insert_with(clock::now);
        for task in &state.completed_tasks {
            seen.finished(robot, *task);
        }
        let Some(task) = state.executing_task else {
            seen.at_work.remove(&robot);
            return;
        };
        seen.at_work.insert(robot, task);
        let mut at_it = seen.at_work.iter();
        let other = at_it.find(|(other, its)| **other != robot && **its == task);
        if let Some((other, _)) = other {
            let why = format!("robots {other} and {robot} are both at task {task}");
            seen.broken.get_or_insert(why);
        }
    }
}

/// How many points of a [`Way`] a robot is let drive to by a release up to the node at index
/// `until` and `beyond_mm` past it; to all of them by none.
fn points_let_on(until: Option<u32>, beyond_mm: u32) -> usize {
    until.map_or(usize::MAX, |until| {
        // The place it was sent from comes before the nodes.
        until as usize + 2 + usize::from(beyond_mm > 0)
    })
}

impl Seen {
    fn hear(&mut self, robot: Uuid, word: Word) {
        let last = self.heard.get(&robot);
        let mut before = last.and_then(|last| last.before);
        if let Some((was, now)) = last.and_then(|last| last.word.place).zip(word.place)
            && !near(was, now, JUMP_M)
        {
            before = Some(was);
        }
        self.heard.insert(robot, Heard { word, before });
    }

    fn let_onto(&mut self, robot: Uuid, task: &TaskSpec) {
        if task.route.is_empty() {
            return;
        }
        let nodes = task.parameters.get("route_points");
        let nodes = nodes.and_then(|nodes| serde_json::from_value(nodes.clone()).ok());
        let nodes: Vec<(f64, f64)> = nodes.expect("a route comes with where its nodes are");
        let stood = self.heard.get(&robot).and_then(|heard| heard.word.place);
        let from = stood.or_else(|| nodes.first().copied());
        self.ways.push(Way {
            robot,
            task: task.task_id,
            attempt: task.attempt,
            points: from.into_iter().chain(nodes).collect(),
            let_on: points_let_on(task.released_until, task.released_beyond_mm),
        });
    }

    /// Notes each robot that `robot`, at `at`, is in, where a person has neither.
    fn look_for_a_crash(&mut self, robot: Uuid, at: (f64, f64)) {
        if self.by_hand.contains(&robot) {
            return;
        }
        let others = self.was_at.iter().filter(|(other, its)| {
            **other != robot && !self.by_hand.contains(other) && near(**its, at, WIDTH_M)
        });
        let others: Vec<(Uuid, (f64, f64))> = others.map(|(id, its)| (*id, *its)).collect();
        for (other, its) in others {
            let mut pair = [robot, other];
            pair.sort_unstable();
            // They stay in each other, and one may be heard again meanwhile.
            if self
                .unforeseen
                .as_ref()
                .is_some_and(|(met, _)| *met == pair)
            {
                continue;
            }
            let why = format!("robots {other} and {robot} drove into each other at {at:?}");
            if pair.iter().any(|one| self.is_unknowable(*one, [at, its])) {
                self.unforeseen.get_or_insert((pair, why));
            } else {
                self.broken.get_or_insert(why);
            }
        }
    }

    /// Whether no fleet could know that `robot` was where another is in it, the two being at
    /// `met`: a person took it over out of reach and no word of it got to a fleet since, or
    /// the last that did was said with the person still driving it, and they met clear of all
    /// the fleet has to keep from others for a robot it does not hear.
    /// That is where it said it was, believed or not, and the way it was let onto. What is
    /// not known for sure counts against it: a defect of the fleet's must not pass for this.
    fn is_unknowable(&self, robot: Uuid, met: [(f64, f64); 2]) -> bool {
        let (Some(taken_over), Some(heard)) = (self.taken_over.get(&robot), self.heard.get(&robot))
        else {
            return false;
        };
        let Some(said) = heard.word.place else {
            return false;
        };
        let clear_of = |way: &[(f64, f64)]| met.iter().all(|at| off_way(*at, way) > TOUCH_M);
        let mut ways = self.ways.iter().filter(|way| way.robot == robot);
        let unheard_since = taken_over.out_of_reach && heard.word.at < taken_over.at;
        let heard_in_hand = heard.word.at >= taken_over.at
            && taken_over.given_back.is_some_and(|at| heard.word.at < at);
        (unheard_since || heard_in_hand)
            && clear_of(&[said])
            && heard.before.is_none_or(|before| clear_of(&[before]))
            && ways.all(|way| clear_of(&way.points[..way.let_on.min(way.points.len())]))
    }

    /// `robot` says it failed `task`, by the try `attempt` where that is not 0.
    fn failed(&mut self, robot: Uuid, task: Uuid, attempt: u32) {
        self.ways.retain(|way| {
            (way.robot, way.task) != (robot, task) || (attempt != 0 && way.attempt > attempt)
        });
    }

    /// `robot` says it finished `task`.
    fn finished(&mut self, robot: Uuid, task: Uuid) {
        self.ways
            .retain(|way| (way.robot, way.task) != (robot, task));
        let Some(sent) = self.tasks.get(&task) else {
            return;
        };
        self.done.insert(task);
        let Some(work) = self.orders.get_mut(&sent.order) else {
            return;
        };
        let puts_down = !work.by_itself || sent.task_type == "drop";
        if work.to.id == sent.place && puts_down {
            work.carrier = None;
            work.put_down = true;
        } else if work.from.as_ref().is_some_and(|from| from.id == sent.place) && !work.put_down {
            work.carrier.get_or_insert((robot, clock::now()));
        }
    }
}

/// A robot's port with the witness beside it.
pub(super) struct WatchedPort {
    port: Box<dyn FleetInterfacePort>,
    witness: Arc<Witness>,
    states: Mutex<Relay<RobotStateUpdated>>,
    events: Mutex<Relay<RobotTaskEvent>>,
}

/// Passes what the port says on, once the witness has it.
struct Relay<T> {
    said: Receiver<T>,
    to: Sender<T>,
    taken: Option<Receiver<T>>,
}

impl<T> Relay<T> {
    fn new(said: Receiver<T>) -> Self {
        let (to, taken) = mpsc::channel();
        Self {
            said,
            to,
            taken: Some(taken),
        }
    }

    fn pass_on(&mut self, see: impl Fn(&T)) {
        for word in self.said.try_iter() {
            see(&word);
            // Nobody takes it once the fleet's side of the port is gone.
            let _ = self.to.send(word);
        }
    }
}

impl WatchedPort {
    pub(super) fn new(port: Box<dyn FleetInterfacePort>, witness: &Arc<Witness>) -> Self {
        Self {
            states: Mutex::new(Relay::new(port.subscribe_state())),
            events: Mutex::new(Relay::new(port.subscribe_events())),
            witness: Arc::clone(witness),
            port,
        }
    }
}

fn take_once<T>(relay: &Mutex<Relay<T>>) -> Receiver<T> {
    let mut relay = relay.lock().expect("the relay");
    relay.taken.take().expect("subscribed once")
}

impl FleetInterfacePort for WatchedPort {
    fn adapter_id(&self) -> Uuid {
        self.port.adapter_id()
    }

    fn robot_id(&self) -> Uuid {
        self.port.robot_id()
    }

    fn capabilities(&self) -> &Capabilities {
        self.port.capabilities()
    }

    fn dispatch(&mut self, task: &TaskSpec) -> Result<AdapterAck, AdapterError> {
        self.witness.sent(self.port.robot_id(), task);
        self.port.dispatch(task)
    }

    fn send_dispatch(&mut self, task: &TaskSpec) -> DispatchReceipt {
        self.witness.sent(self.port.robot_id(), task);
        self.port.send_dispatch(task)
    }

    fn interrupt(&mut self, interrupt: &Interrupt) -> Result<AdapterAck, AdapterError> {
        self.witness.told(self.port.robot_id(), interrupt);
        self.port.interrupt(interrupt)
    }

    fn subscribe_state(&self) -> Receiver<RobotStateUpdated> {
        take_once(&self.states)
    }

    fn subscribe_events(&self) -> Receiver<RobotTaskEvent> {
        take_once(&self.events)
    }

    /// The fleet calls this right before it reads what the robot said.
    fn advance(&mut self, dt_ms: u64) {
        self.port.advance(dt_ms);
        let witness = &self.witness;
        let states = self.states.get_mut().expect("the relay");
        states.pass_on(|state| witness.heard(state));
        let events = self.events.get_mut().expect("the relay");
        events.pass_on(|event| match event {
            RobotTaskEvent::TaskCompleted { robot_id, task_id } => {
                witness.seen().finished(*robot_id, *task_id);
            }
            RobotTaskEvent::TaskFailed {
                robot_id,
                task_id,
                attempt,
                ..
            } => witness.seen().failed(*robot_id, *task_id, *attempt),
            _ => {}
        });
    }

    fn subscribe_announce(&self) -> Option<Receiver<RobotAnnounce>> {
        self.port.subscribe_announce()
    }

    fn subscribe_counters(&self) -> Option<Receiver<RobotCounters>> {
        self.port.subscribe_counters()
    }

    fn subscribe_settings(&self) -> Option<Receiver<RobotSettingsReport>> {
        self.port.subscribe_settings()
    }

    fn init(&mut self, init: &InitRobot) -> Result<AdapterAck, AdapterError> {
        self.port.init(init)
    }

    fn sync(&mut self, sync: &SyncRobot) -> Result<AdapterAck, AdapterError> {
        self.port.sync(sync)
    }

    fn send_counters(&mut self, command: &CountersCommand) -> CountersReceipt {
        self.port.send_counters(command)
    }

    fn release_stop(&mut self) -> Result<ReleaseReceipt, AdapterError> {
        self.port.release_stop()
    }

    fn set_offline_after(&mut self, offline_after: Duration) {
        self.port.set_offline_after(offline_after);
    }

    fn reports_within(&self) -> Option<Duration> {
        self.port.reports_within()
    }

    fn takes_pose(&self) -> Option<bool> {
        self.port.takes_pose()
    }

    fn send_pose(&mut self, given: &PoseGiven) -> Result<PoseReceipt, AdapterError> {
        self.port.send_pose(given)
    }
}
