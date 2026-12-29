//! One of our robots on the bench: the robot server's own [`Link`], which decides
//! all the robot says and takes, over a drive that only goes along straight legs.
//!
//! The server seats that link on its broker connection and its runtime, neither of
//! which stands on a paused clock, so the bench writes the seat's rules down again.
//! The robot server's own tests hold the product to each of them
//! (`fleet_link/mqtt/tests/wire.rs`):
//!
//! - A state goes out when it says something new and at least every heartbeat. The
//!   bench looks every step, the seat every 100 ms.
//! - A dispatch's answer goes out before the state it led to, a state before the
//!   ending it shows, and an ending an interrupt made before that interrupt's answer.
//! - On every connection the robot announces itself, then says its state.
//! - Off its broker no state waits. What is sent before the drop is noticed is lost;
//!   answers and endings made after it go out first on the next connection.
//! - A drop is told to the link, which takes the next handover whole. The robot
//!   notices at once that a fleet is gone, and that it is in a dead spot only once the
//!   connection's keep-alive ran out.
//! - A link off for three seconds raises its alarm, which the first state after says.
//! - What must outlive the program reaches the disk a step after it was handed over.
//! - A cancel ends the task once the robot has slowed to a stand.
//!
//! With its key on manual it keeps its path and stands on it, wherever a person drives it
//! meanwhile, and judges nothing. Back on automatic it looks for where it stands from the leg
//! it was on to the end of what it was let drive, and goes on from there. Farther off that
//! than it may stray it stands and says that it awaits a route, until the fleet calls its
//! drive off or lets it drive to where it is. What it has driven already is not its way any
//! more: others may be let onto it.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use probe_fleet_interface::handover::{AnnouncedLimits, BundleNotice};
use probe_fleet_interface::{
    CANCELLED, Capabilities, DeviationLimits, FleetInterfacePort, capability,
};
use probe_fleet_interface_conduit::{
    RobotReports, STATE_HEARTBEAT, failed_event, pb, route_report_event,
};
use probe_robot::alarm::codes;
use probe_robot::types::{Pose, RobotVelocity, Waypoint};
use probe_robot::{
    ActiveAlarms, AlarmTable, RobotFaultState, RobotModeState, RobotRunState, StopCause,
};
use probe_robot_server::boot::{Boot, local_offset};
use probe_robot_server::fleet_link::mqtt::changed;
use probe_robot_server::fleet_link::{
    Dispatch, Handover, Identity, Link, Observed, Orders, RobotOrder, Run, Stance, interrupt_ack,
};
use probe_robot_server::port_work::DockingModel;
use probe_runtime::control_thread::DutySample;
use probe_world::{BUNDLE_KIND_LAYOUT, BundleRef};
use prost::Message as _;
use uuid::Uuid;

use super::Log;
use super::conduit::{ConduitPort, Message};
use super::wire::{BenchRobot, STEP, Strays, Wire, Word, off_way, step_by_hand};
use crate::bundle_shelf::BundleShelf;
use crate::clock;
use crate::node_pairs::Footprint;
use crate::runtime::RobotDeclaration;

/// How fast it drives, m/s.
const SPEED: f64 = 1.0;
/// How hard it slows for a cancel, m/s²: the product's own for a straight leg.
const SLOWS: f64 = 1.2;
/// Its charge, 0 to 1, which nothing it does changes.
const BATTERY: f32 = 0.9;
/// From its power coming on until it knows where it stands and takes work. Well
/// inside the window a restarted fleet waits for its robots.
const STARTS_UP: Duration = Duration::from_secs(10);
/// How long a layout takes to fetch, and to try again.
const FETCHES: Duration = Duration::from_millis(500);
/// How long its link is off before the robot raises the alarm of it.
const LINK_LOST_AFTER: Duration = Duration::from_secs(3);
/// How long a connection that fell silent still passes for one: two keep-alive periods.
const SILENCE_NOTICED: Duration = Duration::from_secs(10);

/// How far from its path it still counts as on it where its model does not say, m: how near a
/// node of a layout a robot counts as at it.
const STRAYS: f64 = 0.2;

/// How near where it stands a lost robot must look for itself to find itself, m.
const FINDS_ITSELF_WITHIN_M: f64 = 1.0;
/// How long its estimates must agree before it takes them for its pose.
const FINDS_ITSELF: Duration = Duration::from_secs(1);

/// What a scene sets of its robot.
pub(super) struct OurSpec {
    pub(super) id: Uuid,
    pub(super) serial: &'static str,
    /// Where it stands at the start, m.
    pub(super) at: (f64, f64),
    /// How long a message takes, either way.
    pub(super) lag: Duration,
    pub(super) dials: Dials,
}

/// When the robot is on a new fleet run's broker again. The broker is there from the
/// run's start and the robot's port only from the handover on.
#[derive(Clone, Copy)]
pub(super) enum Dials {
    /// Before its port opens, as most do: the fleet first reads what the broker kept,
    /// the announcement and the state, and what waited in the robot went out unheard.
    BeforeThePort,
    /// So long after it: what waited in the robot is the first the fleet hears.
    After(Duration),
}

/// See the module. Clones are the same robot.
#[derive(Clone)]
pub(super) struct OurRobot {
    id: Uuid,
    serial: &'static str,
    body: Arc<Mutex<Body>>,
}

/// The robot, its power on or off, and its side of the fleet's adapter.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is something a scene sets of the robot, apart from the others"
)]
pub(super) struct Body {
    id: Uuid,
    serial: &'static str,
    pose: Pose,
    /// Where it says it is, being elsewhere (m).
    misplaced: Option<(f64, f64)>,
    /// Where it takes itself to be while it is not localized.
    guess: Option<Pose>,
    /// When it finds itself there.
    finds_itself_at: Option<Instant>,
    /// It goes off on its own while it has no path.
    strays: Option<Strays>,
    /// Where a person drives it, its key on manual (m).
    driven_to: Option<(f64, f64)>,
    /// How far it may stray from its way, by its model.
    limits: Option<DeviationLimits>,
    /// How fast it goes now, m/s.
    speed: f64,
    /// `None` with its power off.
    on: Option<On>,
    /// What its disk holds of its work.
    disk: Option<Vec<u8>>,
    pub(super) wire: Wire<Message>,
    dials: Dials,
    /// When it is on the broker of the run that opened its port; `None` once it is.
    dials_at: Option<Instant>,
    /// The fleet's side, one for each fleet run.
    seat: Option<Seat>,
    /// Since when it has no fleet, and whether it noticed; `None` with one.
    off: Option<(Instant, bool)>,
    /// In a dead spot: nothing gets to or from it, whatever fleet there is.
    out_of_reach: bool,
    /// Answers and endings made off the broker, for the next connection.
    waiting: Vec<Message>,
    /// The last state that got to a fleet.
    heard: Option<pb::RobotState>,
    /// When the last of anything got there.
    heard_at: Option<Instant>,
    /// It takes a cancel and drives on.
    drives_on_when_cancelled: bool,
    /// How many cancels of the task it drives for it took.
    cancels_taken: usize,
    places_given: usize,
    /// Someone stands in its protective field.
    in_field: bool,
    /// Its software is from before a fleet could let it out of a stop.
    knows_no_release: bool,
    /// It hears an emergency stop and drives on.
    heeds_no_stop: bool,
    log: Arc<Log>,
}

struct Seat {
    reports: RobotReports,
    layouts: Arc<BundleShelf>,
}

/// What a robot with its power on holds; its power takes it all.
struct On {
    link: Link,
    /// Starting up until then.
    ready_at: Instant,
    duty: DutySample,
    drive: Option<Drive>,
    /// How far it may stray from its path (m), once the fleet has said.
    may_stray: Option<f64>,
    /// Layouts on their way, with when they are in.
    fetching: Vec<(Instant, BundleRef)>,
    /// The last state sent on this connection, and when.
    said: Option<(pb::RobotState, Instant)>,
    /// Handed to the disk, there with the next step.
    kept: Vec<u8>,
}

impl On {
    /// Into an emergency stop: its path is gone.
    fn stop(&mut self) {
        self.drive = None;
        self.duty.awaits_route = false;
        self.duty.fault = RobotFaultState::EmergencyStop;
        self.duty.run = RobotRunState::Idle;
        self.duty.task = None;
        self.duty.path = None;
    }
}

/// The path it is on.
struct Drive {
    run: Run,
    id: Uuid,
    path: Vec<Waypoint>,
    /// Where the path starts, m.
    from: (f64, f64),
    /// The waypoint it drives to.
    next: usize,
    /// How many waypoints it may drive to.
    limit: usize,
    /// The fleet's cap, m/s.
    cap: Option<f64>,
    /// Called off: how far it still goes until it stands, m.
    stopping: Option<f64>,
}

impl OurRobot {
    /// A robot with its power on, started up.
    pub(super) fn new(spec: &OurSpec, log: &Arc<Log>) -> Self {
        let id = spec.id;
        let (x, y) = spec.at;
        let mut body = Body {
            id,
            serial: spec.serial,
            pose: Pose { x, y, theta: 0.0 },
            misplaced: None,
            guess: None,
            finds_itself_at: None,
            strays: None,
            driven_to: None,
            limits: None,
            speed: 0.0,
            on: None,
            disk: None,
            wire: Wire::new(spec.lag),
            dials: spec.dials,
            dials_at: None,
            seat: None,
            off: Some((clock::now(), true)),
            out_of_reach: false,
            waiting: Vec::new(),
            heard: None,
            heard_at: None,
            drives_on_when_cancelled: false,
            cancels_taken: 0,
            places_given: 0,
            in_field: false,
            knows_no_release: false,
            heeds_no_stop: false,
            log: Arc::clone(log),
        };
        body.start(Duration::ZERO);
        Self {
            id,
            serial: spec.serial,
            body: Arc::new(Mutex::new(body)),
        }
    }

    /// Its power goes: it stands where it is, and only its disk keeps anything.
    pub(super) fn power_cut(&self) {
        let mut body = self.body();
        body.note("loses its power");
        body.on = None;
        body.speed = 0.0;
        body.waiting.clear();
    }

    /// Says from now on that it is at `place`, or where it is.
    pub(super) fn says_it_is_at(&self, place: Option<(f64, f64)>) {
        let mut body = self.body();
        body.note(&format!("says from now on that it is at {place:?}"));
        body.misplaced = place;
    }

    /// No longer knows where it is, and goes on saying the last it knew.
    pub(super) fn loses_itself(&self) {
        let mut body = self.body();
        body.note("no longer knows where it is");
        body.guess = Some(body.pose);
        body.on().duty.localized = false;
    }

    /// Looks for itself around `place`, and says that place meanwhile.
    pub(super) fn looks_for_itself_at(&self, (x, y): (f64, f64)) {
        self.body().look_for_itself(Pose::new(x, y, 0.0));
    }

    /// Goes off on its own from now on, or no longer.
    pub(super) fn strays(&self, strays: Option<Strays>) {
        let mut body = self.body();
        body.note(&format!("goes off on its own: {strays:?}"));
        body.strays = strays;
    }

    /// Its model says how far it may stray from its way. Before the fleet knows it.
    pub(super) fn may_stray_no_farther_than(&self, limits: DeviationLimits) {
        self.body().limits = Some(limits);
    }

    /// People move it, its power off.
    pub(super) fn is_carried_to(&self, (x, y): (f64, f64)) {
        let mut body = self.body();
        assert!(body.on.is_none(), "its power is on");
        body.note("is carried elsewhere");
        (body.pose.x, body.pose.y) = (x, y);
    }

    /// Its power comes back: a new boot, with what the disk held.
    pub(super) fn power_on(&self) {
        self.boot(STARTS_UP);
    }

    /// Its power comes back where its map shows nothing it knows: it goes on looking for
    /// its first pose.
    pub(super) fn power_on_off_the_map(&self) {
        self.boot(Duration::from_hours(24));
    }

    fn boot(&self, takes: Duration) {
        let mut body = self.body();
        assert!(body.on.is_none(), "its power is on");
        body.note("has its power back");
        body.start(takes);
        if body.seat.is_some() && !body.out_of_reach {
            body.connect(false);
        }
    }

    /// Its answer to a dispatch gets through to the fleet, and it is out of reach before
    /// the state it led to is.
    pub(super) fn lose_reach_once_answered(&self) {
        let sent = self.body().wire.take_all_up();
        let answer = sent.into_iter().find(|message| message.leaf == "ack");
        let answer = answer.expect("an answer on its way");
        self.body().fleet_hears(&answer);
        self.lose_reach();
    }

    /// From now on it says that it takes a cancel and drives on.
    pub(super) fn drives_on_when_cancelled(&self) {
        self.body().drives_on_when_cancelled = true;
    }

    /// How many cancels of the task it drives for it took.
    pub(super) fn cancels_taken(&self) -> usize {
        self.body().cancels_taken
    }

    /// How many places it was given, taken or not.
    pub(super) fn places_given(&self) -> usize {
        self.body().places_given
    }

    /// Someone steps into its protective field, or out of it.
    pub(super) fn has_someone_in_its_field(&self, there: bool) {
        let mut body = self.body();
        body.note(&format!("has someone in its field: {there}"));
        body.in_field = there;
    }

    /// From now on it refuses to let go of a stop, as software does that does not know the
    /// request.
    pub(super) fn knows_no_release(&self) {
        self.body().knows_no_release = true;
    }

    /// Drives on at an emergency stop from now on, or stops at one again.
    pub(super) fn heeds_no_stop(&self, so: bool) {
        self.body().heeds_no_stop = so;
    }

    /// `cause` stops it, beside any stop software asked for.
    pub(super) fn is_stopped_by(&self, cause: StopCause) {
        let mut body = self.body();
        body.note(&format!("is stopped by {cause:?}"));
        body.stop();
        body.on().duty.stopped_by = Some(cause);
    }

    /// A person resets it at its panel: nothing stops it any more.
    pub(super) fn is_reset(&self) {
        let mut body = self.body();
        body.note("is reset at its panel");
        let duty = &mut body.on().duty;
        duty.stopped_by = None;
        duty.fault = RobotFaultState::None;
    }

    /// What it would say of itself now, sent or not. Its power is on.
    pub(super) fn says(&self) -> pb::RobotState {
        self.body().frame(&ActiveAlarms::NONE)
    }

    /// The last state a fleet got from it.
    pub(super) fn heard(&self) -> Option<pb::RobotState> {
        self.body().heard.clone()
    }

    fn body(&self) -> MutexGuard<'_, Body> {
        self.body.lock().expect("no step of the robot panicked")
    }
}

impl BenchRobot for OurRobot {
    fn id(&self) -> Uuid {
        self.id
    }

    fn declaration(&self) -> RobotDeclaration {
        let mut capabilities = Capabilities::new();
        capabilities.add(capability::CONDUIT);
        capabilities.add(capability::NAVIGATION);
        RobotDeclaration {
            serial_number: self.serial.to_owned(),
            robot_id: self.id,
            capabilities,
            longer_side_m: Some(1.0),
            deviation: self.body().limits,
            drive: crate::drive_settings::ModelDrive::default(),
            settings: crate::robot_settings::DeclaredSettings::default(),
            slots: Vec::new(),
            model_id: None,
            footprint: Some(Footprint {
                length_m: 1.0,
                width_m: 0.8,
                field_side_margin_m: 0.3,
                field_front_margin_m: 0.3,
            }),
        }
    }

    fn step(&self) {
        self.body().step();
    }

    fn open(&self, layouts: Arc<BundleShelf>) -> Box<dyn FleetInterfacePort> {
        // Without an address in a notice the robot fetches nothing.
        layouts.set_base_url("https://bench");
        let mut body = self.body();
        let number = body.wire.open();
        let (reports, streams) = RobotReports::open(self.id);
        body.seat = Some(Seat { reports, layouts });
        match body.dials {
            _ if body.out_of_reach => {}
            Dials::BeforeThePort => {
                body.waiting.clear();
                if body.on.is_some() {
                    body.connect(false);
                }
            }
            Dials::After(time) => body.dials_at = Some(clock::now() + time),
        }
        Box::new(ConduitPort::new(
            self.id,
            Arc::clone(&self.body),
            number,
            streams,
        ))
    }

    fn close(&self) {
        let mut body = self.body();
        body.wire.close();
        body.seat = None;
        body.dials_at = None;
        body.off.get_or_insert((clock::now(), false));
    }

    fn lose_reach(&self) {
        let mut body = self.body();
        assert!(!body.out_of_reach, "it is out of reach");
        body.note("is out of reach");
        body.out_of_reach = true;
        body.dials_at = None;
        body.lose_messages();
        body.off.get_or_insert((clock::now(), false));
    }

    fn is_out_of_reach(&self) -> bool {
        self.body().out_of_reach
    }

    fn last_word(&self) -> Option<Word> {
        let body = self.body();
        let place = body.heard.as_ref().map(|heard| (heard.x, heard.y));
        body.heard_at.map(|at| Word { at, place })
    }

    fn regain_reach(&self) {
        let mut body = self.body();
        assert!(body.out_of_reach, "it is in reach");
        body.note("is in reach again");
        body.lose_messages();
        body.out_of_reach = false;
        body.dials_at = body.seat.is_some().then(clock::now);
    }

    fn is_driven_by_hand(&self, by_hand: bool) {
        let mut body = self.body();
        body.note(&format!("has its key on manual: {by_hand}"));
        body.on().duty.mode = if by_hand {
            RobotModeState::Manual
        } else {
            RobotModeState::Automatic
        };
        body.driven_to = None;
        if !by_hand {
            body.look_for_its_path();
        }
    }

    fn is_driven_to(&self, place: (f64, f64)) {
        let mut body = self.body();
        let mode = body.on().duty.mode;
        assert_eq!(mode, RobotModeState::Manual, "nobody drives it");
        body.note(&format!("is driven by hand to {place:?}"));
        body.driven_to = Some(place);
    }

    fn standing(&self) -> (f64, f64) {
        let pose = self.body().pose;
        (pose.x, pose.y)
    }

    fn charge(&self) -> f64 {
        f64::from(BATTERY)
    }
}

impl Body {
    /// Starts the robot's program, which is ready after `takes`.
    fn start(&mut self, takes: Duration) {
        let identity = Identity {
            slots: Vec::new(),
            robot_id: self.id,
            model: "bench-amr".to_owned(),
            capabilities: vec![capability::NAVIGATION.to_owned()],
            charges: false,
            senses_load: false,
            docking: DockingModel::default(),
            corner_radius: None,
            hardware: AnnouncedLimits::default(),
        };
        let mut link = Link::new(identity, Boot::start(), AlarmTable::catalog());
        if let Some(kept) = &self.disk {
            link.restore(&pb::RobotState::decode(kept.as_slice()).expect("what was kept"));
        }
        let kept = link.kept().encode_to_vec();
        self.on = Some(On {
            link,
            ready_at: clock::now() + takes,
            duty: DutySample {
                mode: RobotModeState::Automatic,
                battery: Some(BATTERY),
                ..DutySample::START
            },
            drive: None,
            may_stray: None,
            fetching: Vec::new(),
            said: None,
            kept,
        });
        self.start_up();
    }

    fn start_up(&mut self) {
        let on = self.on.as_mut().expect("its power is on");
        if on.duty.run == RobotRunState::Initializing && clock::now() >= on.ready_at {
            on.duty.run = RobotRunState::Idle;
            on.duty.localized = true;
        }
    }

    /// Drops all that is on its way, either way.
    fn lose_messages(&mut self) {
        self.wire.take_all_up();
        self.wire.take_all_down();
    }

    fn step(&mut self) {
        if self.out_of_reach {
            self.lose_messages();
        }
        for message in self.wire.take_up() {
            self.fleet_hears(&message);
        }
        let arrived = self.wire.take_down();
        let Some(on) = &mut self.on else { return };
        self.disk = Some(std::mem::take(&mut on.kept));
        on.kept
            .clone_from(self.disk.as_ref().expect("just written"));
        self.start_up();
        self.find_itself();
        if let Some((since, noticed @ false)) = &mut self.off
            && (!self.out_of_reach || clock::since(*since) >= SILENCE_NOTICED)
        {
            *noticed = true;
            self.on().link.connection_lost();
        }
        if self.dials_at.is_some_and(|at| clock::now() >= at) {
            self.connect(true);
        } else if self.off.is_none() {
            for message in arrived {
                self.hears(&message);
            }
        }
        self.receive_layouts();
        self.drive();
        let frame = self.frame(&ActiveAlarms::NONE);
        let said = &self.on().said;
        if said
            .as_ref()
            .is_none_or(|(last, at)| changed(last, &frame) || clock::since(*at) >= STATE_HEARTBEAT)
        {
            self.report();
        }
    }

    fn on(&mut self) -> &mut On {
        self.on.as_mut().expect("its power is on")
    }

    /// On a new connection: what waited, the announcement, then the state. The first
    /// state after a drop long enough carries the link's alarm, which only a fleet
    /// that `listens` already hears: another reads the state said last.
    fn connect(&mut self, listens: bool) {
        self.dials_at = None;
        let off = self.off.take();
        let on = self.on();
        if matches!(off, Some((_, false))) {
            on.link.connection_lost();
        }
        on.said = None;
        let announcement = on.link.announcement(clock::wall_ms());
        for message in std::mem::take(&mut self.waiting) {
            self.wire.send_up(message);
        }
        self.send("announce", &announcement);
        let mut alarms = ActiveAlarms::NONE;
        if listens && off.is_some_and(|(since, _)| clock::since(since) >= LINK_LOST_AFTER) {
            alarms.raise(codes::FLEET_LINK_LOST);
        }
        self.keep();
        self.say(&alarms);
    }

    /// An answer, an ending or the announcement.
    fn send(&mut self, leaf: &'static str, message: &impl prost::Message) {
        let message = Message {
            leaf,
            payload: message.encode_to_vec(),
        };
        match self.off {
            None => self.wire.send_up(message),
            Some((_, true)) => self.waiting.push(message),
            Some((_, false)) => {}
        }
    }

    /// Says its state and hands what must outlive the program to its disk.
    fn report(&mut self) {
        self.keep();
        self.say(&ActiveAlarms::NONE);
    }

    fn keep(&mut self) {
        let on = self.on();
        on.kept = on.link.kept().encode_to_vec();
    }

    fn say(&mut self, alarms: &ActiveAlarms) {
        if self.off.is_some() {
            return;
        }
        let frame = self.frame(alarms);
        let news = self
            .on()
            .said
            .as_ref()
            .is_none_or(|(last, _)| changed(last, &frame));
        if news {
            self.note(&format!(
                "says: {:?} at {:.1} {:.1}, on `{}` next {:?}, done {}, paused {}, failed {:?}",
                frame.run_state(),
                frame.x,
                frame.y,
                frame.executing_task,
                frame.route_next,
                frame.completed_tasks.len(),
                frame.paused,
                frame.last_failure.as_ref().map(|f| &f.error)
            ));
        }
        self.wire.send_up(Message {
            leaf: "state",
            payload: frame.encode_to_vec(),
        });
        self.on().said = Some((frame, clock::now()));
    }

    fn frame(&self, alarms: &ActiveAlarms) -> pb::RobotState {
        let on = self.on.as_ref().expect("its power is on");
        let alarms = self.standing_alarms(alarms);
        // Its odometry starts at the origin, until its first pose is found.
        let mut pose = if on.duty.localized {
            self.pose
        } else {
            self.guess.unwrap_or(Pose::ORIGIN)
        };
        if let Some((x, y)) = self.misplaced {
            (pose.x, pose.y) = (x, y);
        }
        let seen = Observed {
            slot_loads: &[],
            pose,
            velocity: RobotVelocity {
                vx: self.speed,
                ..RobotVelocity::ZERO
            },
            duty: on.duty,
            alarms: &alarms,
            load: None,
            utc_offset_s: local_offset().local_minus_utc(),
            self_check: None,
            drive: None,
            field_stand_reach_m: None,
            counters_revision: None,
            alarm_params: None,
            link: None,
            ending_for_system_reset: false,
        };
        // The clock the fleet reads: another would stand as a clock alarm.
        on.link.state(&seen, clock::wall_ms())
    }

    fn standing_alarms(&self, more: &ActiveAlarms) -> ActiveAlarms {
        let mut alarms = *more;
        let fault = self.on.as_ref().map(|on| on.duty.fault);
        if fault == Some(RobotFaultState::EmergencyStop) {
            alarms.raise(codes::ESTOP_REQUESTED);
        }
        if self.in_field {
            alarms.raise(codes::SAFETY_FIELD_SW_PROTECTIVE);
        }
        alarms
    }

    pub(super) fn fleet_hears(&mut self, message: &Message) {
        let Some(seat) = &self.seat else { return };
        seat.reports.deliver(message.leaf, &message.payload);
        self.heard_at = Some(clock::now());
        if message.leaf == "state" {
            let state = pb::RobotState::decode(message.payload.as_slice());
            self.heard = Some(state.expect("a state"));
        } else {
            self.note(&format!("is heard: {}", message.leaf));
        }
    }

    /// Whether it is there to take a message: its power on, and on the broker.
    pub(super) fn listens(&self) -> bool {
        self.on.is_some() && self.off.is_none()
    }

    pub(super) fn hears(&mut self, message: &Message) {
        let payload = message.payload.as_slice();
        match message.leaf {
            "cmd" => self.take_dispatch(&pb::DispatchRequest::decode(payload).expect("a dispatch")),
            "interrupt" => {
                let asked = pb::InterruptRequest::decode(payload).expect("an interrupt");
                let answer = self.take_interrupt(&asked);
                self.send("interrupt_ack", &answer);
            }
            "init" => {
                let init = pb::InitRobot::decode(payload).expect("a handover");
                match self.on().link.take_init(&init) {
                    Handover::Taken(orders) => {
                        self.note(&format!("takes a handover: paused {}", init.paused));
                        self.carry_out(orders);
                    }
                    Handover::OtherBoot => self.note("leaves a handover of another boot"),
                    Handover::Unreadable(e) => panic!("unreadable handover: {e}"),
                }
            }
            "sync" => {
                let sync = pb::SyncRobot::decode(payload).expect("an update");
                if let Some(orders) = self.on().link.take_sync(&sync) {
                    self.carry_out(orders);
                }
            }
            leaf => panic!("nothing listens on {leaf}"),
        }
    }

    fn take_dispatch(&mut self, msg: &pb::DispatchRequest) {
        let alarms = self.standing_alarms(&ActiveAlarms::NONE);
        let pose = self.pose;
        let on = self.on();
        on.link.sense_load(None, None);
        on.link.sense_pose(pose);
        let duty = on.duty;
        let answer = on.link.take_dispatch(msg, &duty, &alarms);
        self.keep();
        let (accepted, reason) = match &answer {
            Dispatch::Held | Dispatch::Take(_) => (true, String::new()),
            Dispatch::Refuse(reason) => (false, reason.clone()),
        };
        self.note(&format!(
            "is sent `{}` try {} by {:?}: {}",
            msg.task_id,
            msg.attempt,
            msg.route,
            if accepted { "takes it" } else { &reason }
        ));
        let task_id = msg.task_id.clone();
        self.send(
            "ack",
            &pb::DispatchAck {
                accepted,
                reason,
                task_id,
            },
        );
        let Dispatch::Take(job) = answer else { return };
        assert!(
            job.equipment.is_none() && job.doors.is_empty(),
            "the bench robot only drives: {job:?}"
        );
        assert!(
            job.path.iter().all(|to| to.curve.is_none()),
            "the bench robot drives straight legs"
        );
        let on = self.on();
        let limit = on.link.released_of(&job.route_of);
        on.duty.run = RobotRunState::Navigating;
        on.duty.task = Some(job.path_id);
        on.duty.path = Some((job.path_id, 0));
        on.drive = Some(Drive {
            run: job.run,
            id: job.path_id,
            limit: limit.unwrap_or(job.path.len()),
            path: job.path,
            from: (pose.x, pose.y),
            next: 0,
            cap: None,
            stopping: None,
        });
        self.report();
    }

    /// Carries an interrupt out, all but sending its answer.
    pub(super) fn take_interrupt(&mut self, asked: &pb::InterruptRequest) -> pb::InterruptAck {
        self.note(&format!("is asked {:?} `{}`", asked.kind(), asked.task_id));
        self.places_given += usize::from(asked.kind() == pb::InterruptKind::SetPose);
        if self.knows_no_release && asked.kind() == pb::InterruptKind::ReleaseStop {
            let refused = "unknown interrupt kind".into();
            return interrupt_ack(asked.request_id.clone(), Some(refused));
        }
        if self.heeds_no_stop && asked.kind() == pb::InterruptKind::EmergencyStop {
            let refused = "its control does not answer".into();
            return interrupt_ack(asked.request_id.clone(), Some(refused));
        }
        let (pose, moving) = (self.pose, self.speed > 0.0);
        let on = self.on();
        let stance = Stance {
            pose,
            localized: on.duty.localized,
            moving,
            stopped_by: on.duty.stopped_by,
        };
        let refused = match on.link.answer(asked, stance) {
            Ok(orders) => {
                self.carry_out(orders);
                None
            }
            Err(refusal) => Some(refusal),
        };
        interrupt_ack(asked.request_id.clone(), refused)
    }

    fn stop(&mut self) {
        self.on().stop();
    }

    fn carry_out(&mut self, orders: Orders) {
        let speed = self.speed;
        let heeds = !self.drives_on_when_cancelled;
        let cancels = orders.robot.iter();
        let cancels = cancels.filter(|order| matches!(order, RobotOrder::CancelTask));
        self.cancels_taken += cancels.count();
        let mut given = None;
        let on = self.on();
        for order in orders.robot {
            match order {
                RobotOrder::CancelTask => {
                    if let Some(drive) = on.drive.as_mut().filter(|_| heeds) {
                        drive.stopping.get_or_insert(speed * speed / (2.0 * SLOWS));
                    }
                }
                RobotOrder::EmergencyStop => on.stop(),
                RobotOrder::ReleaseStop => {
                    on.duty.fault = RobotFaultState::None;
                    on.duty.held = true;
                }
                RobotOrder::Hold(held) => on.duty.held = held,
                RobotOrder::SetPose(place) => given = Some(place),
                // This robot runs by no model file, so its link asks neither.
                RobotOrder::SetStartWarning(_)
                | RobotOrder::SetLongPress(_)
                | RobotOrder::SetBlockedDanger(_) => {}
                RobotOrder::SetDeviation(limits) => {
                    on.may_stray = limits.map(|limits| f64::from(limits.path_mm) / 1000.0);
                }
                RobotOrder::Release { path, count } => {
                    if let Some(drive) = on.drive.as_mut().filter(|d| d.id == path) {
                        drive.limit = drive.limit.max(count).min(drive.path.len());
                    }
                }
                RobotOrder::SpeedCap { cap_mmps, .. } => {
                    if let Some(drive) = &mut on.drive {
                        drive.cap = cap_mmps.map(|mmps| f64::from(mmps) / 1000.0);
                    }
                }
            }
        }
        if let Some(place) = given {
            self.look_for_itself(place);
        }
        let on = self.on();
        if on.duty.awaits_route && on.duty.mode.is_automatic() {
            self.look_for_its_path();
        }
        for notice in &orders.fetch {
            self.fetch(notice);
        }
        self.report();
        if let Some(ended) = orders.ended {
            self.send("event", &failed_event(ended));
        }
        if let Some(report) = orders.report {
            self.send("event", &route_report_event(*report));
        }
    }

    /// Takes itself to be at `place`, and finds itself a while later if it is near there.
    fn look_for_itself(&mut self, place: Pose) {
        self.note(&format!(
            "looks for itself at {:.1} {:.1}",
            place.x, place.y
        ));
        let near = place.distance_to(&self.pose) <= FINDS_ITSELF_WITHIN_M;
        self.guess = Some(place);
        self.finds_itself_at = near.then(|| clock::now() + FINDS_ITSELF);
    }

    fn find_itself(&mut self) {
        let found = self.finds_itself_at.take_if(|at| clock::now() >= *at);
        if found.is_some() {
            self.note("finds itself");
            self.guess = None;
            self.on().duty.localized = true;
        }
    }

    fn fetch(&mut self, notice: &BundleNotice) {
        assert!(!notice.url.is_empty(), "a notice with no address");
        let on = self.on();
        if on.link.start_fetch(notice) {
            let bundle = BundleRef {
                kind: notice.kind.clone(),
                map: notice.map.clone(),
                hash: notice.hash.clone(),
            };
            on.fetching.push((clock::now() + FETCHES, bundle));
        }
    }

    /// Takes in the layouts that arrived, from the fleet run that serves them now.
    fn receive_layouts(&mut self) {
        let seat = self.seat.as_ref().filter(|_| !self.out_of_reach);
        let layouts = seat.map(|seat| Arc::clone(&seat.layouts));
        let on = self.on();
        for (at, bundle) in std::mem::take(&mut on.fetching) {
            if clock::now() < at {
                on.fetching.push((at, bundle));
                continue;
            }
            let Some(notice) = on.link.fetch_next(&bundle) else {
                continue;
            };
            let bytes = layouts
                .as_ref()
                .and_then(|shelf| shelf.get(BUNDLE_KIND_LAYOUT, &bundle.hash));
            if let Some(bytes) = bytes {
                on.link
                    .receive_layout(&notice, &bytes)
                    .expect("the layout reads");
                let more = on.link.fetch_next(&bundle);
                assert!(more.is_none(), "it holds it now");
            } else {
                on.fetching.push((clock::now() + FETCHES, bundle));
            }
        }
    }

    /// Drives a step along its path, or where a person takes it, and ends the task where
    /// the path or the cancel does.
    fn drive(&mut self) {
        let mut pose = self.pose;
        let by_hand = !self.on().duty.mode.is_automatic();
        let driven_to = self.driven_to.filter(|_| by_hand);
        if let Some(to) = driven_to {
            (pose.x, pose.y) = step_by_hand((pose.x, pose.y), to);
        }
        let driven = (pose.x - self.pose.x).hypot(pose.y - self.pose.y);
        let in_field = self.in_field;
        let on = self.on();
        let Some(drive) = &mut on.drive else {
            if driven_to.is_some() {
                self.pose = pose;
                self.speed = driven / STEP.as_secs_f64();
                return;
            }
            let held = on.duty.held;
            let (dx, dy) = self.strays.map_or((0.0, 0.0), |strays| strays.step(held));
            self.pose.x += dx;
            self.pose.y += dy;
            self.speed = dx.hypot(dy) / STEP.as_secs_f64();
            return;
        };
        let top = drive.cap.unwrap_or(SPEED).min(SPEED);
        if by_hand {
            drive.stopping = drive.stopping.map(|_| 0.0);
        }
        let may = match drive.stopping {
            _ if by_hand || on.duty.awaits_route => 0.0,
            Some(left) => left.min(SPEED * STEP.as_secs_f64()),
            None if on.duty.held || in_field => 0.0,
            None => top * STEP.as_secs_f64(),
        };
        let mut left = may;
        while left > 0.0 && drive.next < drive.limit {
            let to = &drive.path[drive.next];
            let (dx, dy) = (to.x - pose.x, to.y - pose.y);
            let far = dx.hypot(dy);
            if far > 1e-9 {
                pose.theta = dy.atan2(dx);
            }
            if far <= left {
                (pose.x, pose.y) = (to.x, to.y);
                pose.theta = to.theta.unwrap_or(pose.theta);
                left -= far;
                drive.next += 1;
            } else {
                pose.x += dx / far * left;
                pose.y += dy / far * left;
                left = 0.0;
            }
        }
        let went = may - left;
        on.duty.path = Some((drive.id, drive.next));
        // Standing at the end of what it may drive, it has nothing left to slow.
        let stands = drive.stopping.map(|far| {
            let far = if left > 0.0 { 0.0 } else { far - went };
            drive.stopping = Some(far);
            far <= 0.0
        });
        let run = drive.run;
        let stays = by_hand || on.duty.awaits_route;
        let ended = if stands == Some(true) {
            Some(false)
        } else if stands.is_none() && !stays && drive.next == drive.path.len() {
            Some(true)
        } else {
            None
        };
        self.pose = pose;
        self.speed = if by_hand { driven } else { went } / STEP.as_secs_f64();
        if let Some(done) = ended {
            self.end_drive(run, done);
        }
    }

    /// Back on automatic, takes up its path at the leg it stands on, the one it was driving
    /// if that is one, or waits for a route from where it stands.
    fn look_for_its_path(&mut self) {
        let at = (self.pose.x, self.pose.y);
        let on = self.on();
        let may_stray = on.may_stray.unwrap_or(STRAYS);
        let Some(drive) = &mut on.drive else { return };
        let let_drive = drive.path[..drive.limit].iter().map(|to| (to.x, to.y));
        let way: Vec<(f64, f64)> = std::iter::once(drive.from).chain(let_drive).collect();
        let off = |i: usize| off_way(at, way.get(i..(i + 2).min(way.len())).unwrap_or(&way));
        let legs = drive.next..drive.limit;
        let nearest = legs.min_by(|a, b| off(*a).total_cmp(&off(*b)));
        let nearest = nearest.unwrap_or(drive.next);
        on.duty.awaits_route = off(nearest) > may_stray;
        if !on.duty.awaits_route {
            drive.next = nearest;
        }
        let what = if on.duty.awaits_route { "off" } else { "on" };
        self.note(&format!("looks for its path, and stands {what} it"));
    }

    /// Ends the drive of `run`, driven to its end or called off.
    fn end_drive(&mut self, run: Run, done: bool) {
        self.speed = 0.0;
        let on = self.on();
        on.drive = None;
        on.duty.awaits_route = false;
        on.duty.run = RobotRunState::Idle;
        on.duty.task = None;
        let failed = if done {
            on.link.path_driven(run);
            assert!(on.link.completed(run), "it is on the task it drove for");
            None
        } else {
            on.duty.path = None;
            on.link.failed(run, CANCELLED, None, None)
        };
        self.report();
        if let Some(failed) = failed {
            self.send("event", &failed_event(failed));
        }
    }

    fn note(&self, what: &str) {
        self.log.note(&format!("{} {what}", self.serial));
    }
}
