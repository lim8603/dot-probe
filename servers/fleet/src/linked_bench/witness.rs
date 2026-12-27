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

use crate::clock;

/// How near a place a robot that stands there is, m.
const NEAR_M: f64 = 0.3;
/// Two robots whose centres are nearer than this are in one another whichever way they
/// face, m: every robot of the bench is 0.8 m wide or more.
const WIDTH_M: f64 = 0.8;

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
    /// By robot: the task it last said to this fleet run that it is at.
    at_work: HashMap<Uuid, Uuid>,
    /// When a robot first said something to this fleet run.
    first_word: Option<Instant>,
    /// The first rule found broken.
    broken: Option<String>,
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

    /// A person drives `robot` by hand from now on, or no longer: whom it comes near
    /// meanwhile is for that person to see to.
    pub(super) fn excuse(&self, robot: Uuid, by_hand: bool) {
        let mut seen = self.seen();
        if by_hand {
            seen.by_hand.insert(robot);
        } else {
            seen.by_hand.remove(&robot);
        }
    }

    /// A step after which `robot` is at `at`.
    pub(super) fn step(&self, robot: Uuid, at: (f64, f64)) {
        let mut seen = self.seen();
        let was = seen.was_at.insert(robot, at);
        let mut others = seen.was_at.iter().filter(|(other, _)| {
            **other != robot && !seen.by_hand.contains(other) && !seen.by_hand.contains(&robot)
        });
        if let Some((other, _)) = others.find(|(_, its)| near(**its, at, WIDTH_M)) {
            let why = format!("robots {other} and {robot} drove into each other at {at:?}");
            seen.broken.get_or_insert(why);
        }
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

    fn sent(&self, robot: Uuid, task: &TaskSpec) {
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

impl Seen {
    /// `robot` says it finished `task`.
    fn finished(&mut self, robot: Uuid, task: Uuid) {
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
        events.pass_on(|event| {
            if let RobotTaskEvent::TaskCompleted { robot_id, task_id } = event {
                witness.seen().finished(*robot_id, *task_id);
            }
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
