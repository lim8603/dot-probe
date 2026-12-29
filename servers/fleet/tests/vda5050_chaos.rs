//! The fleet's VDA 5050 adapter against the virtual robot, on a link that loses, keeps
//! back and breaks, with a fleet that restarts and stops its robots at any time, and people
//! who take them over and drive them elsewhere. No network and no real clock: each run
//! follows from its seed, and a rule that breaks names it.
// Integration-test binary: `clippy.toml`'s allow-*-in-tests reaches `#[test]`
// functions but not the fixture helpers they call, and a panic in setup *is*
// this suite failing.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};

use probe_fleet_interface::handover::{CANCELLED, PATH_DROPPED, ROUTE_UNKNOWN};
use probe_fleet_interface::{
    AdapterAck, BundleNotice, DispatchReceipt, EMERGENCY_STOP, EquipmentStep, InitRobot, Interrupt,
    LayoutRef, RobotStateUpdated, RobotTaskEvent, TAKEN_OVER, TaskSpec, route_hash,
};
use probe_fleet_interface_vda5050::link::{
    Layouts, Now, Out, PAUSED_AT_ROBOT, RobotLink, STOP_NOT_TAKEN, STOPPED_BY_PAUSE,
};
use probe_vda_robot::catalogue::factsheet;
use probe_vda_robot::message::{ActionState, ActionStatus, Events, Header, OperatingMode};
use probe_vda_robot::robot::Robot;
use probe_vda_robot::roster::{Place, Roster};
use probe_world::{LAYOUT_FORMAT, LayoutBundle, TaskBinding};
use serde_json::{Value, json};
use uuid::Uuid;

const MAP: &str = "floor-1";
const HASH: &str = "h1";
const SERIAL: &str = "VDA-01";
/// The nodes of a line, 5 m apart.
const LINE: [&str; 5] = ["A", "B", "C", "D", "E"];

/// How near (m) a node the fleet takes a robot to stand on it.
const ON_NODE_M: f64 = 0.25;
/// How far (m) a robot may move to charge where it stands: onto the node, and no farther.
const TO_CHARGE_M: f64 = 0.5;
/// The charge (%) a battery is full at.
const FULL: f64 = 95.0;
/// How far (m) off the line a robot may stand for the fleet to send it work.
const OFF_LINE_M: f64 = 0.5;

/// Seconds of one step.
const STEP: f64 = 0.1;
/// Everything goes wrong until here,
const CHAOS_S: f64 = 90.0;
/// and nothing from here on: the work must come to run again.
const CALM_S: f64 = 90.0;
/// How often the fleet asks for its stop again, as long as it stands.
const STOP_EVERY_S: f64 = 1.0;
/// The fleet takes a robot unheard for as long for gone, and asks nothing of it.
const SILENT_AFTER_S: f64 = 10.0;
/// How long the fleet may wait to hear what came of its stop.
const STOP_SAID_WITHIN_S: f64 = 12.0;
/// Nothing is told of a robot unheard for as long: the wait for that starts anew after it.
const QUIET_S: f64 = 5.0;
/// How long the robot may stand with nothing to say why.
const SAID_WITHIN_S: f64 = 45.0;
/// How long the fleet lets a robot say nothing of work it gave it.
const LOST_AFTER_S: f64 = 25.0;

/// Repeatable chance.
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
        usize::try_from(self.roll() % n as u64).unwrap()
    }

    /// True once in `n` on average.
    fn once_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }

    fn seconds(&mut self, most: usize) -> f64 {
        f64::from(u32::try_from(self.below(most * 10)).unwrap()) / 10.0
    }
}

fn bundle() -> Vec<u8> {
    let nodes: Vec<Value> = (0_u8..)
        .zip(LINE)
        .map(|(i, id)| {
            json!({"id": id, "x": 5.0 * f64::from(i), "y": 0.0, "theta": 0.0,
                   "constraints": [], "service_point": false, "enabled": true})
        })
        .collect();
    let link = |from: &str, to: &str| {
        json!({"id": format!("{from}{to}"), "from": from, "to": to, "speed_limit": null,
               "cost": null, "enabled": true})
    };
    let links: Vec<Value> = LINE
        .windows(2)
        .flat_map(|pair| [link(pair[0], pair[1]), link(pair[1], pair[0])])
        .collect();
    let bundle = json!({"format": LAYOUT_FORMAT, "map": MAP, "frame": "cad",
                        "node_arrival_radius": 0.2, "nodes": nodes, "links": links});
    serde_json::from_value::<LayoutBundle>(bundle)
        .unwrap()
        .to_bytes()
}

/// What the fleet asked for an instant action for, by its id.
fn why(action_id: &str) -> Option<&str> {
    action_id.split('.').nth(1)
}

/// The id and type of the action in a message.
fn action_of(payload: &[u8]) -> (String, String) {
    let message: Value = serde_json::from_slice(payload).unwrap();
    let of = |key: &str| message["actions"][0][key].as_str().unwrap().to_owned();
    (of("actionId"), of("actionType"))
}

fn listed_as(payload: &[u8], status: &str) -> Value {
    let (id, kind) = action_of(payload);
    json!({"actionId": id, "actionType": kind, "actionStatus": status})
}

/// What a restarted fleet knows of why it called its work off.
#[derive(Clone, Copy, PartialEq)]
enum Why {
    /// It does.
    Known,
    /// It read it back, and asks for the cancel once more when it hears the robot.
    ReadBack,
    /// That cancel was refused.
    Forgotten,
}

/// Work the fleet gave the robot.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each holds of the work or not, apart from the others"
)]
struct Job {
    spec: TaskSpec,
    released: u32,
    revision: u32,
    receipt: Option<DispatchReceipt>,
    /// The fleet told the robot to give it up.
    called_off: bool,
    why: Why,
    /// The fleet restarted with it under way.
    restored: bool,
    /// The robot was told to give it up.
    cancel_there: bool,
    /// When the robot last said it was on it, or it was sent.
    seen: f64,
    /// Where the robot was sent it to charge there and then, with no way to drive.
    charges_at: Option<f64>,
    /// A person had the robot since it was sent.
    handled: bool,
    /// The fleet heard so with the order gone.
    handled_heard: bool,
    /// The robot came to its end, where its action is.
    there: bool,
    /// The robot began that action.
    begun: bool,
}

impl Job {
    /// The node its work is done at.
    fn end(&self) -> Option<&str> {
        end_of(&self.spec)
    }
}

/// The node the work of `spec` is done at.
fn end_of(spec: &TaskSpec) -> Option<&str> {
    let place = spec.target.as_ref().map(TaskBinding::place);
    spec.route.last().map(String::as_str).or(place)
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "each holds of the run or not, apart from the others"
)]
struct Play {
    seed: u64,
    dice: Dice,
    now: f64,
    began: Instant,
    layouts: Layouts,

    link: RobotLink,
    run: u32,
    robot: Robot,
    robot_id: Uuid,
    /// What is on its way to the fleet and to the robot.
    up: VecDeque<(&'static str, Value, f64)>,
    down: VecDeque<(&'static str, Vec<u8>, f64)>,
    /// The most a message is on its way.
    lag: f64,
    said: Option<(Events, f64)>,
    headers: u32,
    /// The robot is off the broker until then.
    away_until: Option<f64>,
    /// It keeps what it says while away and sends it first.
    keeps: bool,
    /// One message in this many is lost; 0 loses none.
    loses: usize,
    /// The robot's list leaves out what a person asked for at its panel.
    hides_panel: bool,
    /// The robot refuses one pause, end of one or cancel in this many; 0 refuses none.
    refuses: usize,
    /// It takes its time to end a pause, and says so meanwhile.
    leaves_slowly: bool,
    /// It lets go of an order before it lists the cancel as finished.
    lists_late: bool,
    /// Its cancelOrder takes no order id, and an order may overtake a cancel on its way to it:
    /// MQTT keeps the order of one topic alone.
    unnamed_cancels: bool,
    /// When it lists each cancel it is through with as finished.
    listed_from: BTreeMap<String, f64>,
    /// The most nodes of an order it says it takes, in one message and in all.
    most_nodes: Option<usize>,
    /// What the robot lists besides what [`Robot`] does: what it refused.
    refused: Vec<Value>,
    /// The end of a pause it is at, and when it is through with it.
    leaving: Option<(Vec<u8>, f64)>,
    /// Its list changed other than by [`Robot`].
    listed_anew: bool,
    /// When the fleet last asked for its stop.
    stop_sent: f64,

    boot: Option<String>,
    state: Option<RobotStateUpdated>,
    job: Option<Job>,
    tasks: u128,
    retry_at: f64,
    held_by_traffic: bool,
    held_at: f64,
    fleet_stop: bool,
    /// Since when the fleet wants the robot stopped, hears it and is told nothing.
    stop_unsaid: Option<f64>,

    /// The robot stood in the pause of a stop, and nobody let it go yet.
    stands_stopped: bool,
    /// The stops the robot lists that were over before.
    stops_over: BTreeSet<String>,
    /// A person paused the robot at its panel, and did not end it yet.
    person_paused: bool,
    person_at: f64,
    /// The fleet was told so in a way that leaves no doubt whose pause it is.
    person_seen: bool,
    /// The last pause or end of one the fleet asked for that got to the robot.
    last_asked: Option<String>,
    /// The pause of traffic's this fleet run last heard to be over.
    hold_over: Option<String>,
    /// When the fleet last heard the robot while it was there.
    heard: f64,
    /// The robot said it connected since it last left.
    online: bool,
    /// Since when it stands with nothing to say why.
    unsaid_since: Option<f64>,
    truly_done: BTreeSet<Uuid>,
    done: BTreeSet<Uuid>,
    done_in_calm: u32,

    /// People take the robot over in this run.
    hands: bool,
    /// The mode in the last state the fleet heard, and the number of that state.
    heard_mode: Value,
    heard_number: Value,
    /// The charges the fleet asked for.
    charges: BTreeSet<Uuid>,
    /// Work the robot let go for a person, to go out again.
    again: Option<TaskSpec>,
    /// How much of that was done after all.
    done_again: usize,
}

impl Play {
    fn new(seed: u64) -> Self {
        let mut dice = Dice(seed);
        let robot_id = Uuid::from_u128(1);
        let roster = format!(
            "[fleet]\nbroker = \"x:1\"\n[[robots]]\nid = \"{robot_id}\"\n\
             serial_number = \"{SERIAL}\"\nstart = {{ x = 0.0, y = 0.0, map = \"{MAP}\" }}\n\
             maps = [{{ id = \"{MAP}\", version = \"1\" }}]\nmaximum_speed = 2.0\n\
             acceleration = 1.0\nmaximum_angular_speed = 3.0\ntransfer_s = 1.0\n\
             drain_per_metre = 0.0\ncancels_at_node = {}\nstate_interval_s = {}\n\
             start_charge = {:?}\ncharge_per_second = {:?}",
            dice.once_in(2),
            [1.0, 5.0, 30.0][dice.below(3)],
            [50.0, 94.0, 99.5][dice.below(3)],
            [0.1, 0.5][dice.below(2)],
        );
        let mut roster = Roster::parse(&roster, std::path::Path::new(".")).unwrap();
        let bytes: Arc<[u8]> = Arc::from(bundle());
        let layouts: Layouts = Arc::new(move |_: &str| Some(Arc::clone(&bytes)));
        let mut play = Self {
            seed,
            keeps: dice.once_in(2),
            loses: [0, 10, 3][dice.below(3)],
            hides_panel: dice.once_in(2),
            refuses: [0, 5, 2][dice.below(3)],
            leaves_slowly: dice.once_in(2),
            lists_late: dice.once_in(2),
            unnamed_cancels: seed.is_multiple_of(3),
            listed_from: BTreeMap::new(),
            most_nodes: [None, Some(3), Some(4)][dice.below(3)],
            refused: Vec::new(),
            leaving: None,
            listed_anew: false,
            stop_sent: 0.0,
            dice,
            now: 0.0,
            began: Instant::now(),
            link: RobotLink::new(robot_id, SERIAL, Arc::clone(&layouts)),
            layouts,
            run: 1,
            robot: Robot::new(roster.robots.remove(0)),
            robot_id,
            up: VecDeque::new(),
            down: VecDeque::new(),
            lag: 0.0,
            said: None,
            headers: 0,
            away_until: None,
            boot: None,
            state: None,
            job: None,
            tasks: 100,
            retry_at: 0.0,
            held_by_traffic: false,
            held_at: 0.0,
            fleet_stop: false,
            stop_unsaid: None,
            stands_stopped: false,
            stops_over: BTreeSet::new(),
            person_paused: false,
            person_at: 0.0,
            person_seen: false,
            last_asked: None,
            hold_over: None,
            heard: 0.0,
            online: false,
            unsaid_since: None,
            truly_done: BTreeSet::new(),
            done: BTreeSet::new(),
            done_in_calm: 0,
            hands: seed % 2 == 1,
            heard_mode: Value::Null,
            heard_number: Value::Null,
            charges: BTreeSet::new(),
            again: None,
            done_again: 0,
        };
        play.lag = [0.0, 0.3, 0.8][play.dice.below(3)];
        play.come_online();
        play
    }

    #[track_caller]
    fn fail(&self, rule: &str) -> ! {
        let job = self.job.as_ref().map(|job| {
            let spec = &job.spec;
            (
                &spec.route,
                &spec.task_type,
                spec.attempt,
                job.released,
                job.called_off,
            )
        });
        panic!(
            "seed {} at {:.1} s: {rule}\njob: {job:?}\nrobot: {:#?}\nfleet's state: {:#?}",
            self.seed,
            self.now,
            self.robot.events(),
            self.state,
        );
    }

    fn at(&self) -> Now {
        let since = Duration::from_secs_f64(self.now);
        Now {
            at: self.began + since,
            wall_ms: 1_766_577_600_000 + i64::try_from(since.as_millis()).unwrap(),
        }
    }

    fn calm(&self) -> bool {
        self.now >= CHAOS_S
    }

    fn run(mut self) -> Self {
        while self.now < CHAOS_S + CALM_S {
            self.now += STEP;
            if self.calm() {
                self.loses = 0;
                self.refuses = 0;
            } else {
                self.go_wrong();
            }
            self.people();
            if self.leaving.as_ref().is_some_and(|(_, at)| self.now >= *at) {
                self.leave();
            }
            self.robot.tick(STEP);
            self.watch_the_robot();
            self.speak();
            self.carry();
            let out = self.link.tick(self.at());
            self.take(out);
            self.fleet();
        }
        if self.done_in_calm == 0 {
            self.fail("no work was done once all was well again");
        }
        self
    }

    // --- what goes wrong ---------------------------------------------------------

    fn go_wrong(&mut self) {
        if self.dice.once_in(300) {
            self.restart();
        }
        if self.dice.once_in(300) {
            self.drop_link();
            let will = self.connection("CONNECTION_BROKEN");
            self.up.push_back(("connection", will, self.now));
        }
        if self.dice.once_in(400) && !self.fleet_stop {
            self.fleet_stop = true;
            if let Some(job) = &mut self.job {
                job.called_off = true;
            }
            self.stop_sent = self.now;
            self.interrupt(&Interrupt::EmergencyStop);
        }
        if self.hands && self.robot.runs_orders() && self.dice.once_in(300) {
            self.take_over();
        }
        // A person ends traffic's pause at the panel.
        let by_traffic = self.last_asked.as_ref().and_then(|id| why(id)) == Some("hold");
        if by_traffic
            && self.robot.runs_orders()
            && self.robot.events().paused
            && !self.person_paused
            && !self.stands_stopped
            && self.dice.once_in(100)
        {
            self.press("stopPause");
        }
        if self.dice.once_in(200) {
            self.held_by_traffic = !self.held_by_traffic;
            self.held_at = self.now;
            let ask = if self.held_by_traffic {
                Interrupt::Pause
            } else {
                Interrupt::Resume
            };
            self.interrupt(&ask);
        }
        if self.dice.once_in(300)
            && let Some(job) = &mut self.job
        {
            job.called_off = true;
            let task_id = job.spec.task_id;
            self.interrupt(&Interrupt::CancelTask { task_id });
        }
        if self.dice.once_in(300) && !self.stands_stopped && self.robot.runs_orders() {
            let events = self.robot.events();
            let mut listed = events.instant_action_states.iter();
            if !events.paused && !listed.any(|a| a.action_status == ActionStatus::Running) {
                self.person_paused = true;
                self.person_at = self.now;
                self.press("startPause");
            }
        }
    }

    /// A person turns the robot's key, into either mode for that.
    fn take_over(&mut self) {
        let modes = [OperatingMode::Manual, OperatingMode::Intervened];
        self.robot.take_over(modes[self.dice.below(2)]);
    }

    /// The person who has the robot drives it along the line, beside it or away from it, or
    /// gives it back. One left off the line is taken over once more, and put on it.
    fn work_by_hand(&mut self, soon: usize) {
        let off = self.y().abs() > OFF_LINE_M;
        if self.robot.runs_orders() {
            if off && self.dice.once_in(soon) {
                self.take_over();
            }
            return;
        }
        if self.robot.is_being_driven() {
            // Now and then one lets go of it half way.
            if !self.calm() && self.dice.once_in(500) {
                self.robot.give_back();
            }
            return;
        }
        if !self.dice.once_in(soon) {
            return;
        }
        if !off && (self.calm() || self.dice.once_in(2)) {
            self.robot.give_back();
            return;
        }
        let beside = if self.calm() { 2 } else { 4 };
        self.robot.drive_to(Place {
            x: self.dice.seconds(20),
            y: [0.0, 0.3, -0.4, 3.0][self.dice.below(beside)],
            theta: [None, Some(0.0), Some(std::f64::consts::PI)][self.dice.below(3)],
        });
    }

    /// A person presses a button of the robot's panel.
    fn press(&mut self, action: &str) {
        self.leave();
        self.headers += 1;
        let id = format!("panel{}", self.headers);
        let message = json!({
            "headerId": self.headers, "timestamp": "2026-12-24T12:00:00.000Z",
            "version": "3.0.1", "manufacturer": "Probe", "serialNumber": SERIAL,
            "actions": [{"actionType": action, "actionId": id, "blockingType": "NONE"}],
        });
        self.robot
            .on_instant_actions(message.to_string().as_bytes());
    }

    /// The fleet lets its stop and traffic's hold go in time, and only then a person at
    /// the robot ends the pause of a stop, or the one a person set.
    fn people(&mut self) {
        let soon = if self.calm() { 10 } else { 50 };
        if self.hands {
            self.work_by_hand(soon);
        }
        if self.fleet_stop && self.dice.once_in(soon) {
            self.fleet_stop = false;
        }
        let listens = self.now - self.heard < SILENT_AFTER_S;
        if self.fleet_stop && listens && self.now - self.stop_sent >= STOP_EVERY_S {
            self.stop_sent = self.now;
            self.interrupt(&Interrupt::EmergencyStop);
        }
        if self.calm() && self.held_by_traffic {
            self.held_by_traffic = false;
            self.interrupt(&Interrupt::Resume);
        }
        // A restarted fleet cannot tell a stop that is over from one that stands while the
        // robot is paused, and calls a person for it all the same.
        let called = self.state.as_ref().is_some_and(|s| {
            let mut codes = s.alarms.iter().map(|a| a.code.as_str());
            s.paused && codes.any(|code| code == STOPPED_BY_PAUSE || code == PAUSED_AT_ROBOT)
        });
        // The panel does nothing with the key turned.
        if !self.robot.runs_orders() {
            return;
        }
        // Now and then somebody does not wait for the fleet to let its stop go.
        if self.stands_stopped && !self.calm() && self.dice.once_in(300) {
            self.stands_stopped = false;
            self.person_paused = false;
            self.person_seen = false;
            self.press("stopPause");
        }
        let looks =
            self.stands_stopped || self.person_paused || called && self.robot.events().paused;
        if looks && !self.fleet_stop && self.dice.once_in(soon) {
            self.stands_stopped = false;
            self.person_paused = false;
            self.person_seen = false;
            self.press("stopPause");
        }
    }

    fn drop_link(&mut self) {
        self.up.clear();
        self.down.clear();
        let most = if self.dice.once_in(4) { 20 } else { 5 };
        self.away_until = Some(self.now + 0.3 + self.dice.seconds(most));
    }

    fn restart(&mut self) {
        self.drop_link();
        self.link = RobotLink::new(self.robot_id, SERIAL, Arc::clone(&self.layouts));
        self.run += 1;
        self.boot = None;
        self.state = None;
        // The next run takes a pause it finds for a person's.
        self.hold_over = self.last_asked.clone();
        self.heard = f64::NEG_INFINITY;
        self.online = false;
        self.person_seen &= !self.hold_in_doubt();
        if let Some(job) = &mut self.job {
            job.receipt = None;
            job.restored = true;
            if job.called_off && job.why == Why::Known {
                job.why = Why::ReadBack;
            }
            job.seen = self.now;
        }
    }

    // --- the robot ---------------------------------------------------------------

    fn header(&mut self) -> Header {
        self.headers += 1;
        Header {
            header_id: self.headers,
            timestamp: "2026-12-24T12:00:00.000Z".to_owned(),
            version: "3.0.1".to_owned(),
            manufacturer: "Probe".to_owned(),
            serial_number: SERIAL.to_owned(),
        }
    }

    fn connection(&mut self, state: &str) -> Value {
        let mut message = serde_json::to_value(self.header()).unwrap();
        message["connectionState"] = json!(state);
        message
    }

    /// When a message sent now arrives: none overtakes one before it.
    fn arrives(&mut self, before: Option<f64>) -> f64 {
        let lag = self.lag * f64::from(u32::try_from(self.dice.below(10)).unwrap()) / 10.0;
        (self.now + lag).max(before.unwrap_or(0.0))
    }

    fn send_up(&mut self, topic: &'static str, message: Value) {
        let at = self.arrives(self.up.back().map(|(.., at)| *at));
        self.up.push_back((topic, message, at));
    }

    fn send_down(&mut self, topic: &'static str, payload: Vec<u8>) {
        if !self.unnamed_cancels {
            let at = self.arrives(self.down.back().map(|(.., at)| *at));
            self.down.push_back((topic, payload, at));
            return;
        }
        let mut before = self.down.iter().rev();
        let before = before.find(|(on, ..)| topic != "order" || *on == topic);
        let before = before.map(|(.., at)| *at);
        let at = self.arrives(before);
        let place = self.down.partition_point(|(.., other)| *other <= at);
        self.down.insert(place, (topic, payload, at));
    }

    fn come_online(&mut self) {
        self.away_until = None;
        let online = self.connection("ONLINE");
        self.send_up("connection", online);
        self.say_facts();
        self.say_state();
    }

    fn say_facts(&mut self) {
        let header = self.header();
        let mut sheet = factsheet(&header, self.robot.config());
        if self.unnamed_cancels {
            let actions = &mut sheet["protocolFeatures"]["mobileRobotActions"];
            let actions = actions.as_array_mut().unwrap().iter_mut();
            for action in actions.filter(|a| a["actionType"] == json!("cancelOrder")) {
                action["actionParameters"] = json!([]);
            }
        }
        if let Some(most) = self.most_nodes {
            let limits = &mut sheet["protocolLimits"]["maximumArrayLengths"];
            limits["order.nodes"] = json!(most);
            limits["state.nodeStates"] = json!(most);
        }
        self.send_up("factsheet", sheet);
    }

    fn say_state(&mut self) {
        let events = self.robot.events();
        let header = self.header();
        let mut state = serde_json::to_value(self.robot.state(header, events.clone())).unwrap();
        let listed = state["instantActionStates"].as_array_mut().unwrap();
        if self.hides_panel {
            let panel = |a: &Value| a["actionId"].as_str().unwrap().starts_with("panel");
            listed.retain(|a| !panel(a));
        }
        if self.lists_late {
            let through = |a: &&mut Value| {
                a["actionType"] == json!("cancelOrder") && a["actionStatus"] == json!("FINISHED")
            };
            for a in listed.iter_mut().filter(through) {
                let id = a["actionId"].as_str().unwrap().to_owned();
                let from = self.listed_from.entry(id);
                if self.now < *from.or_insert_with(|| self.now + 0.2 + self.dice.seconds(2)) {
                    a["actionStatus"] = json!("RUNNING");
                }
            }
        }
        listed.extend(self.refused.iter().cloned());
        if let Some((payload, _)) = &self.leaving {
            listed.push(listed_as(payload, "RUNNING"));
        }
        self.send_up("state", state);
        self.said = Some((events, self.now));
    }

    fn speak(&mut self) {
        if let Some(until) = self.away_until {
            if self.now >= until {
                self.come_online();
            } else if self.keeps
                && self
                    .said
                    .as_ref()
                    .is_none_or(|(e, _)| *e != self.robot.events())
            {
                self.say_state();
            }
            return;
        }
        if self.robot.take_factsheet_wanted() {
            self.say_facts();
        }
        let since = self.said.as_ref().map_or(0.0, |(_, at)| *at);
        let mut listed = self.listed_from.values();
        self.listed_anew |= listed.any(|from| since < *from && *from <= self.now);
        let wanted = self.robot.take_state_wanted() | std::mem::take(&mut self.listed_anew);
        let interval = self.robot.config().state_interval_s;
        let (events, at) = self.said.as_ref().expect("said since it came online");
        if wanted || *events != self.robot.events() || self.now - at >= interval {
            self.say_state();
        }
    }

    /// What the robot really did, whatever anybody was told.
    fn watch_the_robot(&mut self) {
        let events = self.robot.events();
        let stops = events
            .instant_action_states
            .iter()
            .filter(|a| a.action_status != ActionStatus::Failed)
            .map(|a| &a.action_id)
            .filter(|id| id.split('.').nth(1) == Some("stop"));
        if events.paused {
            self.stands_stopped |= stops.clone().any(|id| !self.stops_over.contains(id));
        } else if self.stands_stopped {
            self.fail("the robot left the pause of a stop and nobody let it go");
        } else {
            let running = |a: &&ActionState| {
                a.action_type == "startPause" && a.action_status == ActionStatus::Running
            };
            let mut listed = events.instant_action_states.iter();
            if listed.find(running).is_none() {
                self.stops_over = stops.cloned().collect();
            }
        }
        if !events.paused {
            if self.person_seen {
                self.fail("the robot left the pause a person set and nobody let it go");
            }
            // An end of traffic's pause crossed it on its way.
            let mut listed = events.instant_action_states.iter();
            self.person_paused &= listed.any(|a| a.action_status == ActionStatus::Running);
        }
        let (by_hand, x) = (!self.robot.runs_orders(), self.x());
        let Some(job) = &mut self.job else { return };
        if by_hand {
            job.handled = true;
            job.charges_at = None;
        }
        let task = job.spec.task_id;
        let attempt = format!("{task}.{}.", job.spec.attempt);
        if !events.order_id.starts_with(&attempt) {
            return;
        }
        let lead = u32::from(events.order_id.rsplit('.').next() == Some("in"));
        let furthest = events.node_states.iter().filter(|n| n.released);
        if furthest
            .map(|n| (n.sequence_id / 2).saturating_sub(lead))
            .max()
            .is_some_and(|until| until > job.released)
        {
            self.fail("the robot may drive farther than the fleet released");
        }
        if let Some(from) = job.charges_at
            && (x - from).abs() > TO_CHARGE_M
        {
            self.fail("the robot left the charger it was to charge at");
        }
        let begun = |a: &ActionState| {
            !matches!(
                a.action_status,
                ActionStatus::Waiting | ActionStatus::Failed
            )
        };
        let begun = events.action_states.iter().any(begun);
        let ended =
            events.node_states.is_empty() && Some(events.last_node_id.as_str()) == job.end();
        job.begun |= begun;
        job.there |= ended;
        let mut actions = events.action_states.iter().map(|a| a.action_status);
        let finished = if job.spec.task_type == "charge" {
            // Begun is not done: the battery is full, or was as it was asked.
            let over = |s| matches!(s, ActionStatus::Finished | ActionStatus::Failed);
            !events.charging && self.battery() >= FULL && actions.all(over)
        } else {
            actions.all(|s| s == ActionStatus::Finished)
        };
        if finished && ended {
            self.truly_done.insert(task);
        }
    }

    /// What the robot says of itself at any moment, sent or not.
    fn itself(&self) -> Value {
        let header = Header {
            header_id: 0,
            timestamp: String::new(),
            version: String::new(),
            manufacturer: String::new(),
            serial_number: String::new(),
        };
        serde_json::to_value(self.robot.state(header, self.robot.events())).unwrap()
    }

    fn x(&self) -> f64 {
        self.itself()["mobileRobotPosition"]["x"].as_f64().unwrap()
    }

    fn y(&self) -> f64 {
        self.itself()["mobileRobotPosition"]["y"].as_f64().unwrap()
    }

    /// Percent.
    fn battery(&self) -> f64 {
        let charge = &self.itself()["powerSupply"]["stateOfCharge"];
        charge.as_f64().unwrap()
    }

    /// Whether the robot charges for `task`.
    fn charges_for(&self, task: Uuid) -> bool {
        let events = self.robot.events();
        events.charging && events.order_id.starts_with(&task.to_string())
    }

    /// An order of the fleet's gets to the robot.
    fn on_order(&mut self, payload: &[u8]) {
        let message: Value = serde_json::from_slice(payload).unwrap();
        let sent = message["nodes"].as_array().unwrap().len();
        let before = self.robot.events();
        if before.charging && message["orderId"] != json!(before.order_id) {
            self.fail("the robot is sent new work while it charges");
        }
        self.robot.on_order(payload);
        let held = self.robot.events().node_states.len();
        if self.most_nodes.is_some_and(|most| sent.max(held) > most) {
            self.fail("the robot is sent more nodes than it takes");
        }
    }

    /// Whether the last the robot was asked for is a pause of traffic's this fleet run
    /// has not heard to be over: while it stands paused, that is why, as far as the
    /// standard can say.
    fn hold_in_doubt(&self) -> bool {
        let last = self.last_asked.as_ref();
        last.is_some_and(|id| why(id) == Some("hold")) && self.last_asked != self.hold_over
    }

    /// The robot is through with the end of a pause it was at.
    fn leave(&mut self) {
        if let Some((payload, _)) = self.leaving.take() {
            self.take_pause(&payload);
        }
    }

    /// The robot does the pause, or the end of one, or refuses it.
    fn take_pause(&mut self, payload: &[u8]) {
        if self.refuses > 0 && self.dice.once_in(self.refuses) {
            self.refused.push(listed_as(payload, "FAILED"));
        } else {
            // With its key turned the robot does neither.
            let pauses = !matches!(
                action_of(payload).1.as_str(),
                "cancelOrder" | "stopCharging"
            );
            if pauses && self.robot.runs_orders() {
                self.last_asked = Some(action_of(payload).0);
            }
            self.robot.on_instant_actions(payload);
        }
        self.listed_anew = true;
    }

    /// An instant action of the fleet's gets to the robot.
    fn on_instant(&mut self, payload: &[u8]) {
        let (id, kind) = action_of(payload);
        if self.refused.iter().any(|a| a["actionId"] == json!(id)) {
            return;
        }
        match kind.as_str() {
            "startPause" | "stopPause" | "cancelOrder" | "stopCharging" => {}
            other => {
                if other == "clearInstantActions" {
                    self.refused.clear();
                }
                self.robot.on_instant_actions(payload);
                return;
            }
        }
        let events = self.robot.events();
        if kind == "cancelOrder" && self.unnamed_cancels {
            let message: Value = serde_json::from_slice(payload).unwrap();
            // Left out where there is none.
            if !message["actions"][0]["actionParameters"].is_null() {
                self.fail("a cancel names an order to a robot that does not take that");
            }
            let over = |a: &ActionState| {
                matches!(
                    a.action_status,
                    ActionStatus::Finished | ActionStatus::Failed
                )
            };
            let on_order = !events.node_states.is_empty() || !events.action_states.iter().all(over);
            if on_order && !id.starts_with(&format!("{}.", events.order_id)) {
                self.fail("a cancel of one order ends another");
            }
        }
        let mut listed = events.instant_action_states.iter();
        let at_it = self.leaving.as_ref();
        if listed.any(|a| a.action_id == id) || at_it.is_some_and(|(p, _)| action_of(p).0 == id) {
            return;
        }
        if kind == "stopCharging" {
            if events.charging && !id.starts_with(&format!("{}.", events.order_id)) {
                self.fail("the end of one charge ends another");
            }
            self.take_pause(payload);
            return;
        }
        if kind == "cancelOrder" {
            if let Some(job) = &mut self.job {
                job.cancel_there |= id.starts_with(&job.spec.task_id.to_string());
            }
            self.take_pause(payload);
            return;
        }
        self.leave();
        if kind == "stopPause" {
            if self.held_by_traffic && self.now - self.held_at > 2.0 * self.lag + STEP {
                self.fail("the fleet ends the pause traffic wants");
            }
            if self.person_paused && !self.hold_in_doubt() {
                // One that crossed the person's on its way could not know.
                if self.now - self.person_at > 2.0 * self.lag + STEP {
                    self.fail("the fleet ends a pause it has no part in");
                }
            }
            if self.leaves_slowly {
                self.leaving = Some((payload.to_vec(), self.now + 0.2 + self.dice.seconds(4)));
                self.listed_anew = true;
                return;
            }
        }
        self.take_pause(payload);
    }

    /// Notes what a report about to be heard tells of the pause a person set.
    fn note_heard(&mut self, message: &Value) {
        let paused = message["paused"] == json!(true);
        let lists_ended = |id: &String| {
            let mut states = message["instantActionStates"].as_array().unwrap().iter();
            states.any(|a| a["actionId"] == json!(id) && a["actionStatus"] == json!("FINISHED"))
        };
        if !paused && self.last_asked.as_ref().is_some_and(lists_ended) {
            self.hold_over = self.last_asked.clone();
        }
        let on_its_way =
            self.leaving.is_some() || self.down.iter().any(|(topic, ..)| *topic != "order");
        // Sent before the pause was, it says nothing of it.
        let stands = self.person_paused && self.robot.events().paused;
        if stands && paused && !on_its_way && !self.hold_in_doubt() {
            self.person_seen = true;
        }
    }

    // --- the way between ---------------------------------------------------------

    fn carry(&mut self) {
        if self.away_until.is_some() {
            // The will goes out though the robot is gone.
            let will = self
                .up
                .iter()
                .position(|(topic, ..)| *topic == "connection");
            if let Some((topic, message, _)) = will.and_then(|i| self.up.remove(i)) {
                self.hear(topic, &message);
            }
            self.down.clear();
            return;
        }
        let due = self
            .up
            .iter()
            .take_while(|(.., at)| *at <= self.now)
            .count();
        for (topic, message, _) in self.up.drain(..due).collect::<Vec<_>>() {
            // Only states travel at most once and unkept.
            let lost = topic == "state" && self.loses > 0 && self.dice.once_in(self.loses);
            if !lost {
                self.hear(topic, &message);
            }
        }
        let due = self
            .down
            .iter()
            .take_while(|(.., at)| *at <= self.now)
            .count();
        for (topic, payload, _) in self.down.drain(..due).collect::<Vec<_>>() {
            if self.loses > 0 && self.dice.once_in(self.loses) {
                continue;
            }
            if topic == "order" {
                self.on_order(&payload);
            } else {
                self.on_instant(&payload);
            }
        }
    }

    fn hear(&mut self, topic: &str, message: &Value) {
        if topic == "connection" {
            self.online = message["connectionState"] == json!("ONLINE");
        }
        // Asked for nothing while a person has it, it may have had nothing to say for long.
        let runs = [json!("AUTOMATIC"), json!("SEMIAUTOMATIC")].contains(&self.heard_mode);
        let next = self.heard_number.as_u64().map(|number| json!(number + 1));
        let had_nothing_to_say = !runs && next.as_ref() == Some(&message["headerId"]);
        if topic == "state" {
            self.heard_mode = message["operatingMode"].clone();
            self.heard_number = message["headerId"].clone();
        }
        if topic == "state" && self.online {
            if self.now - self.heard >= SILENT_AFTER_S && !had_nothing_to_say {
                self.hold_over = self.last_asked.clone();
            }
            if self.now - self.heard >= QUIET_S {
                self.stop_unsaid = None;
            }
            self.heard = self.now;
            if let Some(job) = &mut self.job {
                let order = message["orderId"].as_str().unwrap();
                let its = format!("{}.{}.", job.spec.task_id, job.spec.attempt);
                let by_hand = message["operatingMode"] != json!("AUTOMATIC");
                let gone = message["nodeStates"] == json!([]);
                job.handled_heard |= by_hand && gone && order.starts_with(&its);
            }
            self.note_heard(message);
        }
        let out = self
            .link
            .hear(topic, message.to_string().as_bytes(), self.at());
        self.take(out);
    }

    fn interrupt(&mut self, interrupt: &Interrupt) -> bool {
        let (ack, out) = self.link.interrupt(interrupt, self.at());
        self.take(out);
        ack.is_accepted()
    }

    // --- the fleet ---------------------------------------------------------------

    fn take(&mut self, out: Vec<Out>) {
        for out in out {
            match out {
                Out::Order(payload) => self.send_down("order", payload),
                Out::Instant(payload) => self.send_down("instantActions", payload),
                Out::Announce(announce) => {
                    self.boot = Some(announce.boot_id.clone());
                    self.init();
                }
                Out::State(state) => {
                    self.state = Some(*state);
                    self.read_state();
                }
                Out::Event(RobotTaskEvent::TaskFailed {
                    task_id,
                    error,
                    attempt,
                    ..
                }) => {
                    let its =
                        |job: &Job| job.spec.task_id == task_id && job.spec.attempt == attempt;
                    if self.job.as_ref().is_some_and(its) {
                        self.end_failed(&error);
                    }
                }
                Out::Event(_) => {}
            }
        }
    }

    fn init(&mut self) {
        let init = InitRobot {
            robot_id: self.robot_id,
            boot_id: self.boot.clone().unwrap(),
            fleet_epoch: format!("run-{}", self.run),
            reclaim: Vec::new(),
            layout_current: Some(BundleNotice {
                kind: "layout".into(),
                map: MAP.into(),
                hash: HASH.into(),
                size: 1,
                url: String::new(),
            }),
            layout_next: None,
            emergency_stop: self.fleet_stop,
            paused: self.held_by_traffic,
            fleet_clock_ms: 0,
            not_ready: Vec::new(),
            layout_generation: 1,
            robot_settings: None,
            robot_settings_generation: 0,
            robot_settings_hash: String::new(),
        };
        let out = self.link.init(&init, self.at());
        self.take(out);
    }

    fn end_failed(&mut self, error: &str) {
        let job = self.job.take().unwrap();
        if job.spec.task_type == "charge" && self.charges_for(job.spec.task_id) {
            self.job = Some(job);
            self.fail(&format!("the charge is told as over ({error}) and goes on"));
        }
        // How a charge ends.
        let charged = job.spec.task_type == "charge" && error == CANCELLED;
        self.done_in_calm += u32::from(charged && self.calm());
        let done = self.truly_done.contains(&job.spec.task_id);
        if error == TAKEN_OVER {
            self.goes_again(job);
            return;
        }
        // Where its action is, nobody can tell how far the robot got with that, nor why an
        // order is gone when no person was heard of.
        let unheard = job.handled && !job.handled_heard;
        let by_hand = unheard || job.handled && job.there;
        // An order with its action ahead, or of which the robot was told only a part, cannot
        // be told more after a restart: it is wanted back, with nothing of its work done.
        let route_lost = job.restored && !done && error == ROUTE_UNKNOWN;
        // Nor can a restarted fleet always tell that a stop is over: it ends the work.
        let taken_for_stopped = job.restored && error == EMERGENCY_STOP;
        // A run before gave it up, and this one finds it cut short. Told as anything but
        // cancelled, the fleet fails work it only wanted back.
        let cut_short = job.restored && job.cancel_there && !done && error == CANCELLED;
        let excused = route_lost || taken_for_stopped || cut_short || by_hand;
        // Every order it lets go of here it was told to: the fleet takes only that for its
        // own doing.
        let cancel = format!("{}.{}.", job.spec.task_id, job.spec.attempt);
        let events = self.robot.events();
        let mut listed = events.instant_action_states.iter();
        let told_to =
            listed.any(|a| a.action_type == "cancelOrder" && a.action_id.starts_with(&cancel));
        if told_to && error == PATH_DROPPED && !unheard {
            self.job = Some(job);
            self.fail("an order the fleet called off is told as let go by the robot");
        }
        if told_to && error == CANCELLED && job.why == Why::Forgotten {
            self.job = Some(job);
            self.fail("the fleet's cancel is refused, and then told as carried out");
        }
        if !job.called_off && !excused {
            self.job = Some(job);
            self.fail(&format!(
                "the work failed for no reason ({error}); truly done: {done}"
            ));
        }
        self.retry_at = self.now + 1.0;
    }

    /// The robot is told to have let `job` go for a person. That is true, and nothing of its
    /// work was begun, so it goes out again from where the robot stands.
    fn goes_again(&mut self, job: Job) {
        let events = self.robot.events();
        let attempt = format!("{}.{}.", job.spec.task_id, job.spec.attempt);
        let holds = events.order_id.starts_with(&attempt) && !events.node_states.is_empty();
        let (handled, begun, called_off) = (job.handled, job.begun, job.called_off);
        let spec = job.spec.clone();
        self.job = Some(job);
        if !handled {
            self.fail("the robot is told as taken over, and nobody did");
        }
        if holds {
            self.fail("the robot is told to have let its order go, and has it");
        }
        if begun {
            self.fail("work the robot began is told as not begun");
        }
        self.job = None;
        self.again = (!called_off).then_some(spec);
        self.retry_at = self.now + 1.0;
    }

    fn read_state(&mut self) {
        let state = self.state.as_ref().unwrap();
        if state.mode.is_automatic() != (self.heard_mode == json!("AUTOMATIC")) {
            self.fail(&format!("the robot said {}", self.heard_mode));
        }
        for task in &state.completed_tasks {
            // A full battery needs no more charging, wherever a person drove the robot.
            let full = self.charges.contains(task) && self.battery() >= FULL;
            if !self.truly_done.contains(task) && !full {
                self.fail(&format!("{task} is told as done and is not"));
            }
        }
        let Some(job) = &mut self.job else { return };
        let task = job.spec.task_id;
        if state.completed_tasks.contains(&task) {
            self.done.insert(task);
            self.done_again += usize::from(job.spec.attempt > 1);
            self.job = None;
            self.done_in_calm += u32::from(self.calm());
        } else if state.executing_task == Some(task) {
            job.seen = self.now;
            job.receipt = None;
        }
    }

    /// A robot nobody wants to stand is not left standing with nothing to say why.
    fn watch_for_silence(&mut self) {
        let hears = self.online && self.now - self.heard < SILENT_AFTER_S;
        let told = self.state.as_ref().is_some_and(|s| {
            let mut codes = s.alarms.iter().map(|a| a.code.as_str());
            codes.any(|code| code == STOPPED_BY_PAUSE || code == STOP_NOT_TAKEN)
        });
        if !self.fleet_stop || told || !hears {
            self.stop_unsaid = None;
        } else if self.now - *self.stop_unsaid.get_or_insert(self.now) > STOP_SAID_WITHIN_S
            && self.now <= self.heard
        {
            self.fail("the fleet wants the robot stopped and is not told how that stands");
        }
        let unsaid = self
            .state
            .as_ref()
            .is_some_and(|s| s.paused && !s.alarms.iter().any(|a| a.blocks_work == Some(true)));
        let wanted = self.held_by_traffic
            || self.fleet_stop
            || self.away_until.is_some()
            || !self.robot.runs_orders();
        if !unsaid || wanted || !self.robot.events().paused {
            self.unsaid_since = None;
        } else if self.now - *self.unsaid_since.get_or_insert(self.now) > SAID_WITHIN_S {
            self.fail("the robot stands and nothing says why");
        }
    }

    fn fleet(&mut self) {
        self.watch_for_silence();
        let read_back = self.job.as_ref().filter(|job| job.why == Why::ReadBack);
        if let Some(task_id) = read_back.map(|job| job.spec.task_id)
            && self.state.is_some()
        {
            let taken = self.interrupt(&Interrupt::CancelTask { task_id });
            if let Some(job) = &mut self.job {
                job.why = if taken { Why::Known } else { Why::Forgotten };
            }
        }
        let stray = self.state.as_ref().and_then(|s| s.executing_task);
        let stray = stray.filter(|task| self.job.as_ref().is_none_or(|j| j.spec.task_id != *task));
        if let Some(task_id) = stray
            && self.now >= self.retry_at
        {
            // Work the fleet let go of, that the robot has after all.
            self.retry_at = self.now + 1.0;
            self.interrupt(&Interrupt::CancelTask { task_id });
        }
        if self.away_until.is_some()
            && let Some(job) = &mut self.job
        {
            job.seen = self.now;
        }
        if self.job.is_none() {
            self.give_work();
            return;
        }
        let answer = {
            let job = self.job.as_mut().unwrap();
            job.receipt.as_mut().and_then(DispatchReceipt::try_take)
        };
        match answer {
            Some(Ok(AdapterAck::Accepted)) => {
                let job = self.job.as_mut().unwrap();
                job.receipt = None;
                job.seen = self.now;
            }
            Some(_) => {
                let job = self.job.take().unwrap();
                self.again = (self.hands && !job.called_off).then_some(job.spec);
                self.retry_at = self.now + 1.0;
                return;
            }
            None => {}
        }
        let more = self.dice.once_in(10);
        let charged = self.dice.once_in(60);
        let job = self.job.as_mut().unwrap();
        // The fleet ends a charge; the robot is told so until it has.
        if job.spec.task_type == "charge" && job.receipt.is_none() && (charged || job.called_off) {
            let anew = !job.called_off;
            job.called_off = true;
            let task_id = job.spec.task_id;
            if anew || self.now >= self.retry_at {
                self.retry_at = self.now + 1.0;
                self.interrupt(&Interrupt::CancelTask { task_id });
            }
            if self.job.is_none() {
                return;
            }
        }
        let job = self.job.as_mut().unwrap();
        let last = u32::try_from(job.spec.route.len().saturating_sub(1)).unwrap();
        if more && job.receipt.is_none() && job.released < last {
            job.released += 1;
            job.revision += 1;
        }
        if self.now - job.seen > LOST_AFTER_S && self.away_until.is_none() {
            // Nothing is said of it: allowed only of work called off or never taken.
            let excused = job.called_off || job.receipt.is_some() || job.restored;
            // Let go short of its end, whoever wanted that: the fleet has to be told.
            let events = self.robot.events();
            let attempt = format!("{}.{}.", job.spec.task_id, job.spec.attempt);
            let let_go = events.order_id.starts_with(&attempt)
                && events.node_states.is_empty()
                && !events.driving
                && !job.spec.route.is_empty()
                && !job.there;
            if let_go || !excused || self.truly_done.contains(&job.spec.task_id) && !job.called_off
            {
                self.fail("the robot's work is never told of again");
            }
            let again = self.hands && !job.called_off;
            self.again = again.then(|| job.spec.clone());
            self.job = None;
            return;
        }
        // The fleet tells a release again until the robot says it holds it.
        let held = self.state.as_ref().and_then(|s| s.release);
        let released = job.released;
        if job.receipt.is_none() && held.is_none_or(|held| held.until < released) {
            let release = Interrupt::Release {
                task_id: job.spec.task_id,
                attempt: job.spec.attempt,
                revision: job.revision,
                released_until: released,
                released_beyond_mm: 0,
                route_hash: route_hash(job.spec.layout.as_ref(), false, false, &job.spec.route),
            };
            self.interrupt(&release);
        }
    }

    fn new_work(&mut self) -> TaskSpec {
        self.tasks += 1;
        let laden = !self.robot.events().loads.is_empty();
        let kind = match (self.dice.once_in(2), laden) {
            _ if self.dice.once_in(6) => "charge",
            (true, _) => "navigate",
            (false, true) => "drop",
            (false, false) => "pick",
        };
        let mut spec = TaskSpec::new(Uuid::from_u128(self.tasks), kind);
        spec.attempt = 1;
        spec
    }

    fn give_work(&mut self) {
        let ready = self.state.as_ref().is_some_and(|s| {
            !s.paused
                && s.mode.is_automatic()
                && s.y.abs() <= OFF_LINE_M
                && s.executing_task.is_none()
                && s.localized
                && !s.alarms.iter().any(|a| a.blocks_work == Some(true))
        });
        let free = !self.held_by_traffic && !self.fleet_stop && self.away_until.is_none();
        if !ready || !free || self.now < self.retry_at {
            return;
        }
        // From where the fleet believes the robot to be.
        let x = self.state.as_ref().unwrap().x;
        let near = |i: &usize| {
            let at = 5.0 * f64::from(u32::try_from(*i).unwrap());
            #[expect(
                clippy::cast_possible_truncation,
                reason = "millimetres of a 20 m line"
            )]
            let mm = ((at - x).abs() * 1000.0) as i64;
            mm
        };
        let from = (0..LINE.len()).min_by_key(near).unwrap();
        // Work a person took the robot from goes out again, to the same end.
        let again = self.again.take();
        let node = |id: &str| LINE.iter().position(|n| *n == id);
        let to = match &again {
            Some(spec) => end_of(spec).and_then(node).unwrap(),
            None => self.dice.below(LINE.len()),
        };
        let mut route: Vec<String> = Vec::new();
        let mut i = from;
        route.push(LINE[i].to_owned());
        while i != to {
            i = if to > i { i + 1 } else { i - 1 };
            route.push(LINE[i].to_owned());
        }
        let mut spec = if let Some(before) = again {
            let mut spec = TaskSpec::new(before.task_id, &before.task_type);
            spec.attempt = before.attempt + 1;
            spec
        } else {
            self.new_work()
        };
        let kind = spec.task_type.clone();
        if kind == "charge" {
            self.charges.insert(spec.task_id);
        }
        // As the fleet asks for one at a charger it commands: the drive there was other work.
        let stands = (5.0 * f64::from(u32::try_from(from).unwrap()) - x).abs() <= ON_NODE_M;
        let in_place =
            kind == "charge" && stands && self.dice.once_in(2) && (spec.attempt == 1 || to == from);
        if in_place {
            route.clear();
            spec.target = Some(TaskBinding::node(LINE[from]));
        } else if kind != "navigate" {
            spec.equipment = Some(EquipmentStep {
                equipment_id: "EQ-1".into(),
                port: "P-1".into(),
                contact_node: LINE[to].into(),
                level: None,
                contact_offset: None,
                dock_tolerance: None,
                direction: None,
                protocol: None,
                comm_id: None,
                retries: 0,
                slot: None,
                midway: false,
                already_docked: false,
            });
        }
        spec.route = route;
        spec.layout = Some(LayoutRef {
            map: MAP.into(),
            hash: HASH.into(),
        });
        let released = u32::try_from(self.dice.below(spec.route.len().max(1))).unwrap();
        spec.released_until = (!in_place).then_some(released);
        let (receipt, out) = self.link.dispatch(&spec, self.at());
        self.job = Some(Job {
            spec,
            released,
            revision: 0,
            receipt: Some(receipt),
            called_off: false,
            why: Why::Known,
            restored: false,
            cancel_there: false,
            seen: self.now,
            charges_at: in_place.then(|| self.x()),
            handled: false,
            handled_heard: false,
            there: false,
            begun: false,
        });
        self.take(out);
    }
}

fn play(seeds: std::ops::Range<u64>) {
    let workers = std::thread::available_parallelism().map_or(1, std::num::NonZero::get) as u64;
    let (done, again) = std::thread::scope(|scope| {
        let running: Vec<_> = (0..workers)
            .map(|worker| {
                let mine = seeds.clone().filter(move |seed| seed % workers == worker);
                scope.spawn(move || {
                    let runs = mine.map(|seed| Play::new(seed).run());
                    runs.fold((0, 0), |(done, again), run| {
                        (done + run.done.len(), again + run.done_again)
                    })
                })
            })
            .collect();
        let parts = running.into_iter();
        let parts = parts.map(|part| part.join().expect("a rule broke"));
        parts.fold((0, 0), |sum, part| (sum.0 + part.0, sum.1 + part.1))
    });
    assert!(done > 0);
    assert!(again > 0, "no work a person took a robot from was done");
}

#[test]
fn whatever_the_link_does_the_fleet_and_the_robot_agree_on_the_work() {
    play(0..300);
}

#[test]
#[ignore = "minutes on every core, for a change of the adapter"]
fn whatever_the_link_does_over_many_more_runs() {
    play(1_000..21_000);
}
