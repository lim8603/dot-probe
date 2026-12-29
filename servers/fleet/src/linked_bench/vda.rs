//! A VDA 5050 robot on the bench: the virtual robot, the fleet's own side of the
//! protocol, and a port in place of the broker seat between them.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use probe_fleet_interface::handover::{InitRobot, RobotAnnounce, SyncRobot};
use probe_fleet_interface::{
    AdapterAck, AdapterError, Capabilities, DispatchReceipt, FleetInterfacePort, Interrupt,
    PoseGiven, PoseReceipt, ReleaseAnswer, ReleaseReceipt, RobotStateUpdated, RobotTaskEvent,
    TaskSpec, capability,
};
use probe_fleet_interface_vda5050::link::{Now, Out, RobotLink};
use probe_vda_robot::catalogue::factsheet;
use probe_vda_robot::message::{Events, Header, OperatingMode, State, timestamp};
use probe_vda_robot::robot::Robot;
use probe_vda_robot::roster::{Place, Roster};
use serde_json::{Value, json};
use uuid::Uuid;

use super::wire::{BY_HAND, BenchRobot, STEP, Strays, Wire, Word, step_by_hand};
use super::{Log, MAP};
use crate::bundle_shelf::BundleShelf;
use crate::clock;
use crate::node_pairs::Footprint;
use crate::runtime::RobotDeclaration;

/// How often the fleet's side looks for what is due, as its broker seat does.
const LINK_TICK: Duration = Duration::from_millis(200);

/// How long after its last word the broker takes a robot for gone: its keep-alive of 5 s,
/// and half as long again.
const GONE_AFTER: Duration = Duration::from_millis(7_500);

/// How fast it charges, % a second. A charge takes two minutes: longer than a robot stands
/// before the fleet wonders why, and no longer than a run has patience for.
const CHARGES: f64 = 0.5;

/// What a scene sets of its robot.
pub(super) struct VdaSpec {
    pub(super) id: Uuid,
    pub(super) serial: &'static str,
    /// Where it stands at the start, m.
    pub(super) at: (f64, f64),
    /// Which way it faces then, rad.
    pub(super) faces: f64,
    /// How long a message takes, either way.
    pub(super) lag: Duration,
    /// The most nodes its factsheet says it takes in an order and lists in a state.
    pub(super) most_nodes: Option<usize>,
    /// Its charge at the start, %.
    pub(super) charge: f64,
    /// Told to cancel, it goes on to the next node and stops there.
    pub(super) cancels_at_node: bool,
    /// What it goes into as a person takes it over: `Manual`, which clears its order, or
    /// `Intervened`, which keeps it.
    pub(super) taken_over: OperatingMode,
    /// Its length and width as people entered them, m; `None` where they did not.
    pub(super) size: Option<(f64, f64)>,
    /// More lines of its roster entry.
    pub(super) more: &'static str,
}

impl VdaSpec {
    /// A robot at `at` with nothing particular about it.
    pub(super) fn new(serial: &'static str, at: (f64, f64)) -> Self {
        Self {
            id: Uuid::new_v4(),
            serial,
            at,
            faces: 0.0,
            lag: Duration::from_millis(100),
            most_nodes: None,
            charge: 100.0,
            cancels_at_node: false,
            taken_over: OperatingMode::Manual,
            size: Some((1.0, 0.8)),
            more: "",
        }
    }
}

/// See the module. Clones are the same robot.
#[derive(Clone)]
pub(super) struct VdaRobot {
    id: Uuid,
    serial: &'static str,
    taken_over: OperatingMode,
    size: Option<(f64, f64)>,
    body: Arc<Mutex<Body>>,
}

struct Message {
    topic: &'static str,
    payload: Vec<u8>,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "each holds of the robot or not, apart from the others"
)]
struct Body {
    robot: Robot,
    most_nodes: Option<usize>,
    wire: Wire<Message>,
    seat: Option<Seat>,
    headers: u32,
    /// The last state sent to the fleet run connected, and when.
    said: Option<(Events, Instant)>,
    /// Since when it is out of reach of any fleet, and whether the broker noticed.
    out_of_reach: Option<(Instant, bool)>,
    /// It leaves its position out of what it says.
    position_lost: bool,
    /// Where it says it is, being elsewhere (m).
    misplaced: Option<(f64, f64)>,
    /// Something is in its protective field: it does not drive, whatever it is told.
    in_field: bool,
    /// What it says does not get through, and what it is told does.
    muted: bool,
    /// The map it says it stands on, being on that of the site. It has both switched on.
    stands_on: Option<&'static str>,
    /// It goes off on its own, saying nothing of it but its place.
    strays: Option<Strays>,
    /// How far off that it is (m).
    strayed: (f64, f64),
    /// How far off that it was as it took the order it has: the floor of that order lies so
    /// far from the floor the virtual robot knows, which nothing but an order moves.
    order_lies: (f64, f64),
    /// It leaves its speed out of what it says.
    speed_unsaid: bool,
    /// It says a speed of zero, however fast it goes.
    speed_zero: bool,
    /// It leaves out whether it is paused.
    pause_unsaid: bool,
    /// How fast it moves by other means than the virtual robot's own drive, m/s.
    moved_at: f64,
    /// Where it stands until it first knows where it is (m): lost, it does not drive, and
    /// says no place of its own.
    starts_at: (f64, f64),
    /// The places it was given, by the ids they came under.
    places_given: Vec<String>,
    /// When each order and update got to it.
    orders_got: Vec<Instant>,
    /// The last state that got to a fleet.
    heard: Value,
    /// When the last of anything got there.
    heard_at: Option<Instant>,
    log: Arc<Log>,
}

/// The fleet's side of the connection, one for each fleet run.
struct Seat {
    link: RobotLink,
    ticked: Instant,
    state: Sender<RobotStateUpdated>,
    event: Sender<RobotTaskEvent>,
    announce: Sender<RobotAnnounce>,
}

impl VdaRobot {
    pub(super) fn new(spec: &VdaSpec, log: &Arc<Log>) -> Self {
        let id = spec.id;
        let (serial, (x, y), charge) = (spec.serial, spec.at, spec.charge);
        let roster = format!(
            "[fleet]\nbroker = \"none:0\"\n[[robots]]\nid = \"{id}\"\n\
             serial_number = \"{serial}\"\nstart = {{ x = {x:.3}, y = {y:.3}, theta = {:.3}, map = \"{MAP}\" }}\n\
             maps = [{{ id = \"{MAP}\", version = \"1\" }}]\n\
             maximum_speed = 2.0\nacceleration = 2.0\nmaximum_angular_speed = 3.0\n\
             start_charge = {charge:.1}\ncharge_per_second = {CHARGES}\n\
             cancels_at_node = {}\n{}\n",
            spec.faces, spec.cancels_at_node, spec.more
        );
        let mut roster = Roster::parse(&roster, std::path::Path::new(".")).expect("a roster");
        Self {
            id,
            serial,
            taken_over: spec.taken_over,
            size: spec.size,
            body: Arc::new(Mutex::new(Body {
                robot: Robot::new(roster.robots.remove(0)),
                most_nodes: spec.most_nodes,
                wire: Wire::new(spec.lag),
                seat: None,
                headers: 0,
                said: None,
                out_of_reach: None,
                position_lost: false,
                misplaced: None,
                in_field: false,
                muted: false,
                stands_on: None,
                strays: None,
                strayed: (0.0, 0.0),
                order_lies: (0.0, 0.0),
                speed_unsaid: false,
                speed_zero: false,
                pause_unsaid: false,
                moved_at: 0.0,
                starts_at: (x, y),
                places_given: Vec::new(),
                orders_got: Vec::new(),
                heard: Value::Null,
                heard_at: None,
                log: Arc::clone(log),
            })),
        }
    }

    /// What the robot would say of its work now, sent or not.
    pub(super) fn events(&self) -> Events {
        self.body().robot.events()
    }

    /// The last state a fleet got from it; null before the first.
    pub(super) fn heard(&self) -> Value {
        self.body().heard.clone()
    }

    /// How many places it was given, each counted once however often it was told.
    pub(super) fn places_given(&self) -> usize {
        self.body().places_given.len()
    }

    /// When each order and update got to it, told again or not.
    pub(super) fn orders_got(&self) -> Vec<Instant> {
        self.body().orders_got.clone()
    }

    /// Which way it faces, rad.
    pub(super) fn faces(&self) -> f64 {
        self.body().state().mobile_robot_position.theta
    }

    /// Loses its place on the map: it goes on saying all but its position.
    pub(super) fn lose_position(&self) {
        let mut body = self.body();
        body.note("no longer knows where it is");
        body.position_lost = true;
    }

    /// Says from now on that it is at `place`, or where it is.
    pub(super) fn says_it_is_at(&self, place: Option<(f64, f64)>) {
        let mut body = self.body();
        body.note(&format!("says from now on that it is at {place:?}"));
        body.misplaced = place;
    }

    /// Goes off on its own from now on, or no longer.
    pub(super) fn strays(&self, strays: Option<Strays>) {
        let mut body = self.body();
        body.note(&format!("goes off on its own: {strays:?}"));
        body.strays = strays;
    }

    /// What it says is lost from now on, with its connection standing, or no longer.
    pub(super) fn is_muted(&self, muted: bool) {
        let mut body = self.body();
        body.note(&format!("is muted: {muted}"));
        body.muted = muted;
    }

    /// Says from now on that it stands on `map`, or on that of the site.
    pub(super) fn says_it_is_on(&self, map: Option<&'static str>) {
        let mut body = self.body();
        body.note(&format!("says from now on that it stands on {map:?}"));
        body.stands_on = map;
    }

    /// Someone steps into its protective field, or out of it.
    pub(super) fn has_someone_in_its_field(&self, there: bool) {
        let mut body = self.body();
        body.note(&format!("has someone in its field: {there}"));
        body.in_field = there;
    }

    pub(super) fn leaves_out_its_speed(&self) {
        self.body().speed_unsaid = true;
    }

    pub(super) fn says_a_speed_of_zero(&self) {
        self.body().speed_zero = true;
    }

    /// Before the fleet hears it: one that said it once is taken at that.
    pub(super) fn leaves_out_its_pause(&self) {
        self.body().pause_unsaid = true;
    }

    /// A person at the robot pauses it, or ends the pause.
    pub(super) fn pause_by_hand(&self, pause: bool) {
        let mut body = self.body();
        let kind = if pause { "startPause" } else { "stopPause" };
        body.note(&format!("has a person at it: {kind}"));
        body.do_itself(kind);
    }

    /// Clears the instant actions it is through with from its list, as told to.
    pub(super) fn clears_its_list(&self) {
        self.body().do_itself("clearInstantActions");
    }

    fn body(&self) -> MutexGuard<'_, Body> {
        self.body.lock().expect("no step of the robot panicked")
    }
}

impl BenchRobot for VdaRobot {
    fn id(&self) -> Uuid {
        self.id
    }

    fn reads_empty(&self) -> bool {
        self.events().loads.is_empty()
    }

    fn declaration(&self) -> RobotDeclaration {
        RobotDeclaration {
            serial_number: self.serial.to_owned(),
            robot_id: self.id,
            capabilities: caps(&[
                capability::VDA5050,
                capability::NAVIGATION,
                capability::LOAD_HANDLING,
            ]),
            longer_side_m: self.size.map(|(length, _)| length),
            deviation: None,
            drive: crate::drive_settings::ModelDrive::default(),
            settings: crate::robot_settings::DeclaredSettings::default(),
            slots: Vec::new(),
            model_id: None,
            footprint: self.size.map(|(length_m, width_m)| Footprint {
                length_m,
                width_m,
                field_side_margin_m: 0.3,
                field_front_margin_m: 0.3,
            }),
        }
    }

    fn step(&self) {
        let mut body = self.body();
        body.run();
        if let Some(strays) = body.strays {
            let step = strays.step(body.robot.events().paused);
            body.strayed.0 += step.0;
            body.strayed.1 += step.1;
        }
        if body.seat.is_none() {
            return;
        }
        if let Some((since, noticed)) = body.out_of_reach {
            body.lose_messages();
            if !noticed && clock::since(since) >= GONE_AFTER {
                body.out_of_reach = Some((since, true));
                let mut gone = json!(body.header());
                gone["connectionState"] = json!("CONNECTION_BROKEN");
                let gone = gone.to_string().into_bytes();
                body.at_link(|link, now| ((), link.hear("connection", &gone, now)));
            }
            body.tick_link();
            return;
        }
        body.speak();
        let mut said = body.wire.take_up();
        if body.muted {
            said.clear();
        }
        for message in said {
            body.fleet_hears(&message);
        }
        for message in body.wire.take_down() {
            body.robot_hears(&message);
        }
        body.tick_link();
    }

    fn open(&self, layouts: Arc<BundleShelf>) -> Box<dyn FleetInterfacePort> {
        let (state, state_rx) = mpsc::channel();
        let (event, event_rx) = mpsc::channel();
        let (announce, announce_rx) = mpsc::channel();
        let by_hash =
            Arc::new(move |hash: &str| layouts.get(probe_world::BUNDLE_KIND_LAYOUT, hash));
        let mut body = self.body();
        let seat = body.wire.open();
        // It connects anew, and says all there is to say.
        body.said = None;
        body.seat = Some(Seat {
            link: RobotLink::new(self.id, self.serial, by_hash),
            ticked: clock::now(),
            state,
            event,
            announce,
        });
        Box::new(VdaPort {
            owner: Uuid::new_v4(),
            robot: self.id,
            body: Arc::clone(&self.body),
            seat,
            capabilities: caps(&[capability::NAVIGATION]),
            state_rx: Mutex::new(Some(state_rx)),
            event_rx: Mutex::new(Some(event_rx)),
            announce_rx: Mutex::new(Some(announce_rx)),
        })
    }

    fn close(&self) {
        let mut body = self.body();
        body.wire.close();
        body.seat = None;
    }

    fn lose_reach(&self) {
        let mut body = self.body();
        assert!(body.out_of_reach.is_none(), "it is out of reach");
        body.note("is out of reach");
        body.out_of_reach = Some((clock::now(), false));
    }

    fn is_out_of_reach(&self) -> bool {
        self.body().out_of_reach.is_some()
    }

    fn last_word(&self) -> Option<Word> {
        let body = self.body();
        let said = &body.heard["mobileRobotPosition"];
        let place = said["x"].as_f64().zip(said["y"].as_f64());
        body.heard_at.map(|at| Word { at, place })
    }

    fn regain_reach(&self) {
        let mut body = self.body();
        assert!(body.out_of_reach.is_some(), "it is in reach");
        body.note("is in reach again");
        body.lose_messages();
        body.out_of_reach = None;
        body.said = None;
    }

    /// It stands at once.
    fn is_loaded_by_people(&self) {
        let mut body = self.body();
        body.note("is loaded by people");
        body.robot.put_on_load();
    }

    fn is_driven_by_hand(&self, by_hand: bool) {
        let mut body = self.body();
        if !by_hand {
            body.note("is given back");
            body.robot.give_back();
            return;
        }
        let mode = self.taken_over;
        body.note(&format!("is taken over: {mode:?}"));
        body.robot.take_over(mode);
        let there = |now: &Events| now.operating_mode == mode && !now.driving;
        while !there(&body.robot.events()) {
            body.robot.tick(STEP.as_secs_f64());
        }
    }

    /// It is left there facing as it does now.
    fn is_driven_to(&self, place: (f64, f64)) {
        let mut body = self.body();
        assert!(!body.robot.runs_orders(), "nobody drives it");
        body.note(&format!("is driven by hand to {place:?}"));
        let (x, y) = (place.0 - body.strayed.0, place.1 - body.strayed.1);
        let theta = Some(body.state().mobile_robot_position.theta);
        body.robot.drive_to(Place { x, y, theta });
    }

    fn standing(&self) -> (f64, f64) {
        self.body().standing()
    }

    fn charge(&self) -> f64 {
        let supply = self.body().state().power_supply;
        supply.state_of_charge.expect("a charge") / 100.0
    }
}

fn caps(ids: &[&str]) -> Capabilities {
    let mut caps = Capabilities::new();
    for id in ids {
        caps.add(*id);
    }
    caps
}

impl Body {
    fn header(&mut self) -> Header {
        self.headers += 1;
        let robot = self.robot.config();
        let at = chrono::DateTime::from_timestamp_millis(clock::wall_ms()).expect("a date");
        Header {
            header_id: self.headers,
            // The clock the fleet reads: another would stand as a clock alarm.
            timestamp: timestamp(at),
            version: "3.0.1".to_owned(),
            manufacturer: robot.manufacturer.clone(),
            serial_number: robot.serial_number.clone(),
        }
    }

    /// Has the virtual robot do an instant action nobody sent it.
    fn do_itself(&mut self, kind: &str) {
        let mut asked = json!(self.header());
        let id = format!("panel-{}", asked["headerId"]);
        asked["actions"] = json!([{
            "actionType": kind, "actionId": id, "blockingType": "NONE", "actionParameters": [],
        }]);
        self.robot.on_instant_actions(asked.to_string().as_bytes());
    }

    /// Lets a step pass for the virtual robot. It knows nothing of having gone off on its
    /// own, and drives its order only from where it left it: elsewhere, it goes straight back
    /// there first.
    fn run(&mut self) {
        self.moved_at = 0.0;
        let events = self.robot.events();
        let ordered = !events.node_states.is_empty();
        let mut asked = events.instant_action_states.iter();
        let asked = asked.any(|a| !a.action_status.ended());
        let (x, y) = (
            self.strayed.0 - self.order_lies.0,
            self.strayed.1 - self.order_lies.1,
        );
        let elsewhere = x.hypot(y) > 1e-9;
        let by_hand = !self.robot.runs_orders();
        if self.in_field && !by_hand && !asked {
            return;
        }
        if by_hand || asked || !ordered || !elsewhere || self.strays.is_some() {
            self.robot.tick(STEP.as_secs_f64());
        } else if !events.paused {
            self.strayed = step_by_hand(self.strayed, self.order_lies);
            self.moved_at = BY_HAND;
        }
    }

    fn standing(&mut self) -> (f64, f64) {
        let at = self.state().mobile_robot_position;
        let (x, y) = if at.localized {
            (at.x, at.y)
        } else {
            self.starts_at
        };
        (x + self.strayed.0, y + self.strayed.1)
    }

    fn state(&mut self) -> State {
        let header = self.header();
        let events = self.robot.events();
        self.robot.state(header, events)
    }

    fn send(&mut self, topic: &'static str, message: &Value) {
        let payload = message.to_string().into_bytes();
        self.wire.send_up(Message { topic, payload });
    }

    /// Drops all that has got to either end.
    fn lose_messages(&mut self) {
        self.wire.take_up();
        self.wire.take_down();
    }

    /// The robot says what it has to, when the virtual robot's own link would.
    fn speak(&mut self) {
        let Some((last, at)) = &self.said else {
            let mut online = json!(self.header());
            online["connectionState"] = json!("ONLINE");
            self.send("connection", &online);
            self.say_facts();
            self.say_state();
            return;
        };
        let silent_s = clock::since(*at).as_secs_f64();
        let changed = *last != self.robot.events();
        if self.robot.take_factsheet_wanted() {
            self.say_facts();
        }
        let shortest = self.robot.config().minimum_state_interval_s;
        let interval = self.robot.config().state_interval_s.max(shortest);
        if silent_s >= interval
            || silent_s >= shortest && (changed || self.robot.take_state_wanted())
        {
            self.say_state();
        }
    }

    fn say_facts(&mut self) {
        let header = self.header();
        let mut sheet = factsheet(&header, self.robot.config());
        if let Some(most) = self.most_nodes {
            let limits = &mut sheet["protocolLimits"]["maximumArrayLengths"];
            limits["order.nodes"] = json!(most);
            limits["state.nodeStates"] = json!(most);
        }
        self.send("factsheet", &sheet);
    }

    fn say_state(&mut self) {
        // Whatever asked for a state, this one answers it.
        let _ = self.robot.take_state_wanted();
        let header = self.header();
        let events = self.robot.events();
        let mut state = json!(self.robot.state(header, events.clone()));
        for ahead in ["nodeStates", "edgeStates"] {
            move_places(&mut state[ahead], self.order_lies);
        }
        for (axis, off) in [("x", self.strayed.0), ("y", self.strayed.1)] {
            let at = state["mobileRobotPosition"][axis].as_f64();
            state["mobileRobotPosition"][axis] = json!(at.expect("metres") + off);
        }
        if let Some((x, y)) = self.misplaced {
            state["mobileRobotPosition"]["x"] = json!(x);
            state["mobileRobotPosition"]["y"] = json!(y);
        }
        if let Some(map) = self.stands_on {
            state["mobileRobotPosition"]["mapId"] = json!(map);
            let maps = state["maps"].as_array_mut().expect("maps");
            maps.push(json!({"mapId": map, "mapVersion": "1", "mapStatus": "ENABLED"}));
        }
        if self.in_field {
            state["safetyState"]["fieldViolation"] = json!(true);
        }
        if self.moved_at > 0.0 {
            state["driving"] = json!(true);
            state["velocity"]["vx"] = json!(self.moved_at);
        }
        if self.speed_zero {
            state["velocity"]["vx"] = json!(0.0);
        }
        if self.speed_unsaid {
            let fields = state.as_object_mut().expect("a state is an object");
            fields.remove("velocity");
        }
        if self.pause_unsaid {
            let fields = state.as_object_mut().expect("a state is an object");
            fields.remove("paused");
        }
        if self.position_lost {
            let fields = state.as_object_mut().expect("a state is an object");
            fields.remove("mobileRobotPosition");
        }
        if self.said.as_ref().is_none_or(|(last, _)| *last != events) {
            let ahead: Vec<&str> = events
                .node_states
                .iter()
                .map(|n| n.node_id.as_str())
                .collect();
            let asked: Vec<String> = events
                .instant_action_states
                .iter()
                .map(|a| format!("{} {:?}", a.action_id, a.action_status))
                .collect();
            self.note(&format!(
                "says: at {} of `{}`, ahead {ahead:?}, driving {}, paused {}, asked {asked:?}",
                events.last_node_id, events.order_id, events.driving, events.paused
            ));
        }
        self.send("state", &state);
        self.said = Some((events, clock::now()));
    }

    fn fleet_hears(&mut self, message: &Message) {
        self.heard_at = Some(clock::now());
        if message.topic == "state" {
            self.heard = serde_json::from_slice(&message.payload).expect("a state");
        }
        self.at_link(|link, now| ((), link.hear(message.topic, &message.payload, now)));
    }

    fn robot_hears(&mut self, message: &Message) {
        let mut text: Value = serde_json::from_slice(&message.payload).expect("a message");
        if message.topic == "order" {
            self.orders_got.push(clock::now());
            let nodes = text["nodes"].as_array().expect("nodes");
            let way: Vec<String> = nodes
                .iter()
                .map(|n| {
                    let ahead = if n["released"] == json!(true) {
                        ""
                    } else {
                        "?"
                    };
                    format!("{}{ahead}", n["nodeId"].as_str().unwrap_or_default())
                })
                .collect();
            self.note(&format!(
                "gets order {} update {}: {way:?}",
                text["orderId"], text["orderUpdateId"]
            ));
            let events = self.robot.events();
            if events.node_states.is_empty() && text["orderId"] != json!(events.order_id) {
                self.order_lies = self.strayed;
            }
            let (x, y) = self.order_lies;
            move_places(&mut text, (-x, -y));
            self.robot.on_order(text.to_string().as_bytes());
        } else {
            for action in text["actions"].as_array().into_iter().flatten() {
                self.note(&format!(
                    "is asked {} {}",
                    action["actionType"], action["actionId"]
                ));
                let id = action["actionId"].to_string();
                if action["actionType"] == "initializePosition" && !self.places_given.contains(&id)
                {
                    self.places_given.push(id);
                }
            }
            self.robot.on_instant_actions(&message.payload);
        }
    }

    fn tick_link(&mut self) {
        let Some(seat) = &mut self.seat else { return };
        if clock::since(seat.ticked) >= LINK_TICK {
            seat.ticked = clock::now();
            self.at_link(|link, now| ((), link.tick(now)));
        }
    }

    /// Lets `act` work on the fleet's side and passes on what comes out; `None`
    /// with no fleet run connected.
    fn at_link<T>(&mut self, act: impl FnOnce(&mut RobotLink, Now) -> (T, Vec<Out>)) -> Option<T> {
        let seat = self.seat.as_mut()?;
        let now = Now {
            at: clock::now(),
            wall_ms: clock::wall_ms(),
        };
        let (result, out) = act(&mut seat.link, now);
        for item in out {
            // A failed send is a run being let go: nobody is left to tell.
            match item {
                Out::Order(payload) => self.wire.send_down(Message {
                    topic: "order",
                    payload,
                }),
                Out::Instant(payload) => self.wire.send_down(Message {
                    topic: "instantActions",
                    payload,
                }),
                Out::State(state) => drop(seat.state.send(*state)),
                Out::Event(event) => {
                    self.log.note(&format!("the adapter reports {event:?}"));
                    drop(seat.event.send(event));
                }
                Out::Announce(announce) => drop(seat.announce.send(*announce)),
            }
        }
        Some(result)
    }

    fn note(&self, what: &str) {
        let serial = &self.robot.config().serial_number;
        self.log.note(&format!("{serial} {what}"));
    }
}

/// Moves every place `message` names by `by`, m.
fn move_places(message: &mut Value, by: (f64, f64)) {
    match message {
        Value::Array(items) => items.iter_mut().for_each(|item| move_places(item, by)),
        Value::Object(fields) => {
            if let (Some(x), Some(y)) = (
                fields.get("x").and_then(Value::as_f64),
                fields.get("y").and_then(Value::as_f64),
            ) {
                fields.insert("x".to_owned(), json!(x + by.0));
                fields.insert("y".to_owned(), json!(y + by.1));
            }
            fields.values_mut().for_each(|field| move_places(field, by));
        }
        _ => {}
    }
}

/// The fleet's port to the robot, good for the fleet run it was opened for.
struct VdaPort {
    owner: Uuid,
    robot: Uuid,
    body: Arc<Mutex<Body>>,
    seat: u64,
    capabilities: Capabilities,
    state_rx: Mutex<Option<Receiver<RobotStateUpdated>>>,
    event_rx: Mutex<Option<Receiver<RobotTaskEvent>>>,
    announce_rx: Mutex<Option<Receiver<RobotAnnounce>>>,
}

impl VdaPort {
    fn at_link<T>(
        &self,
        act: impl FnOnce(&mut RobotLink, Now) -> (T, Vec<Out>),
    ) -> Result<T, AdapterError> {
        let mut body = self.body.lock().expect("no step of the robot panicked");
        let result = if body.wire.serves(self.seat) {
            body.at_link(act)
        } else {
            None
        };
        result.ok_or_else(|| AdapterError::NotConnected("the fleet run is over".to_owned()))
    }
}

fn take_once<T>(slot: &Mutex<Option<T>>) -> T {
    let mut slot = slot.lock().expect("the slot");
    slot.take().expect("subscribed once")
}

impl FleetInterfacePort for VdaPort {
    fn adapter_id(&self) -> Uuid {
        self.owner
    }

    fn robot_id(&self) -> Uuid {
        self.robot
    }

    fn capabilities(&self) -> &Capabilities {
        &self.capabilities
    }

    fn dispatch(&mut self, task: &TaskSpec) -> Result<AdapterAck, AdapterError> {
        self.send_dispatch(task).wait()
    }

    fn send_dispatch(&mut self, task: &TaskSpec) -> DispatchReceipt {
        self.at_link(|link, now| link.dispatch(task, now))
            .unwrap_or_else(|e| DispatchReceipt::answered(Err(e)))
    }

    fn interrupt(&mut self, interrupt: &Interrupt) -> Result<AdapterAck, AdapterError> {
        self.at_link(|link, now| link.interrupt(interrupt, now))
    }

    fn release_stop(&mut self) -> Result<ReleaseReceipt, AdapterError> {
        let taken = ReleaseReceipt::answered(ReleaseAnswer::Taken);
        self.at_link(|link, now| (taken, link.release_stop(now)))
    }

    fn set_offline_after(&mut self, offline_after: Duration) {
        // A run being let go has nobody to tell.
        let _ = self.at_link(|link, _| (link.set_offline_after(offline_after), Vec::new()));
    }

    fn takes_pose(&self) -> Option<bool> {
        let takes = self.at_link(|link, _| (link.takes_pose(), Vec::new()));
        takes.ok().flatten()
    }

    fn reports_within(&self) -> Option<Duration> {
        self.at_link(|link, _| (link.reports_within(), Vec::new()))
            .ok()
    }

    fn send_pose(&mut self, given: &PoseGiven) -> Result<PoseReceipt, AdapterError> {
        self.at_link(|link, now| link.send_pose(given, now))?
    }

    fn subscribe_state(&self) -> Receiver<RobotStateUpdated> {
        take_once(&self.state_rx)
    }

    fn subscribe_events(&self) -> Receiver<RobotTaskEvent> {
        take_once(&self.event_rx)
    }

    fn subscribe_announce(&self) -> Option<Receiver<RobotAnnounce>> {
        Some(take_once(&self.announce_rx))
    }

    fn init(&mut self, init: &InitRobot) -> Result<AdapterAck, AdapterError> {
        self.at_link(|link, now| (AdapterAck::Accepted, link.init(init, now)))
    }

    fn sync(&mut self, sync: &SyncRobot) -> Result<AdapterAck, AdapterError> {
        self.at_link(|link, now| (AdapterAck::Accepted, link.sync(sync, now)))
    }
}
